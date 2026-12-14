//! A PTY in front of nvim --remote-ui lets us consume remote-only Herdr chords.
use crate::contracts::api::ResponseResult;
use crate::{
    backend,
    gestures::{Decoder, Event},
    nvim::Instance,
    selection, session,
};
use anyhow::{Context, Result, ensure};
use std::{
    cell::RefCell,
    collections::VecDeque,
    fmt,
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, RawFd},
        unix::{
            fs::{MetadataExt, OpenOptionsExt},
            net::UnixStream,
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct AttachmentLog(Option<File>);

impl AttachmentLog {
    fn open(config: &Path) -> Self {
        // Creating a private file opts in. Never follow redirects or wait for a
        // FIFO when opening a diagnostic log.
        let file = OpenOptions::new()
            .append(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(config.join("herdr/attachment.log"))
            .ok()
            .filter(|file| {
                file.metadata().is_ok_and(|meta| {
                    meta.is_file()
                        && meta.uid() == unsafe { libc::geteuid() }
                        && meta.mode() & 0o077 == 0
                })
            });
        Self(file)
    }

    fn event(&self, event: fmt::Arguments<'_>) {
        if let Some(mut file) = self.0.as_ref() {
            let time = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            let line = format!("unix_ms={time} pid={} {event}\n", std::process::id());
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn failure(&self, stage: &str, error: &anyhow::Error) {
        // Editor errors can include terminal content. Record only the stage
        // and any underlying OS error.
        let io = error.downcast_ref::<io::Error>();
        self.event(format_args!(
            "event=error stage={stage} io_kind={:?} errno={:?}",
            io.map(io::Error::kind),
            io.and_then(io::Error::raw_os_error),
        ));
    }
}

struct Terminal {
    previous: libc::termios,
    #[cfg(target_os = "macos")]
    owns_pty: bool,
}
impl Terminal {
    fn raw() -> Result<Self> {
        let mut old = unsafe { std::mem::zeroed() };
        ensure!(
            unsafe { libc::tcgetattr(0, &mut old) } == 0,
            "attachment needs a terminal"
        );
        let mut raw = old;
        unsafe {
            libc::cfmakeraw(&mut raw);
        }
        ensure!(
            unsafe { libc::tcsetattr(0, libc::TCSANOW, &raw) } == 0,
            "set raw terminal mode"
        );
        Ok(Self {
            previous: old,
            #[cfg(target_os = "macos")]
            owns_pty: owns_controlling_pty(),
        })
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        if self.owns_pty {
            // Darwin revokes the controlling PTY when its session leader exits.
            // Keep echo disabled so a late writer cannot refill the output queue.
            finish_pty_output();
            return;
        }
        unsafe {
            libc::tcsetattr(0, libc::TCSANOW, &self.previous);
        }
    }
}

#[cfg(target_os = "macos")]
fn owns_controlling_pty() -> bool {
    let mut path = [0 as libc::c_char; 128];
    unsafe {
        libc::tcgetsid(0) == libc::getpid()
            && libc::ttyname_r(0, path.as_mut_ptr(), path.len()) == 0
            && std::ffi::CStr::from_ptr(path.as_ptr())
                .to_bytes()
                .starts_with(b"/dev/ttys")
    }
}

#[cfg(target_os = "macos")]
fn finish_pty_output() {
    // A Mosh parent blocked writing input cannot drain the resets or redraws
    // already queued for it. XNU can wait for those bytes during proc_exit.
    let deadline = Instant::now() + Duration::from_millis(100);
    loop {
        let mut queued: libc::c_int = 0;
        if unsafe { libc::ioctl(0, libc::TIOCOUTQ, &mut queued) } != 0 || queued == 0 {
            return;
        }
        if Instant::now() >= deadline {
            unsafe { libc::tcflush(0, libc::TCOFLUSH) };
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

// A full PTY is backpressure, not permission to stop servicing the other
// direction. Blocking write_all used to deadlock against nvim's output flush
// and hide SIGHUP/SIGTERM indefinitely (the signal handler uses SA_RESTART).
struct Connection {
    stopped: Arc<AtomicBool>,
    parent: libc::pid_t,
    stdout_flags: libc::c_int,
    input: RefCell<VecDeque<u8>>,
}

const MAX_PENDING_INPUT: usize = 4 * 1024 * 1024;
impl Connection {
    fn new(stopped: Arc<AtomicBool>) -> Result<Self> {
        let stdout_flags = unsafe { libc::fcntl(1, libc::F_GETFL) };
        ensure!(stdout_flags >= 0, "read output flags");
        ensure!(
            unsafe { libc::fcntl(1, libc::F_SETFL, stdout_flags | libc::O_NONBLOCK) } == 0,
            "make attachment output nonblocking"
        );
        Ok(Self {
            stopped,
            parent: unsafe { libc::getppid() },
            stdout_flags,
            input: RefCell::new(VecDeque::new()),
        })
    }

    fn has_input(&self) -> bool {
        !self.input.borrow().is_empty()
    }

    fn take_input(&self, buffer: &mut [u8]) -> usize {
        let mut input = self.input.borrow_mut();
        let count = buffer.len().min(input.len());
        for (target, byte) in buffer.iter_mut().zip(input.drain(..count)) {
            *target = byte;
        }
        count
    }

    // Mosh can synchronously write a burst of terminal input before reading
    // output again. Keep draining that input while stdout is backpressured.
    // Decode it later in the main loop so gestures and text stay in order.
    fn buffer_input(&self) -> io::Result<()> {
        let mut bytes = [0u8; 16384];
        let available = MAX_PENDING_INPUT - self.input.borrow().len();
        if available == 0 {
            return Err(io::Error::other("attachment input backlog exceeds limit"));
        }
        let count = available.min(bytes.len());
        match io::stdin().read(&mut bytes[..count]) {
            Ok(0) => Err(io::ErrorKind::BrokenPipe.into()),
            Ok(n) => {
                self.input.borrow_mut().extend(&bytes[..n]);
                Ok(())
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    fn close_reason(&self) -> Option<&'static str> {
        let mut fd = libc::pollfd {
            fd: 0,
            events: 0,
            revents: 0,
        };
        unsafe {
            libc::poll(&mut fd, 1, 0);
        }
        if self.stopped.load(Ordering::Relaxed) {
            Some("signal")
        } else if unsafe { libc::getppid() } != self.parent {
            Some("parent_changed")
        } else if fd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
            Some("outer_pty_closed")
        } else {
            None
        }
    }

    fn closed(&self) -> bool {
        self.close_reason().is_some()
    }

    fn write(&self, fd: RawFd, mut bytes: &[u8], drain: Option<RawFd>) -> io::Result<()> {
        while !bytes.is_empty() {
            if self.closed() {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "attachment closed",
                ));
            }
            let written = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
            if written > 0 {
                bytes = &bytes[written as usize..];
                continue;
            }
            if written == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            let error = io::Error::last_os_error();
            match error.kind() {
                io::ErrorKind::Interrupted => continue,
                io::ErrorKind::WouldBlock => {}
                _ => return Err(error),
            }
            let mut fds = [
                libc::pollfd {
                    fd,
                    events: libc::POLLOUT,
                    revents: 0,
                },
                libc::pollfd {
                    fd: 0,
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: drain.unwrap_or(-1),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, 30) } < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if fds
                .iter()
                .any(|f| f.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0)
            {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if fds[1].revents & libc::POLLIN != 0 {
                self.buffer_input()?;
            }
            if fds[2].revents & libc::POLLIN != 0 {
                let mut output = [0u8; 16384];
                let n = unsafe { libc::read(fds[2].fd, output.as_mut_ptr().cast(), output.len()) };
                if n > 0 {
                    self.write(1, &output[..n as usize], None)?;
                } else if n == 0 {
                    return Err(io::ErrorKind::BrokenPipe.into());
                } else {
                    let error = io::Error::last_os_error();
                    if !matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) {
                        return Err(error);
                    }
                }
            }
        }
        Ok(())
    }
}
impl Drop for Connection {
    fn drop(&mut self) {
        unsafe {
            libc::fcntl(1, libc::F_SETFL, self.stdout_flags);
        }
    }
}

struct Ui {
    child: Child,
    master: File,
    instance: Instance,
    owner: String,
    session_config: Option<PathBuf>,
    saw_output: bool,
    saw_response: bool,
    response_channel: Option<UnixStream>,
    response_failed: bool,
}
impl Ui {
    fn start(
        config: &Path,
        name: &str,
        follow_selection: bool,
        log: &AttachmentLog,
    ) -> Result<Self> {
        log.event(format_args!("event=ui_start workspace={name}"));
        let instance = session::inspect_bridge(&session::socket_path(config, name)?)
            .inspect_err(|error| log.failure("inspect_bridge", error))?;
        crate::nvim::prepare_attach(&instance)
            .inspect_err(|error| log.failure("prepare_attach", error))?;
        let (mut master, mut slave) = (-1, -1);
        let mut size = dimensions()?;
        ensure!(
            unsafe {
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    // Darwin declares this pointer mutable; Linux declares it
                    // const. A raw pointer matches both FFI signatures.
                    &raw mut size,
                )
            } == 0,
            "allocate remote UI PTY: {}",
            io::Error::last_os_error()
        );
        let master = unsafe { File::from_raw_fd(master) };
        let slave = unsafe { File::from_raw_fd(slave) };
        ensure!(
            unsafe { libc::fcntl(master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) } == 0,
            "make remote UI PTY nonblocking"
        );
        for fd in [master.as_raw_fd(), slave.as_raw_fd()] {
            ensure!(
                unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } == 0,
                "set PTY close-on-exec"
            );
        }
        let mut command = Command::new("nvim");
        command
            .arg("--server")
            .arg(&instance.socket)
            .arg("--remote-ui")
            .env("HERDR_ENV", "1")
            .env("HERDR_SESSION", name)
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave));
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn().context("start Neovim remote UI")?;
        let owner = format!("{}-{}", std::process::id(), child.id());
        log.event(format_args!(
            "event=ui_spawned ui_pid={} editor_pid={} rows={} cols={}",
            child.id(),
            instance.pid,
            size.ws_row,
            size.ws_col,
        ));
        Ok(Self {
            child,
            master,
            instance,
            owner,
            session_config: follow_selection.then(|| config.to_owned()),
            saw_output: false,
            saw_response: false,
            response_channel: None,
            response_failed: false,
        })
    }

    fn terminal_response(&mut self, bytes: Vec<u8>, log: &AttachmentLog) {
        if !self.saw_response {
            self.saw_response = true;
            log.event(format_args!(
                "event=first_terminal_response ui_pid={}",
                self.child.id(),
            ));
        }
        // The UI already has its own RPC connection. Losing a reply must
        // neither tear down that UI nor send the reply as terminal input.
        match crate::nvim::terminal_response(
            &self.instance.socket,
            &mut self.response_channel,
            bytes,
        ) {
            Ok(()) => self.response_failed = false,
            Err(error) => {
                if !self.response_failed {
                    log.failure("terminal_response", &error);
                    self.response_failed = true;
                }
            }
        }
    }

    fn action(
        &mut self,
        connection: &Connection,
        action: &str,
        index: Option<u8>,
    ) -> Result<Option<String>> {
        let workspaces = if action == "workspace_open" {
            self.session_config
                .as_ref()
                .map(|config| -> Result<_> {
                    let request = crate::api::request(
                        "gesture:workspaces",
                        crate::contracts::api::Method::WorkspaceList(
                            crate::contracts::api::EmptyParams {},
                        ),
                    );
                    let ResponseResult::WorkspaceList { workspaces } =
                        crate::router::execute(config, &request)?.result
                    else {
                        anyhow::bail!("invalid workspace list")
                    };
                    Ok(workspaces)
                })
                .transpose()?
        } else {
            None
        };
        let reply: backend::Marker = backend::internal(
            &self.instance,
            &backend::Internal::GesturePrepare(backend::GestureParams {
                action: action.into(),
                index,
                workspaces,
                owner: self.owner.clone(),
            }),
        )?;
        let marker = &reply.marker;
        connection.write(
            self.master.as_raw_fd(),
            marker.as_bytes(),
            Some(self.master.as_raw_fd()),
        )?;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            ensure!(!connection.closed(), "attachment closed during gesture");
            // Drain output while waiting: the TUI must not block on a full PTY
            // before it can read the marker and acknowledge the gesture.
            let mut fd = libc::pollfd {
                fd: self.master.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            unsafe {
                libc::poll(&mut fd, 1, 5);
            }
            if fd.revents & libc::POLLIN != 0 {
                let mut bytes = [0; 16384];
                let n = self.master.read(&mut bytes)?;
                ensure!(n > 0, "remote UI closed during gesture");
                connection.write(1, &bytes[..n], None)?;
            }
            let reply: backend::GestureResult = backend::internal(
                &self.instance,
                &backend::Internal::GestureResult(backend::GestureOwner {
                    owner: self.owner.clone(),
                }),
            )?;
            if reply.done {
                ensure!(
                    reply.ok,
                    "gesture failed: {}",
                    reply.message.as_deref().unwrap_or("unknown failure")
                );
                return Ok(reply.workspace_id);
            }
            ensure!(
                Instant::now() < deadline,
                "remote UI did not acknowledge gesture"
            );
        }
    }
}
impl Drop for Ui {
    fn drop(&mut self) {
        let _: Result<ResponseResult> = backend::internal(
            &self.instance,
            &backend::Internal::Gesture(backend::GestureParams {
                action: "cleanup".into(),
                owner: self.owner.clone(),
                index: None,
                workspaces: None,
            }),
        );
        if matches!(self.child.try_wait(), Ok(None)) {
            // Only this UI process exits. The editor and terminal jobs stay alive.
            unsafe {
                libc::kill(self.child.id() as i32, libc::SIGTERM);
            }
            let deadline = Instant::now() + Duration::from_secs(1);
            while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if matches!(self.child.try_wait(), Ok(None)) {
                let _ = self.child.kill();
            }
            let _ = self.child.wait();
        }
        // Restore terminal modes even when the child could not emit its TUI teardown.
        let reset = b"\x1b[?1049l\x1b[?25h\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l";
        // Best effort only: a disconnected or full outer PTY must not block Drop.
        unsafe {
            libc::write(1, reset.as_ptr().cast(), reset.len());
        }
    }
}

fn dimensions() -> Result<libc::winsize> {
    let mut size = unsafe { std::mem::zeroed() };
    ensure!(
        unsafe { libc::ioctl(0, libc::TIOCGWINSZ, &mut size) } == 0,
        "read terminal dimensions"
    );
    Ok(size)
}

fn remaining_editor(config: &Path, current: &str) -> Result<Option<String>> {
    // A UI can exit because the editor closed or because the user detached.
    // Reattach only when that editor is gone, never undo an ordinary detach.
    if session::inspect_bridge(&session::socket_path(config, current)?).is_ok() {
        return Ok(None);
    }
    Ok(selection::current(config)?.or_else(|| {
        session::bridges(config)
            .ok()?
            .first()
            .map(|s| s.name.clone())
    }))
}

pub fn run(config: &Path, name: String, follow_selection: bool) -> Result<i32> {
    let log = AttachmentLog::open(config);
    let parent = unsafe { libc::getppid() };
    log.event(format_args!(
        "event=attach_start workspace={name} parent_pid={parent} follows_focus={follow_selection}",
    ));
    let started = Instant::now();
    let result = run_terminal(config, name, follow_selection, &log);
    match &result {
        Ok(code) => log.event(format_args!(
            "event=attach_exit code={code} elapsed_ms={}",
            started.elapsed().as_millis(),
        )),
        Err(error) => log.failure("attach_exit", error),
    }
    result
}

fn run_terminal(
    config: &Path,
    name: String,
    follow_selection: bool,
    log: &AttachmentLog,
) -> Result<i32> {
    let stopped = Arc::new(AtomicBool::new(false));
    let signal = stopped.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    let _terminal = Terminal::raw()?;
    let connection = Connection::new(stopped)?;
    let result = run_connected(config, name, follow_selection, &connection, log);
    if let Err(error) = &result {
        log.failure("forwarding", error);
    }
    if let Some(reason) = connection.close_reason() {
        log.event(format_args!("event=transport_closed reason={reason}"));
        return Ok(0);
    }
    #[cfg(target_os = "macos")]
    if _terminal.owns_pty
        && let Err(error) = &result
    {
        // Write diagnostics before the final drain, without waiting on stderr.
        let fd = libc::STDERR_FILENO;
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            if flags >= 0 && libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) == 0 {
                let newline = if libc::isatty(fd) == 1 { "\r\n" } else { "\n" };
                let message = format!("neordr: {error:#}{newline}");
                libc::write(fd, message.as_ptr().cast(), message.len());
                libc::fcntl(fd, libc::F_SETFL, flags);
            }
        }
        return Ok(1);
    }
    result
}

