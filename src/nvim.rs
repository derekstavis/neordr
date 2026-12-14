use std::{
    collections::BTreeSet,
    env, fs,
    io::Write,
    os::unix::{fs::FileTypeExt, net::UnixStream},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use rmpv::Value;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instance {
    pub socket: PathBuf,
    pub pid: u64,
    pub cwd: String,
    pub servername: String,
    pub generation: Option<String>,
}

/// Each call owns a short-lived channel; notifications may precede the reply.
pub fn exec_lua(socket: &Path, code: &str, args: Vec<Value>) -> Result<Value> {
    lua_rpc(socket, "nvim_exec_lua", code, args)
}

/// Neovim 0.12's immediate RPC entry point. Use only for bounded reads: normal
/// editor operations must remain sequenced with input through exec_lua.
pub fn read_lua(socket: &Path, code: &str, args: Vec<Value>) -> Result<Value> {
    lua_rpc(socket, "nvim__exec_lua_fast", code, args)
}

pub(crate) fn terminal_response(
    socket: &Path,
    channel: &mut Option<UnixStream>,
    response: Vec<u8>,
) -> Result<()> {
    let response = String::from_utf8(response).context("invalid terminal response")?;
    let mut stream = match channel.take() {
        Some(stream) => stream,
        None => {
            let stream =
                UnixStream::connect(socket).context("connect to Neovim for terminal response")?;
            stream.set_write_timeout(Some(Duration::from_millis(500)))?;
            stream
        }
    };
    let message = Value::Array(vec![
        2.into(),
        "nvim_ui_term_event".into(),
        Value::Array(vec!["termresponse".into(), response.into()]),
    ]);
    let mut bytes = Vec::new();
    rmpv::encode::write_value(&mut bytes, &message)?;
    // A failed write may have left a partial RPC message. Drop that stream
    // so a subsequent response starts on a fresh channel.
    stream.write_all(&bytes)?;
    *channel = Some(stream);
    Ok(())
}

/// UI attachment itself is deferred. A hit-enter acknowledgement can therefore
/// strand a new remote UI before it has a screen or an input path.
/// Recover only while attaching, never during discovery or ordinary polling.
pub fn prepare_attach(instance: &Instance) -> Result<()> {
    let generation = instance
        .generation
        .as_deref()
        .context("missing generation")?;
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut allow_acknowledgement = true;
    loop {
        // Check identity and mode alongside input submission, with no scheduled
        // gap. The editor-local claim prevents simultaneous clients from each
        // queuing Enter for the same prompt. Clear it after modal input resumes.
        let response = lua_rpc(
            &instance.socket,
            "nvim__exec_lua_fast",
            r#"
local generation,pid,allow = ...
assert(vim.g.neordr_generation == generation and vim.fn.getpid() == pid,
       'Neovim instance changed; reconnect')
local mode = vim.api.nvim_get_mode()
if not mode.blocking then return 'ready' end
if mode.mode ~= 'r' then return mode.mode end
if not allow or vim.g.neordr_attach_ack_pending then return 'waiting' end
vim.g.neordr_attach_ack_pending = true
vim.schedule(function() vim.g.neordr_attach_ack_pending = nil end)
assert(vim.api.nvim_input('\r') == 1, 'Could not acknowledge Neovim message')
return 'waiting'
"#,
            vec![
                generation.into(),
                instance.pid.into(),
                allow_acknowledgement.into(),
            ],
        )?;
        let state = response
            .as_str()
            .context("invalid attach readiness response")?;
        if state == "ready" {
            return Ok(());
        }
        ensure!(
            state == "waiting",
            "Neovim is waiting for input (mode {state}); answer the prompt in an existing UI, then reconnect"
        );
        allow_acknowledgement = false;
        ensure!(
            Instant::now() < deadline,
            "Neovim is still waiting after acknowledging its message; check an existing UI, then reconnect"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn lua_rpc(socket: &Path, method: &str, code: &str, args: Vec<Value>) -> Result<Value> {
    let mut stream = UnixStream::connect(socket)
        .with_context(|| format!("connect to Neovim at {}", socket.display()))?;
    stream.set_read_timeout(Some(Duration::from_millis(500)))?;
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;
    rmpv::encode::write_value(
        &mut stream,
        &Value::Array(vec![
            0.into(),
            1.into(),
            method.into(),
            Value::Array(vec![code.into(), Value::Array(args)]),
        ]),
    )?;
    stream.flush()?;
    // Bound unexpected notifications rather than letting an unresponsive peer
    // keep this synchronous discovery operation alive indefinitely.
    for _ in 0..32 {
        let message = rmpv::decode::read_value(&mut stream)?;
        let fields = message.as_array().context("invalid Neovim RPC message")?;
        if fields.first().and_then(Value::as_u64) == Some(2) {
            continue;
        }
        ensure!(
            fields.len() == 4 && fields[0].as_u64() == Some(1) && fields[1].as_u64() == Some(1),
            "unexpected Neovim RPC response"
        );
        ensure!(fields[2].is_nil(), "Neovim: {}", fields[2]);
        return Ok(fields[3].clone());
    }
    bail!("too many Neovim RPC notifications without a response")
}

pub fn inspect(socket: &Path) -> Result<Instance> {
    let response = read_lua(
        socket,
        "local socket=...; return vim.json.encode({socket=socket,pid=vim.fn.getpid(), cwd=vim.fn.getcwd(), \
         servername=vim.v.servername, generation=vim.g.neordr_generation})",
        vec![socket.to_str().context("non-UTF8 socket path")?.into()],
    )?;
    Ok(serde_json::from_str(
        response.as_str().context("expected JSON from Neovim")?,
    )?)
}

pub fn register_generation(socket: &Path) -> Result<Instance> {
    // Plugin setup already assigned an identity. Recovery must not queue a
    // mutation behind a hit-enter prompt just to read that existing identity.
    let instance = inspect(socket)?;
    if instance.generation.is_some() {
        return Ok(instance);
    }
    exec_lua(
        socket,
        "if not vim.g.neordr_generation then \
           vim.g.neordr_generation = tostring(vim.fn.getpid()) .. '-' .. string.format('%x', vim.uv.hrtime()) \
         end; return true",
        vec![],
    )?;
    inspect(socket)
}

fn add_candidates(root: &Path, depth: usize, found: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if kind.is_socket() && name.starts_with("nvim.") && name.ends_with(".0") {
            found.insert(entry.path());
        } else if kind.is_dir() && depth > 0 {
            add_candidates(&entry.path(), depth - 1, found);
        }
    }
}

/// Mirrors the user's OMF plugin roots; explicit paths support custom --listen.
pub fn discover(explicit: &[PathBuf]) -> Vec<Instance> {
    let mut paths: BTreeSet<PathBuf> = explicit.iter().cloned().collect();
    if explicit.is_empty() {
        let user = env::var("USER").unwrap_or_default();
        if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR") {
            let runtime = PathBuf::from(runtime);
            add_candidates(&runtime, 0, &mut paths);
            add_candidates(&runtime.join(format!("nvim.{user}")), 1, &mut paths);
        }
        add_candidates(&env::temp_dir().join(format!("nvim.{user}")), 1, &mut paths);
        if let Some(socket) = env::var_os("NVIM") {
            paths.insert(socket.into());
        }
    }
    // A server may expose several listening sockets. Return one row per process.
    let mut seen = BTreeSet::new();
    paths
        .into_iter()
        .filter_map(|path| inspect(&path).ok())
        .filter(|instance| seen.insert(instance.pid))
        .collect()
}
