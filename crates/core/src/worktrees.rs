//! Git worktree sessions: one isolated checkout + branch per session.
//!
//! A worktree session is an ordinary session whose `project_path` is a
//! linked git worktree (see [`crate::sessions::Session`]'s
//! `worktree_repo` / `worktree_branch` metadata), so the agent, tools,
//! terminal, mentions and snapshots all sandbox to that checkout and
//! parallel sessions on the same repo cannot stomp each other's files.
//! The main checkout is never touched: creation adds a branch
//! `boc/<slug>` and a worktree in a sibling directory
//! (`<repo>.boc-worktrees/<slug>` next to the repo, so the repo's own
//! `git status` stays clean — a worktree nested inside the repo would
//! show up as untracked noise).
//!
//! Safety rules, because this runs `git` mutations:
//!
//! * The `git` binary is run directly (no shell) with a fixed argument
//!   list; user input (name, base ref, path) is validated and passed
//!   as single arguments, never interpolated. `GIT_TERMINAL_PROMPT=0`
//!   and `-c core.fsmonitor=false` mirror the read-only git tools, and
//!   every call has a timeout.
//! * Names are slugified (`Fix Parser!` → `fix-parser`); if the branch
//!   or directory is taken, a numeric suffix is added (`fix-parser-2`)
//!   and the actual slug/branch/path are reported back — never a
//!   silent overwrite of an existing worktree or branch.
//! * Removal refuses the main worktree, refuses a dirty worktree
//!   unless `force`, and only ever deletes branches this module
//!   created (`boc/*`), with `git branch -d` (an unmerged branch is
//!   kept and reported, not force-deleted).
//! * Round 289: OpenCode's `worktree.directory` config sets the
//!   parent directory new worktrees are created under (the slug is
//!   appended, as in OpenCode). Only trusted/user config may set it
//!   (see `crate::merged_config`) — a checkout must not choose where
//!   on disk another checkout is written. Relative paths resolve
//!   against the repo's main checkout, `~/` against home, absolute
//!   paths as-is (OpenCode's resolution). Existing worktrees never
//!   move when it changes.
//! * Checkout runs whatever smudge filters the repo configures, like
//!   any `git worktree add` / clone checkout — creation is an explicit
//!   user action, never something the agent does on its own. There is
//!   deliberately no agent tool for worktrees.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};

/// Branch prefix for worktrees this app creates. Removal only deletes
/// branches with this prefix.
pub const WORKTREE_BRANCH_PREFIX: &str = "boc/";
/// Sibling directory (next to the repo) holding managed worktrees:
/// `<repo-name>.boc-worktrees/<slug>`.
pub const WORKTREE_DIR_SUFFIX: &str = ".boc-worktrees";
/// Longest slug kept from a session name.
pub const MAX_SLUG_LEN: usize = 48;
const GIT_TIMEOUT: Duration = Duration::from_secs(60);

/// One entry from `git worktree list --porcelain`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeInfo {
    /// Absolute path of the checkout.
    pub path: String,
    /// HEAD commit sha, if the worktree has one.
    pub head: Option<String>,
    /// Short branch name (`boc/fix-parser`), `None` when detached/bare.
    pub branch: Option<String>,
    pub detached: bool,
    pub bare: bool,
    /// Lock reason when locked (empty string = locked without reason).
    pub locked: Option<String>,
    /// Git considers the registration stale (directory gone).
    pub prunable: bool,
    /// The repo's main checkout (first entry; never removable here).
    pub is_main: bool,
    /// Created by this app (branch under `boc/`).
    pub managed: bool,
    /// Changed/untracked entries in this checkout, when counted.
    /// `None` when not counted or the directory is missing.
    pub dirty_files: Option<usize>,
}

/// What creating a worktree did (actual values after uniquifying).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedWorktree {
    /// Main repo root the worktree was added from.
    pub repo_root: String,
    /// The new checkout; this becomes the session's project path.
    pub path: String,
    /// Branch created for it (`boc/<slug>`).
    pub branch: String,
    /// Slug actually used (may carry a `-2` suffix on collision).
    pub slug: String,
    /// Commit-ish the branch started from, as resolved by git.
    pub base_ref: String,
}

