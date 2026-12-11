//! Herdr worktree requests are repository operations, not editor RPC targets.
use crate::{api::Reply, backend, contracts::api::*, editors, nvim::Instance, selection, session};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::{self, File, OpenOptions},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(crate) fn dispatch(
    config: &Path,
    pinned: Option<&Instance>,
    method: &Method,
) -> Option<Result<Reply>> {
    let run = || match method {
        Method::WorktreeList(p) => {
            let repo = Repo::resolve(config, pinned, &p.workspace_id, &p.cwd, p.trust_repository)?;
            let open = live_checkouts(config)?;
            let worktrees = repo
                .entries
                .iter()
                .map(|entry| repo.info(entry, open.iter().find(|w| w.path == entry.path)))
                .collect::<Result<_>>()?;
            Ok(ResponseResult::WorktreeList {
                source: repo.source()?,
                worktrees,
            }
            .into())
        }
        Method::WorktreeOpen(p) => {
            ensure!(
                p.path.is_some() != p.branch.is_some(),
                "exactly one of path or branch is required"
            );
            let _lock = lock(config)?;
            let repo = Repo::resolve(config, pinned, &p.workspace_id, &p.cwd, p.trust_repository)?;
            let entry = repo.find(p.path.as_deref(), p.branch.as_deref())?;
            let (workspace, tab, root_pane, already_open) =
                repo.open(config, entry, p.label.as_deref(), p.focus)?;
            let mut worktree = repo.info(entry, None)?;
            worktree.open_workspace_id = Some(workspace.workspace_id.clone());
            Ok(ResponseResult::WorktreeOpened {
                workspace,
                tab,
                root_pane,
                worktree,
                already_open,
            }
            .into())
        }
        Method::WorktreeCreate(p) => {
            let _lock = lock(config)?;
            let mut repo =
                Repo::resolve(config, pinned, &p.workspace_id, &p.cwd, p.trust_repository)?;
            validate_label(p.label.as_deref())?;
            let branch = match &p.branch {
                Some(name) => name.clone(),
                None => format!(
                    "worktree/{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)?
                        .as_nanos()
                ),
            };
            let path = match &p.path {
                Some(path) => user_path(path)?,
                None => config
                    .join("herdr/worktrees")
                    .join(repo.name()?)
                    .join(branch.replace('/', "-")),
            };
            let entry = repo.create_checkout(&path, &branch, p.base.as_deref())?;
            let (workspace, tab, root_pane, _) = repo
                .open(config, &entry, p.label.as_deref(), p.focus)
                .with_context(|| {
                    format!(
                        "Git created {} but Neordr could not open it. Retry with Open worktree",
                        path.display()
                    )
                })?;
            let mut worktree = repo.info(&entry, None)?;
            worktree.open_workspace_id = Some(workspace.workspace_id.clone());
            Ok(ResponseResult::WorktreeCreated {
                workspace,
                tab,
                root_pane,
                worktree,
            }
            .into())
        }
        _ => unreachable!("dispatch only handles worktree operations"),
    };
    matches!(
        method,
        Method::WorktreeList(_) | Method::WorktreeOpen(_) | Method::WorktreeCreate(_)
    )
    .then(run)
}

fn lock(config: &Path) -> Result<File> {
    let root = config.join("herdr");
    fs::create_dir_all(&root)?;
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(root.join("neordr-worktrees.lock"))?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() == std::io::ErrorKind::WouldBlock {
            bail!("another Neordr worktree operation is in progress; retry");
        }
        return Err(error.into());
    }
    Ok(file)
}

fn user_path(path: &str) -> Result<PathBuf> {
    let path = if let Some(tail) = path.strip_prefix("~/") {
        PathBuf::from(std::env::var_os("HOME").context("HOME is unset")?).join(tail)
    } else {
        PathBuf::from(path)
    };
    ensure!(path.is_absolute(), "worktree path must be absolute");
    Ok(path)
}

fn path_text(path: &Path) -> Result<&str> {
    path.to_str().context("worktree path is not UTF-8")
}

fn validate_label(label: Option<&str>) -> Result<()> {
    ensure!(
        label.is_none_or(|label| !label.chars().any(char::is_control)),
        "workspace label contains control characters"
    );
    Ok(())
}