fn run_connected(
    config: &Path,
    mut name: String,
    follow_selection: bool,
    connection: &Connection,
    log: &AttachmentLog,
) -> Result<i32> {
    let mut decoder = Decoder::default();
    loop {
        let mut ui = Ui::start(config, &name, follow_selection, log)?;
        decoder.switch_editor();
        let mut next_check = Instant::now();
        let mut size = dimensions()?;
        loop {
            if let Some(reason) = connection.close_reason() {
                log.event(format_args!(
                    "event=forwarding_stopped reason={reason} ui_pid={}",
                    ui.child.id(),
                ));
                return Ok(0);
            }
            if let Some(status) = ui.child.try_wait()? {
                log.event(format_args!(
                    "event=ui_exit ui_pid={} status={status}",
                    ui.child.id(),
                ));
                if follow_selection && let Some(next) = remaining_editor(config, &name)? {
                    name = next;
                    break;
                }
                return Ok(status.code().unwrap_or(1));
            }
            if Instant::now() >= next_check {
                next_check = Instant::now() + Duration::from_millis(200);
                let new_size = dimensions()?;
                if (size.ws_row, size.ws_col) != (new_size.ws_row, new_size.ws_col) {
                    ensure!(
                        unsafe { libc::ioctl(ui.master.as_raw_fd(), libc::TIOCSWINSZ, &new_size) }
                            == 0,
                        "resize remote UI"
                    );
                    size = new_size;
                }
                if follow_selection
                    && let Some(selected) = selection::current(config)?
                    && selected != name
                {
                    log.event(format_args!(
                        "event=workspace_switch source=selection from={name} to={selected} ui_pid={}",
                        ui.child.id(),
                    ));
                    name = selected;
                    break;
                }
            }
            let mut fds = [
                libc::pollfd {
                    fd: 0,
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: ui.master.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let timeout = if connection.has_input() { 0 } else { 30 };
            if unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout) } < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error.into());
            }
            let mut buffer = [0u8; 16384];
            if fds[1].revents & libc::POLLIN != 0 {
                match ui.master.read(&mut buffer) {
                    Ok(0) => {
                        log.event(format_args!("event=ui_eof ui_pid={}", ui.child.id()));
                        if follow_selection && let Some(next) = remaining_editor(config, &name)? {
                            name = next;
                            break;
                        }
                        return Ok(0);
                    }
                    Ok(n) => {
                        connection
                            .write(1, &buffer[..n], None)
                            .inspect_err(|error| {
                                log.event(format_args!(
                                    "event=outer_write_failed ui_pid={} io_kind={:?} errno={:?}",
                                    ui.child.id(),
                                    error.kind(),
                                    error.raw_os_error(),
                                ));
                            })?;
                        if !ui.saw_output {
                            ui.saw_output = true;
                            log.event(format_args!("event=first_output ui_pid={}", ui.child.id()));
                        }
                    }
                    Err(e) if e.raw_os_error() == Some(libc::EIO) => {
                        log.event(format_args!("event=ui_pty_eio ui_pid={}", ui.child.id()));
                        if follow_selection && let Some(next) = remaining_editor(config, &name)? {
                            name = next;
                            break;
                        }
                        return Ok(0);
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            let queued = connection.take_input(&mut buffer);
            let events = if queued > 0 || fds[0].revents & libc::POLLIN != 0 {
                let n = match if queued > 0 {
                    Ok(queued)
                } else {
                    io::stdin().read(&mut buffer)
                } {
                    Ok(n) => n,
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) =>
                    {
                        continue;
                    }
                    Err(e) => return Err(e.into()),
                };
                if n == 0 {
                    log.event(format_args!("event=outer_eof ui_pid={}", ui.child.id()));
                    return Ok(0);
                }
                decoder.feed(&buffer[..n])
            } else {
                decoder.expire()
            };
            let mut switched_editor = false;
            for event in events {
                let result = match event {
                    Event::Bytes(bytes) => {
                        connection
                            .write(ui.master.as_raw_fd(), &bytes, Some(ui.master.as_raw_fd()))
                            .inspect_err(|error| {
                                log.event(format_args!(
                                    "event=ui_write_failed ui_pid={} io_kind={:?} errno={:?}",
                                    ui.child.id(),
                                    error.kind(),
                                    error.raw_os_error(),
                                ));
                            })?;
                        continue;
                    }
                    Event::TerminalResponse(bytes) => {
                        if !switched_editor {
                            ui.terminal_response(bytes, log);
                        }
                        continue;
                    }
                    Event::Action("detach") => {
                        log.event(format_args!(
                            "event=detach_requested ui_pid={}",
                            ui.child.id()
                        ));
                        ui.action(connection, "barrier", None)
                            .inspect_err(|error| log.failure("detach_barrier", error))?;
                        return Ok(0);
                    }
                    Event::Action("ignore") => continue,
                    Event::Action(action) => ui.action(connection, action, None),
                    Event::Tab(index) => ui.action(connection, "tab", Some(index)),
                };
                // If ordering cannot be established, detach rather than send
                // subsequent text to a possibly different terminal.
                if let Some(workspace) = result
                    .inspect_err(|error| log.failure("gesture", error))
                    .context("remote gesture")?
                    && follow_selection
                {
                    crate::router::execute(
                        config,
                        &crate::api::request(
                            "gesture:focus",
                            crate::contracts::api::Method::WorkspaceFocus(
                                crate::contracts::api::WorkspaceTarget {
                                    workspace_id: workspace.clone(),
                                },
                            ),
                        ),
                    )?;
                    let selected = workspace.split_once(':').context("invalid workspace ID")?.0;
                    if selected != name {
                        log.event(format_args!(
                            "event=workspace_switch source=gesture from={name} to={selected} ui_pid={}",
                            ui.child.id(),
                        ));
                        name = selected.to_owned();
                        drop(ui);
                        ui = Ui::start(config, &name, follow_selection, log)?;
                        decoder.discard_terminal_response();
                        switched_editor = true;
                    }
                }
            }
            let closed = libc::POLLHUP | libc::POLLERR | libc::POLLNVAL;
            if fds[0].revents & closed != 0 {
                log.event(format_args!(
                    "event=outer_pty_poll_closed revents={:#x}",
                    fds[0].revents,
                ));
                return Ok(0);
            }
            if fds[1].revents & closed != 0 {
                log.event(format_args!(
                    "event=ui_pty_poll_closed ui_pid={} revents={:#x}",
                    ui.child.id(),
                    fds[1].revents,
                ));
                // Linux can report PTY HUP without POLLIN or a reaped child.
                if follow_selection && let Some(next) = remaining_editor(config, &name)? {
                    name = next;
                    break;
                }
                return Ok(0);
            }
        }
    }
}