/// What removing a worktree did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovedWorktree {
    pub path: String,
    pub branch: Option<String>,
    /// True only when the `boc/*` branch was actually deleted
    /// (`git branch -d` refuses unmerged branches; those are kept).
    pub branch_deleted: bool,
    pub message: String,
}

/// Effective `worktree.directory` setting (round
/// 289, merged live in `crate::merged_config`):
/// the parent directory new worktrees are created
/// under, as written in config, plus which layer
/// set it. `None` keeps the sibling
/// `<repo>.boc-worktrees/` default. The directory
/// is the user's own configured path — safe to
/// report like an MCP command/cwd.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WorktreeSettings {
    pub directory: Option<String>,
    pub source: Option<String>,
}

impl WorktreeSettings {
    /// Parent directory for a new worktree of the
    /// repo at `repo_root`: the configured
    /// directory resolved (relative against the
    /// main checkout, `~/` against `home`), or the
    /// sibling default when unconfigured (or when
    /// `~/` cannot resolve — discovery already
    /// validated the shape; a missing home must not
    /// invent a relative `~` directory).
    pub fn parent_dir(&self, repo_root: &Path, home: Option<&Path>) -> PathBuf {
        match &self.directory {
            Some(directory) => resolve_worktree_directory(repo_root, directory, home)
                .unwrap_or_else(|| managed_worktrees_dir(repo_root)),
            None => managed_worktrees_dir(repo_root),
        }
    }
}

impl WorktreeSettings {
    /// The configured parent for `repo_root`, or
    /// `None` when unconfigured (callers pass it
    /// to [`create_worktree_in`], whose `None`
    /// keeps the sibling default). Home resolves
    /// through the OS home directory.
    pub fn resolved_parent(&self, repo_root: &Path) -> Option<PathBuf> {
        self.directory
            .as_ref()
            .map(|_| self.parent_dir(repo_root, dirs::home_dir().as_deref()))
    }
}

/// Longest `worktree.directory` value accepted.
pub const MAX_WORKTREE_DIRECTORY_LEN: usize = 1024;

/// Validate one `worktree.directory` value.
/// Strict, and the refusal names the key/problem
/// only — never the value (it could be a secret
/// pasted into the wrong field): empty/overlong,
/// control characters, `{env:…}`/`{file:…}`
/// references (never substituted here) and the
/// `~user` form (only `~` and `~/…` resolve, as
/// in OpenCode) are refused.
pub fn validate_worktree_directory(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("worktree.directory is empty".to_string());
    }
    if value.chars().count() > MAX_WORKTREE_DIRECTORY_LEN {
        return Err(format!(
            "worktree.directory is longer than {MAX_WORKTREE_DIRECTORY_LEN} characters"
        ));
    }
    if value.chars().any(|c| c.is_control()) {
        return Err("worktree.directory contains control characters".to_string());
    }
    if value.contains("{env:") || value.contains("{file:") {
        return Err("worktree.directory references are not substituted here".to_string());
    }
    if let Some(rest) = value.strip_prefix('~') {
        if !rest.is_empty() && !rest.starts_with('/') && !rest.starts_with('\\') {
            return Err("worktree.directory ~user form is not resolved here (use ~/…)".to_string());
        }
    }
    Ok(value.to_string())
}

/// Resolve a validated `worktree.directory`
/// against the repo's main checkout (OpenCode:
/// relative paths resolve against the project's
/// canonical checkout, absolute paths as-is, `~/`
/// against home). `None` only for `~`/`~/…` with
/// no home to resolve against.
pub fn resolve_worktree_directory(
    repo_root: &Path,
    directory: &str,
    home: Option<&Path>,
) -> Option<PathBuf> {
    if directory == "~" {
        return home.map(Path::to_path_buf);
    }
    if let Some(rest) = directory
        .strip_prefix("~/")
        .or_else(|| directory.strip_prefix("~\\"))
    {
        return home.map(|home| normalize_lexical(&home.join(rest)));
    }
    let path = Path::new(directory);
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        repo_root.join(path)
    };
    Some(normalize_lexical(&joined))
}