fn git(cwd: &Path, trust: bool) -> Command {
    let mut command = Command::new("git");
    command
        .stdin(Stdio::null())
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0");
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_NAMESPACE",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
    ] {
        command.env_remove(key);
    }
    if trust {
        let mut setting = std::ffi::OsString::from("safe.directory=");
        setting.push(cwd);
        command.arg("-c").arg(setting);
    }
    command
}

fn git_output(command: &mut Command, operation: &str) -> Result<String> {
    let output = command
        .output()
        .with_context(|| format!("run git {operation}"))?;
    ensure!(
        output.status.success(),
        "git {operation} failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    String::from_utf8(output.stdout)
        .with_context(|| format!("git {operation} returned non-UTF-8 data"))
}

fn git_path(command: &mut Command) -> Result<PathBuf> {
    let output = git_output(command, "rev-parse")?;
    let path = output.strip_suffix('\n').unwrap_or(&output);
    Path::new(path)
        .canonicalize()
        .with_context(|| format!("resolve Git path {path}"))
}

#[derive(Debug, Default)]
struct Entry {
    path: PathBuf,
    branch: Option<String>,
    bare: bool,
    detached: bool,
    prunable: bool,
}

fn parse_list(raw: &str) -> Result<Vec<Entry>> {
    raw.split("\0\0")
        .filter(|record| !record.is_empty())
        .map(|record| {
            let mut fields = record.split('\0');
            let path = fields
                .next()
                .and_then(|s| s.strip_prefix("worktree "))
                .context("invalid git worktree listing")?;
            let path = PathBuf::from(path);
            let mut entry = Entry {
                path: path.canonicalize().unwrap_or(path),
                ..Entry::default()
            };
            for field in fields {
                if let Some(branch) = field.strip_prefix("branch refs/heads/") {
                    entry.branch = Some(branch.into());
                } else if field == "bare" {
                    entry.bare = true;
                } else if field == "detached" {
                    entry.detached = true;
                } else if field == "prunable" || field.starts_with("prunable ") {
                    entry.prunable = true;
                }
            }
            Ok(entry)
        })
        .collect()
}

struct LiveCheckout {
    key: String,
    instance: Instance,
    path: PathBuf,
    workspace: WorkspaceInfo,
}

fn live_checkouts(config: &Path) -> Result<Vec<LiveCheckout>> {
    Ok(session::live_bridges(config)?
        .into_iter()
        .filter_map(|(session, instance)| {
            let workspace = backend::snapshot(&instance)
                .ok()?
                .workspaces
                .into_iter()
                .next()?;
            // An opened worktree remains the same workspace when a tab's local
            // cwd changes. Unmarked editors still use their starting location.
            let cwd = workspace
                .worktree
                .as_ref()
                .map_or(instance.cwd.as_str(), |worktree| {
                    worktree.checkout_path.as_str()
                });
            let path = Path::new(cwd).canonicalize().ok()?;
            Some(LiveCheckout {
                key: session.name,
                instance,
                path,
                workspace,
            })
        })
        .collect())
}

struct Repo {
    root: PathBuf,
    checkout: PathBuf,
    common: PathBuf,
    source_id: Option<String>,
    entries: Vec<Entry>,
    trust: bool,
}

impl Repo {
    fn resolve(
        config: &Path,
        pinned: Option<&Instance>,
        id: &Option<String>,
        cwd: &Option<String>,
        trust: bool,
    ) -> Result<Self> {
        ensure!(
            id.is_none() || cwd.is_none(),
            "specify workspace_id or cwd, not both"
        );
        let key = if let Some(id) = id {
            Some(
                id.split_once(':')
                    .context("invalid worktree workspace ID")?
                    .0
                    .to_owned(),
            )
        } else if cwd.is_none() && pinned.is_none() {
            selection::current(config)?.or_else(|| {
                let live = session::bridges(config).ok()?;
                (live.len() == 1).then(|| live[0].name.clone())
            })
        } else {
            None
        };
        let instance = match key {
            Some(key) => Some(session::inspect_bridge(&session::socket_path(
                config, &key,
            )?)?),
            None if cwd.is_none() => pinned.cloned(),
            None => None,
        };
        let (dir, source_id) = if let Some(instance) = instance {
            let workspace = backend::snapshot(&instance)?
                .workspaces
                .into_iter()
                .next()
                .context("workspace not found")?;
            ensure!(
                id.as_ref().is_none_or(|id| *id == workspace.workspace_id),
                "unknown or stale source workspace"
            );
            let cwd = workspace
                .worktree
                .map_or(instance.cwd, |worktree| worktree.checkout_path);
            (PathBuf::from(cwd), Some(workspace.workspace_id))
        } else {
            (
                user_path(
                    cwd.as_deref()
                        .context("select a workspace or specify its repository cwd")?,
                )?,
                None,
            )
        };
        let dir = dir
            .canonicalize()
            .context("source workspace directory does not exist")?;
        let checkout = git_path(git(&dir, trust).args(["rev-parse", "--show-toplevel"]))?;
        let common = git_path(git(&dir, trust).args([
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
        ]))?;
        let entries = Self::list(&checkout, trust)?;
        let root = entries
            .first()
            .context("Git returned no worktrees")?
            .path
            .clone();
        Ok(Self {
            root,
            checkout,
            common,
            source_id,
            entries,
            trust,
        })
    }

    fn list(checkout: &Path, trust: bool) -> Result<Vec<Entry>> {
        parse_list(&git_output(
            git(checkout, trust).args(["worktree", "list", "--porcelain", "-z"]),
            "worktree list",
        )?)
    }

    fn name(&self) -> Result<&str> {
        self.root
            .file_name()
            .and_then(|name| name.to_str())
            .context("invalid repository name")
    }

    fn source(&self) -> Result<WorktreeSourceInfo> {
        Ok(WorktreeSourceInfo {
            repo_key: path_text(&self.common)?.into(),
            repo_name: self.name()?.into(),
            repo_root: path_text(&self.root)?.into(),
            source_checkout_path: path_text(&self.checkout)?.into(),
            source_workspace_id: self.source_id.clone(),
        })
    }

    fn info(&self, entry: &Entry, opened: Option<&LiveCheckout>) -> Result<WorktreeInfo> {
        Ok(WorktreeInfo {
            path: path_text(&entry.path)?.into(),
            branch: entry.branch.clone(),
            is_bare: entry.bare,
            is_detached: entry.detached,
            is_prunable: entry.prunable,
            is_linked_worktree: entry.path != self.root,
            open_workspace_id: opened.map(|w| w.workspace.workspace_id.clone()),
            label: opened
                .map(|w| w.workspace.label.clone())
                .or_else(|| entry.branch.clone())
                .unwrap_or_else(|| {
                    entry
                        .path
                        .file_name()
                        .unwrap_or(entry.path.as_os_str())
                        .to_string_lossy()
                        .into_owned()
                }),
        })
    }

    fn find(&self, path: Option<&str>, branch: Option<&str>) -> Result<&Entry> {
        let path = path
            .map(user_path)
            .transpose()?
            .map(|p| p.canonicalize())
            .transpose()
            .context("worktree path is not an existing checkout")?;
        let mut matches = self.entries.iter().filter(|entry| {
            !entry.bare
                && !entry.prunable
                && if let Some(path) = &path {
                    *path == entry.path
                } else {
                    !entry.detached && entry.branch.as_deref() == branch
                }
        });
        let entry = matches
            .next()
            .context("no matching worktree in this repository")?;
        ensure!(
            matches.next().is_none(),
            "multiple worktrees match the requested branch"
        );
        Ok(entry)
    }

    fn create_checkout(&mut self, path: &Path, branch: &str, base: Option<&str>) -> Result<Entry> {
        ensure!(!branch.starts_with('-'), "invalid worktree branch name");
        let checked = git_output(
            git(&self.checkout, self.trust).args(["check-ref-format", "--branch", branch]),
            "check-ref-format",
        )?;
        ensure!(
            checked.strip_suffix('\n') == Some(branch),
            "invalid worktree branch name"
        );
        let full_branch = format!("refs/heads/{branch}");
        let exists = git(&self.checkout, self.trust)
            .args(["show-ref", "--verify", "--quiet", &full_branch])
            .status()?;
        ensure!(
            exists.success() || exists.code() == Some(1),
            "git could not check the requested branch"
        );
        ensure!(
            !exists.success() || base.is_none(),
            "a base cannot be set for an existing branch"
        );
        let mut command = git(&self.checkout, self.trust);
        command.args(["worktree", "add"]);
        if !exists.success() {
            command.args(["-b", branch]);
        }
        command.arg("--").arg(path);
        if exists.success() {
            command.arg(branch);
        } else if let Some(base) = base {
            let commit = git_output(
                git(&self.checkout, self.trust).args([
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{base}^{{commit}}"),
                ]),
                "rev-parse base",
            )?;
            command.arg(commit.trim());
        }
        git_output(&mut command, "worktree add")?;
        self.entries = Self::list(&self.checkout, self.trust).with_context(|| {
            format!("Git created {} but it could not be listed", path.display())
        })?;
        let path = path.canonicalize()?;
        let index = self
            .entries
            .iter()
            .position(|entry| entry.path == path)
            .context("new worktree missing from Git listing")?;
        Ok(self.entries.remove(index))
    }

    fn open(
        &self,
        config: &Path,
        entry: &Entry,
        label: Option<&str>,
        focus: bool,
    ) -> Result<(WorkspaceInfo, TabInfo, PaneInfo, bool)> {
        validate_label(label)?;
        let checkout =
            git_path(git(&entry.path, self.trust).args(["rev-parse", "--show-toplevel"]))?;
        let common = git_path(git(&entry.path, self.trust).args([
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
        ]))?;
        ensure!(
            checkout == entry.path && common == self.common,
            "worktree repository changed since discovery"
        );
        let metadata = WorkspaceWorktreeInfo {
            repo_key: path_text(&self.common)?.into(),
            repo_name: self.name()?.into(),
            repo_root: path_text(&self.root)?.into(),
            checkout_path: path_text(&entry.path)?.into(),
            is_linked_worktree: entry.path != self.root,
        };
        let live = live_checkouts(config)?;
        if metadata.is_linked_worktree
            && let Some(parent) = live
                .iter()
                .find(|w| w.path == self.root && w.workspace.worktree.is_none())
        {
            // Group under the already open parent when possible. A busy parent
            // must not prevent opening a different editor.
            let _ = editors::set_worktree(
                &parent.instance,
                &WorkspaceWorktreeInfo {
                    checkout_path: metadata.repo_root.clone(),
                    is_linked_worktree: false,
                    ..metadata.clone()
                },
            );
        }
        if let Some(existing) = live.iter().find(|w| w.path == entry.path) {
            editors::set_worktree(&existing.instance, &metadata)?;
            if let Some(label) = label {
                backend::dispatch(
                    &existing.instance,
                    &crate::api::Command::Herdr(Method::WorkspaceRename(WorkspaceRenameParams {
                        workspace_id: existing.workspace.workspace_id.clone(),
                        label: label.into(),
                    })),
                )?;
            }
            let snapshot = backend::snapshot(&existing.instance)?;
            let mut workspace = snapshot
                .workspaces
                .into_iter()
                .next()
                .context("workspace disappeared")?;
            let pane = snapshot
                .panes
                .iter()
                .find(|p| p.info.focused)
                .or_else(|| snapshot.panes.first())
                .context("workspace has no pane")?;
            let tab = snapshot
                .tabs
                .into_iter()
                .find(|t| t.tab_id == pane.info.tab_id)
                .context("workspace has no tab")?;
            if focus {
                selection::remember(config, &existing.key)?;
            }
            workspace.focused =
                selection::current(config)?.as_deref() == Some(existing.key.as_str());
            return Ok((workspace, tab, pane.info.clone(), true));
        }
        let reply = editors::create_with_worktree(
            config,
            &WorkspaceCreateParams {
                source_workspace_id: None,
                cwd: Some(path_text(&entry.path)?.into()),
                label: label.map(str::to_owned),
                focus,
                env: Default::default(),
            },
            None,
            Some(&metadata),
        )?;
        let ResponseResult::WorkspaceCreated {
            mut workspace,
            tab,
            root_pane,
        } = reply.result
        else {
            bail!("invalid workspace creation response");
        };
        workspace.focused = focus;
        Ok((workspace, tab, root_pane, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_preserves_paths_and_worktree_states() {
        let entries = parse_list("worktree /repo with spaces\0HEAD 123\0branch refs/heads/main\0\0worktree /a\nb\0HEAD 456\0detached\0prunable gitdir missing\0\0").unwrap();
        assert_eq!(entries[0].branch.as_deref(), Some("main"));
        assert_eq!(entries[0].path, Path::new("/repo with spaces"));
        assert_eq!(entries[1].path, Path::new("/a\nb"));
        assert!(entries[1].detached && entries[1].prunable);
    }
}