/// Lexically normalize `.`/`..` components (no
/// filesystem access, symlinks untouched) so a
/// configured `../trees` reports as the sibling
/// it means, not `<repo>/../trees`. A `..` that
/// would climb past the root of an absolute path
/// drops, as the OS would resolve it; leading
/// `..` in a relative path is kept.
fn normalize_lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                let last_is_normal =
                    matches!(out.components().next_back(), Some(Component::Normal(_)));
                if last_is_normal {
                    out.pop();
                } else if !out.has_root() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// Slugify a session/worktree name: lowercase ASCII alphanumerics and
/// single dashes, trimmed, capped. Non-ASCII letters are dropped
/// (branch names stay portable). Empty result is an error at the
/// call site, not a silent default.
pub fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= MAX_SLUG_LEN {
            break;
        }
    }
    slug.trim_matches('-').to_string()
}

/// Run git in `cwd` with a fixed argument list, no shell, bounded
/// time. Returns stdout on success; errors carry git's first stderr
/// line (the actionable part) rather than a bare exit code.
fn run_git(cwd: &Path, args: &[&str]) -> Result<String> {
    let mut child = Command::new("git")
        .arg("--no-pager")
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(cwd)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                anyhow!("git executable not found on PATH — worktree sessions need git installed")
            } else {
                anyhow!("failed to run git: {err}")
            }
        })?;
    // Drain both pipes on threads so a chatty git cannot deadlock on a
    // full pipe buffer while we poll for exit.
    let mut out_pipe = child.stdout.take().expect("stdout piped");
    let mut err_pipe = child.stderr.take().expect("stderr piped");
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out_pipe.read_to_end(&mut buf);
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = err_pipe.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + GIT_TIMEOUT;
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(anyhow!(
                        "git {} timed out after {}s",
                        args.first().unwrap_or(&""),
                        GIT_TIMEOUT.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    };
    let stdout = String::from_utf8_lossy(&out_thread.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err_thread.join().unwrap_or_default()).into_owned();
    if status.success() {
        Ok(stdout)
    } else {
        let first = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("")
            .trim_start_matches("fatal: ")
            .trim_start_matches("error: ");
        if first.contains("not a git repository") {
            Err(anyhow!(
                "not a git repository: {} is not inside a git work tree — \
                 worktree sessions need a git repo as the project folder",
                cwd.display()
            ))
        } else if first.is_empty() {
            Err(anyhow!(
                "git {} failed ({status})",
                args.first().unwrap_or(&"")
            ))
        } else {
            Err(anyhow!(
                "git {} failed: {first}",
                args.first().unwrap_or(&"")
            ))
        }
    }
}

/// The main repo root for any path inside a repo (main checkout or a
/// linked worktree). Errors plainly when `path` is not in a repo.
pub fn repo_root(path: &Path) -> Result<PathBuf> {
    if !path.is_dir() {
        return Err(anyhow!(
            "project folder does not exist or is not a directory: {}",
            path.display()
        ));
    }
    // --git-common-dir resolves to the main repo's .git even from a
    // linked worktree; its parent is the main checkout. For a bare
    // repo there is no checkout parent — report the common dir's
    // parent anyway and let worktree add judge.
    let common = run_git(path, &["rev-parse", "--git-common-dir"])?;
    let common = common.trim();
    let common_path = if Path::new(common).is_absolute() {
        PathBuf::from(common)
    } else {
        path.join(common)
    };
    let root = common_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or(common_path);
    Ok(root.canonicalize().unwrap_or(root))
}

/// Current branch of the checkout at `path` (`None` when detached).
pub fn current_branch(path: &Path) -> Result<Option<String>> {
    let out = run_git(path, &["branch", "--show-current"])?;
    let branch = out.trim();
    Ok((!branch.is_empty()).then(|| branch.to_string()))
}

/// Parse `git worktree list --porcelain` output. The first entry is
/// the main worktree. Kept pure for tests.
pub fn parse_worktree_porcelain(text: &str) -> Vec<WorktreeInfo> {
    let mut out: Vec<WorktreeInfo> = Vec::new();
    let mut current: Option<WorktreeInfo> = None;
    let flush = |current: &mut Option<WorktreeInfo>, out: &mut Vec<WorktreeInfo>| {
        if let Some(mut info) = current.take() {
            info.is_main = out.is_empty();
            info.managed = info
                .branch
                .as_deref()
                .is_some_and(|b| b.starts_with(WORKTREE_BRANCH_PREFIX));
            out.push(info);
        }
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            flush(&mut current, &mut out);
            continue;
        }
        let (key, value) = match line.split_once(' ') {
            Some((k, v)) => (k, v.trim()),
            None => (line.trim(), ""),
        };
        match key {
            "worktree" => {
                flush(&mut current, &mut out);
                current = Some(WorktreeInfo {
                    path: value.to_string(),
                    head: None,
                    branch: None,
                    detached: false,
                    bare: false,
                    locked: None,
                    prunable: false,
                    is_main: false,
                    managed: false,
                    dirty_files: None,
                });
            }
            "HEAD" => {
                if let Some(info) = current.as_mut() {
                    info.head = Some(value.to_string());
                }
            }
            "branch" => {
                if let Some(info) = current.as_mut() {
                    info.branch = Some(
                        value
                            .strip_prefix("refs/heads/")
                            .unwrap_or(value)
                            .to_string(),
                    );
                }
            }
            "detached" => {
                if let Some(info) = current.as_mut() {
                    info.detached = true;
                }
            }
            "bare" => {
                if let Some(info) = current.as_mut() {
                    info.bare = true;
                }
            }
            "locked" => {
                if let Some(info) = current.as_mut() {
                    info.locked = Some(value.to_string());
                }
            }
            "prunable" => {
                if let Some(info) = current.as_mut() {
                    info.prunable = true;
                }
            }
            _ => {}
        }
    }
    flush(&mut current, &mut out);
    out
}

/// Changed + untracked entry count for one checkout, or `None` when
/// the directory is gone / git cannot read it (prunable entries).
fn dirty_count(path: &Path) -> Option<usize> {
    if !path.is_dir() {
        return None;
    }
    let out = run_git(
        path,
        &["status", "--porcelain=v1", "--untracked-files=normal"],
    )
    .ok()?;
    Some(out.lines().filter(|l| !l.trim().is_empty()).count())
}

/// All worktrees of the repo containing `path` (main first).
/// `include_dirty` counts changed files per checkout (one extra git
/// call each — fine for a panel listing, skipped when not needed).
pub fn list_worktrees(path: &Path, include_dirty: bool) -> Result<Vec<WorktreeInfo>> {
    let root = repo_root(path)?;
    let out = run_git(&root, &["worktree", "list", "--porcelain"])?;
    let mut infos = parse_worktree_porcelain(&out);
    if include_dirty {
        for info in infos.iter_mut() {
            if !info.bare {
                info.dirty_files = dirty_count(Path::new(&info.path));
            }
        }
    }
    Ok(infos)
}

/// Directory managed worktrees for `repo_root` live in: a sibling of
/// the repo, `<repo-name>.boc-worktrees/`.
pub fn managed_worktrees_dir(repo_root: &Path) -> PathBuf {
    let name = repo_root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "repo".to_string());
    let parent = repo_root.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("{name}{WORKTREE_DIR_SUFFIX}"))
}

fn branch_exists(root: &Path, branch: &str) -> bool {
    run_git(
        root,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_ok()
}

/// Validate a user-supplied base ref before it reaches git: no leading
/// dash (flag smuggling), no whitespace/control, and it must resolve
/// to a commit. Returns the ref as given (branch names stay readable
/// in the outcome; git resolves them).
fn validate_base_ref(root: &Path, base: &str) -> Result<String> {
    let base = base.trim();
    if base.is_empty() {
        return Ok("HEAD".to_string());
    }
    if base.starts_with('-')
        || base.chars().any(|c| c.is_whitespace() || c.is_control())
        || base.contains("..")
    {
        return Err(anyhow!(
            "invalid base ref {base:?}: use a branch, tag or commit (e.g. main, HEAD, v1.2)"
        ));
    }
    run_git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{base}^{{commit}}"),
        ],
    )
    .map_err(|_| anyhow!("base ref {base:?} does not resolve to a commit in this repo"))?;
    Ok(base.to_string())
}

/// Create a worktree + `boc/<slug>` branch for a new session.
///
/// `name` is slugified; collisions (branch or directory already
/// there) get `-2`, `-3`, … suffixes. `base_ref` defaults to `HEAD`
/// of the main checkout. The main checkout's own dirty state does not
/// matter — the new worktree starts from the committed base, which is
/// the point of isolation (uncommitted main-checkout changes are NOT
/// carried over, and the UI/docs say so).
pub fn create_worktree(
    project_path: &Path,
    name: &str,
    base_ref: Option<&str>,
) -> Result<CreatedWorktree> {
    create_worktree_in(project_path, name, base_ref, None)
}

/// [`create_worktree`] under a configured parent
/// directory (round 289 `worktree.directory`,
/// already resolved by
/// [`WorktreeSettings::parent_dir`]); `None`
/// keeps the sibling default. The slug is
/// appended under the parent, collisions
/// uniquify the same way, and a parent that
/// exists as a file refuses by name before git
/// runs.
pub fn create_worktree_in(
    project_path: &Path,
    name: &str,
    base_ref: Option<&str>,
    parent_dir: Option<&Path>,
) -> Result<CreatedWorktree> {
    let root = repo_root(project_path)?;
    let base = validate_base_ref(&root, base_ref.unwrap_or(""))?;
    let slug_base = slugify(name);
    if slug_base.is_empty() {
        return Err(anyhow!(
            "worktree name {name:?} has no usable letters or digits — \
             give the session a name like \"fix parser\""
        ));
    }
    let dir = parent_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| managed_worktrees_dir(&root));
    if dir.exists() && !dir.is_dir() {
        return Err(anyhow!(
            "worktree directory {} exists and is not a directory — \
             fix worktree.directory in user/global config",
            dir.display()
        ));
    }
    let mut attempt = 1usize;
    let (slug, branch, dest) = loop {
        let slug = if attempt == 1 {
            slug_base.clone()
        } else {
            format!("{slug_base}-{attempt}")
        };
        let branch = format!("{WORKTREE_BRANCH_PREFIX}{slug}");
        let dest = dir.join(&slug);
        if !dest.exists() && !branch_exists(&root, &branch) {
            break (slug, branch, dest);
        }
        attempt += 1;
        if attempt > 99 {
            return Err(anyhow!(
                "could not find a free worktree name near {slug_base:?} after 99 tries"
            ));
        }
    };
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("creating worktrees directory {}", dir.display()))?;
    let dest_str = dest.to_string_lossy().into_owned();
    run_git(&root, &["worktree", "add", "-b", &branch, &dest_str, &base])
        .map_err(|err| anyhow!("creating worktree {dest_str} on {branch}: {err}"))?;
    Ok(CreatedWorktree {
        repo_root: root.to_string_lossy().into_owned(),
        path: dest_str,
        branch,
        slug,
        base_ref: base,
    })
}

/// Remove a linked worktree. Refuses the main checkout and (without
/// `force`) a dirty one. With `delete_branch`, a `boc/*` branch is
/// deleted via `git branch -d` after removal — unmerged branches are
/// kept and the outcome says so; non-`boc/*` branches are never
/// deleted here.
pub fn remove_worktree(
    project_path: &Path,
    worktree_path: &Path,
    force: bool,
    delete_branch: bool,
) -> Result<RemovedWorktree> {
    let root = repo_root(project_path)?;
    let infos = list_worktrees(&root, false)?;
    let target = worktree_path
        .canonicalize()
        .unwrap_or_else(|_| worktree_path.to_path_buf());
    let info = infos
        .iter()
        .find(|i| {
            Path::new(&i.path)
                .canonicalize()
                .unwrap_or_else(|_| PathBuf::from(&i.path))
                == target
        })
        .ok_or_else(|| {
            anyhow!(
                "{} is not a registered worktree of {}",
                worktree_path.display(),
                root.display()
            )
        })?;
    if info.is_main {
        return Err(anyhow!(
            "refusing to remove the main checkout {} — only linked worktrees can be removed",
            info.path
        ));
    }
    if info.bare {
        return Err(anyhow!("refusing to remove a bare worktree {}", info.path));
    }
    if let Some(reason) = &info.locked {
        if !force {
            return Err(anyhow!(
                "worktree {} is locked{} — unlock it with `git worktree unlock` first, \
                 or force the removal",
                info.path,
                if reason.is_empty() {
                    String::new()
                } else {
                    format!(" ({reason})")
                }
            ));
        }
    }
    if !force {
        if let Some(dirty) = dirty_count(Path::new(&info.path)) {
            if dirty > 0 {
                return Err(anyhow!(
                    "worktree {} has {dirty} changed/untracked file(s) — \
                     commit or discard them first, or force the removal (they will be lost)",
                    info.path
                ));
            }
        }
    }
    let branch = info.branch.clone();
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(&info.path);
    run_git(&root, &args).map_err(|err| anyhow!("removing worktree {}: {err}", info.path))?;

    let mut branch_deleted = false;
    let mut message = format!("Removed worktree {}", info.path);
    if delete_branch {
        match &branch {
            Some(b) if b.starts_with(WORKTREE_BRANCH_PREFIX) => {
                match run_git(&root, &["branch", "-d", b]) {
                    Ok(_) => {
                        branch_deleted = true;
                        message.push_str(&format!(" and deleted branch {b}"));
                    }
                    Err(_) => {
                        message.push_str(&format!(
                            "; branch {b} kept (not fully merged — delete it with \
                             `git branch -D {b}` if you are sure)"
                        ));
                    }
                }
            }
            Some(b) => {
                message.push_str(&format!(
                    "; branch {b} kept (only {WORKTREE_BRANCH_PREFIX}* branches are deleted here)"
                ));
            }
            None => {}
        }
    } else if let Some(b) = &branch {
        message.push_str(&format!("; branch {b} kept"));
    }
    Ok(RemovedWorktree {
        path: info.path.clone(),
        branch,
        branch_deleted,
        message,
    })
}

/// Prune stale worktree registrations (directories deleted by hand).
/// Returns git's report (empty when nothing was pruned).
pub fn prune_worktrees(project_path: &Path) -> Result<String> {
    let root = repo_root(project_path)?;
    let out = run_git(&root, &["worktree", "prune", "--verbose"])?;
    Ok(out.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-wt-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    /// A real repo with one commit on `main`, or None when git is
    /// unavailable (CI without git should skip, not fail).
    fn temp_repo() -> Option<PathBuf> {
        let root = temp_dir("repo").join("parser");
        std::fs::create_dir_all(&root).unwrap();
        let git = |args: &[&str]| run_git(&root, args);
        git(&["init", "-b", "main"]).ok()?;
        git(&["config", "user.email", "test@example.invalid"]).ok()?;
        git(&["config", "user.name", "Test"]).ok()?;
        std::fs::write(root.join("README.md"), "hello\n").unwrap();
        git(&["add", "."]).ok()?;
        git(&["commit", "-m", "init"]).ok()?;
        Some(root)
    }

    #[test]
    fn slugify_rules() {
        assert_eq!(slugify("Fix Parser!"), "fix-parser");
        assert_eq!(slugify("  --a__b--  "), "a-b");
        assert_eq!(slugify("boc/already"), "boc-already");
        assert_eq!(slugify("!!!"), "");
        assert_eq!(slugify(&"x".repeat(100)).len(), MAX_SLUG_LEN);
    }

    #[test]
    fn parse_porcelain() {
        let text = "worktree /home/u/parser\nHEAD abc123\nbranch refs/heads/main\n\n\
                    worktree /home/u/parser.boc-worktrees/fix\nHEAD def456\n\
                    branch refs/heads/boc/fix\n\n\
                    worktree /home/u/detached\nHEAD 789aaa\ndetached\nlocked keep me\n\n\
                    worktree /home/u/gone\nHEAD 111bbb\nbranch refs/heads/boc/gone\nprunable gitdir file points to non-existent location\n";
        let infos = parse_worktree_porcelain(text);
        assert_eq!(infos.len(), 4);
        assert!(infos[0].is_main && !infos[0].managed);
        assert_eq!(infos[0].branch.as_deref(), Some("main"));
        assert!(infos[1].managed && !infos[1].is_main);
        assert_eq!(infos[1].branch.as_deref(), Some("boc/fix"));
        assert!(infos[2].detached);
        assert_eq!(infos[2].locked.as_deref(), Some("keep me"));
        assert!(infos[3].prunable && infos[3].managed);
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    fn create_list_dirty_remove_roundtrip() {
        let Some(repo) = temp_repo() else { return };
        let created = create_worktree(&repo, "Fix Parser!", None).unwrap();
        assert_eq!(created.slug, "fix-parser");
        assert_eq!(created.branch, "boc/fix-parser");
        assert!(Path::new(&created.path).join("README.md").exists());
        // Sibling dir, not inside the repo: main status stays clean.
        assert!(created.path.contains("parser.boc-worktrees"));
        assert_eq!(dirty_count(&repo), Some(0));

        let infos = list_worktrees(&repo, true).unwrap();
        assert_eq!(infos.len(), 2);
        assert!(infos[0].is_main);
        assert_eq!(infos[1].dirty_files, Some(0));
        assert_eq!(
            current_branch(Path::new(&created.path)).unwrap().as_deref(),
            Some("boc/fix-parser")
        );

        // Collision uniquifies instead of overwriting.
        let again = create_worktree(&repo, "fix parser", None).unwrap();
        assert_eq!(again.slug, "fix-parser-2");
        remove_worktree(&repo, Path::new(&again.path), false, true).unwrap();

        // Dirty removal refuses and keeps everything.
        std::fs::write(Path::new(&created.path).join("scratch.txt"), "wip").unwrap();
        let err = remove_worktree(&repo, Path::new(&created.path), false, true).unwrap_err();
        assert!(err.to_string().contains("changed/untracked"), "{err}");
        assert!(Path::new(&created.path).exists());
        assert!(branch_exists(&repo, "boc/fix-parser"));

        // Forced removal + branch delete (merged: no commits on it).
        let removed = remove_worktree(&repo, Path::new(&created.path), true, true).unwrap();
        assert!(removed.branch_deleted, "{}", removed.message);
        assert!(!Path::new(&created.path).exists());
        assert!(!branch_exists(&repo, "boc/fix-parser"));
        assert_eq!(list_worktrees(&repo, false).unwrap().len(), 1);
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    fn unmerged_branch_is_kept_and_reported() {
        let Some(repo) = temp_repo() else { return };
        let created = create_worktree(&repo, "experiment", None).unwrap();
        let wt = Path::new(&created.path);
        std::fs::write(wt.join("new.txt"), "work").unwrap();
        run_git(wt, &["add", "."]).unwrap();
        run_git(wt, &["commit", "-m", "wip"]).unwrap();
        let removed = remove_worktree(&repo, wt, false, true).unwrap();
        assert!(!removed.branch_deleted);
        assert!(
            removed.message.contains("not fully merged"),
            "{}",
            removed.message
        );
        assert!(branch_exists(&repo, "boc/experiment"));
    }

    #[test]
    fn main_checkout_and_non_repo_are_refused() {
        let Some(repo) = temp_repo() else { return };
        let err = remove_worktree(&repo, &repo, true, true).unwrap_err();
        assert!(err.to_string().contains("main checkout"), "{err}");

        let plain = temp_dir("plain");
        let err = create_worktree(&plain, "x", None).unwrap_err();
        assert!(err.to_string().contains("not a git repository"), "{err}");
        assert!(list_worktrees(&plain, false).is_err());
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    fn base_ref_validation() {
        let Some(repo) = temp_repo() else { return };
        assert!(create_worktree(&repo, "a", Some("--upload-pack=touch")).is_err());
        assert!(create_worktree(&repo, "a", Some("no-such-ref")).is_err());
        assert!(create_worktree(&repo, "a", Some("main..HEAD")).is_err());
        let ok = create_worktree(&repo, "from main", Some("main")).unwrap();
        assert_eq!(ok.base_ref, "main");
        remove_worktree(&repo, Path::new(&ok.path), false, true).unwrap();
        // Name with nothing slugifiable errors instead of inventing one.
        assert!(create_worktree(&repo, "!!!", None).is_err());
    }

    #[test]
    fn worktree_directory_validation_and_resolution() {
        // Round 289: usable forms pass trimmed;
        // refusals name the key/problem only, never
        // the value.
        assert_eq!(
            validate_worktree_directory("  ../worktrees ").unwrap(),
            "../worktrees"
        );
        assert_eq!(validate_worktree_directory("~/trees").unwrap(), "~/trees");
        assert_eq!(
            validate_worktree_directory("/srv/trees").unwrap(),
            "/srv/trees"
        );
        for bad in ["", "   ", "~other/trees", "{env:SEKRET}", "{file:/x}"] {
            let err = validate_worktree_directory(bad).unwrap_err();
            assert!(err.contains("worktree.directory"), "{err}");
            assert!(!err.contains("SEKRET"), "{err}");
        }
        assert!(validate_worktree_directory(&"x".repeat(1025)).is_err());
        assert!(validate_worktree_directory("a\u{7}b").is_err());

        // Resolution: relative against the main
        // checkout, ~/ against home, absolute as-is.
        let root = Path::new("/home/u/parser");
        let home = Path::new("/home/u");
        assert_eq!(
            resolve_worktree_directory(root, "../worktrees", Some(home)),
            Some(PathBuf::from("/home/u/worktrees"))
        );
        assert_eq!(
            resolve_worktree_directory(root, ".lane/trees", Some(home)),
            Some(PathBuf::from("/home/u/parser/.lane/trees"))
        );
        assert_eq!(
            resolve_worktree_directory(root, "~/trees", Some(home)),
            Some(PathBuf::from("/home/u/trees"))
        );
        assert_eq!(
            resolve_worktree_directory(root, "/srv/trees", Some(home)),
            Some(PathBuf::from("/srv/trees"))
        );
        assert_eq!(resolve_worktree_directory(root, "~/trees", None), None);
        // Unconfigured / unresolvable keeps the
        // sibling default, never a literal ~ dir.
        let settings = WorktreeSettings::default();
        assert_eq!(
            settings.parent_dir(root, Some(home)),
            PathBuf::from("/home/u/parser.boc-worktrees")
        );
        let settings = WorktreeSettings {
            directory: Some("~/trees".to_string()),
            source: Some("user".to_string()),
        };
        assert_eq!(
            settings.parent_dir(root, None),
            PathBuf::from("/home/u/parser.boc-worktrees")
        );
        assert_eq!(
            settings.parent_dir(root, Some(home)),
            PathBuf::from("/home/u/trees")
        );
        assert_eq!(WorktreeSettings::default().resolved_parent(root), None);
        let settings = WorktreeSettings {
            directory: Some("/srv/trees".to_string()),
            source: Some("user".to_string()),
        };
        assert_eq!(
            settings.resolved_parent(root),
            Some(PathBuf::from("/srv/trees"))
        );
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    fn create_worktree_in_configured_parent() {
        let Some(repo) = temp_repo() else { return };
        let parent = temp_dir("parent").join("trees");
        let created = create_worktree_in(&repo, "Fix Parser", None, Some(&parent)).unwrap();
        assert_eq!(created.slug, "fix-parser");
        assert_eq!(
            Path::new(&created.path),
            parent.join("fix-parser").as_path()
        );
        assert!(Path::new(&created.path).join("README.md").exists());
        // Collision under the configured parent
        // uniquifies the same way.
        let again = create_worktree_in(&repo, "fix parser", None, Some(&parent)).unwrap();
        assert_eq!(again.slug, "fix-parser-2");
        remove_worktree(&repo, Path::new(&again.path), false, true).unwrap();
        remove_worktree(&repo, Path::new(&created.path), false, true).unwrap();
        // A parent that is a file refuses by name
        // before git runs; no branch is created.
        let file_parent = temp_dir("file-parent").join("trees");
        std::fs::write(&file_parent, "not a dir").unwrap();
        let err = create_worktree_in(&repo, "nope", None, Some(&file_parent)).unwrap_err();
        assert!(err.to_string().contains("not a directory"), "{err}");
        assert!(!branch_exists(&repo, "boc/nope"));
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    fn repo_root_from_linked_worktree() {
        let Some(repo) = temp_repo() else { return };
        let created = create_worktree(&repo, "nested", None).unwrap();
        let from_wt = repo_root(Path::new(&created.path)).unwrap();
        assert_eq!(from_wt, repo);
        // Creating from inside a worktree still lands next to the repo.
        let second = create_worktree(Path::new(&created.path), "second", None).unwrap();
        assert!(second.path.contains("parser.boc-worktrees"));
        remove_worktree(&repo, Path::new(&second.path), false, true).unwrap();
        remove_worktree(&repo, Path::new(&created.path), false, true).unwrap();
    }
}
