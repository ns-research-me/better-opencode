//! Where the sessions database lives — one file, shared by the
//! desktop shell and the CLI.
//!
//! The canonical location is `<config_dir>/sessions.db`, next to
//! `config.json`, `mcp.json` and `permissions.json` (the CLI and
//! `boc doctor` always used it). Before round 25 the desktop shell
//! opened `<data_dir>/sessions.db` instead. On Windows and macOS the
//! config and data dirs coincide, so nothing differed there; on
//! Linux they are different folders (`~/.config` vs
//! `~/.local/share`), so sessions created in the app were invisible
//! to the CLI and vice versa.
//!
//! [`resolve_sessions_db`] closes that split safely:
//!
//! - canonical file present → use it. A legacy file that also
//!   exists is **left untouched** and reported as a warning: the
//!   two may hold different sessions, and silently merging or
//!   deleting either would lose some. (Export from one, import
//!   into the other — see [`crate::export`].)
//! - only the legacy file present → move it (plus its SQLite
//!   `-wal`/`-shm` sidecars) to the canonical location, byte for
//!   byte. Sidecars move first and the database last, so a crash
//!   mid-move leaves a state the next launch can finish: canonical
//!   sidecars waiting beside a still-legacy database. A corrupt
//!   legacy database still migrates — the move does not open it —
//!   so recovery tools see it at the canonical path.
//! - neither present → the canonical path, and nothing is created
//!   here; [`crate::sessions::SessionStore::open`] creates it.
//! - the move fails (permissions, read-only folder, …) → fall back
//!   to the legacy path for this run with a warning, rather than
//!   starting over with an empty database while the real one sits
//!   in the old folder.
//!
//! Presence is tested with `symlink_metadata`, so a broken symlink
//! at the canonical path counts as present and is never clobbered.
//! Callers should resolve once at startup, before opening the
//! store, and ideally with no other copy of the app running: moving
//! a database another process holds open orphans that process's
//! writes (true of any file move; the migration is one-time).

use std::path::{Path, PathBuf};

/// Most ancestor directories above the project root
/// checked while looking for the `.git` boundary
/// (round 301; the same bound the instruction chain
/// uses, `crate::instructions::MAX_ANCESTORS`).
pub const MAX_PROJECT_ANCESTORS: usize = 16;

/// The project directory chain for ancestor
/// discovery (round 301): the root first, then each
/// ancestor up to and including the first directory
/// containing `.git` (a directory, or the file a
/// linked worktree/submodule carries) — nearest
/// first, so first-definition-wins loaders give the
/// closest directory precedence, as OpenCode's
/// upward search does. Without a `.git` boundary
/// within [`MAX_PROJECT_ANCESTORS`] ancestors only
/// the root is returned: definitions are never
/// inherited from arbitrary parent folders above a
/// checkout (OpenCode walks to the filesystem root;
/// stopping at the repo boundary is this app's
/// stated trust deviation — everything inherited
/// is still inside the same checkout and stays
/// project-layer, tighten-only). A relative root is
/// absolutized against the current directory, as
/// the instruction chain does.
pub fn project_chain_dirs(root: &Path) -> Vec<PathBuf> {
    let root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(root)
    };
    let mut chain: Vec<PathBuf> = vec![root.clone()];
    let mut dir = root.as_path();
    while !dir.join(".git").exists() && chain.len() <= MAX_PROJECT_ANCESTORS {
        match dir.parent() {
            Some(parent) if parent != dir => {
                chain.push(parent.to_path_buf());
                dir = parent;
            }
            _ => break,
        }
    }
    if chain.last().is_some_and(|top| top.join(".git").exists()) {
        chain
    } else {
        vec![root]
    }
}

/// Source label for one project config file in
/// the ancestor chain (round 302): depth 0 keeps
/// the long-standing root labels; an ancestor
/// names its distance with `../` segments (forward
/// slashes on every OS, no absolute path leaked),
/// so summaries and warnings say exactly which
/// file in the checkout contributed — or was
/// refused.
pub fn project_config_source(depth: usize, in_opencode_dir: bool) -> String {
    let file = if in_opencode_dir {
        ".opencode/opencode.json"
    } else {
        "opencode.json"
    };
    if depth == 0 {
        format!("project ({file})")
    } else {
        format!("ancestor project ({}{file})", "../".repeat(depth))
    }
}

/// True when `path` exists and its canonical form
/// stays inside the canonical `boundary` directory
/// (round 301): an ancestor source (`.opencode/…`,
/// a config file) reached through a symlink that
/// points outside the checkout is refused by the
/// loaders, while an in-repo symlink still loads.
/// A missing path is `false` — callers only ask
/// about paths that exist.
pub(crate) fn canonical_within(path: &Path, boundary: &Path) -> bool {
    match (path.canonicalize(), boundary.canonicalize()) {
        (Ok(path), Ok(boundary)) => path.starts_with(&boundary),
        _ => false,
    }
}

/// The one sessions database: `<config_dir>/sessions.db`.
pub fn canonical_sessions_db_path(config_dir: &Path) -> PathBuf {
    config_dir.join("sessions.db")
}

/// Where the desktop shell kept the database before round 25:
/// `<data_dir>/better-opencode/sessions.db`. Equals the canonical
/// path on Windows/macOS (config and data dirs coincide there);
/// differs on Linux.
pub fn legacy_sessions_db_path() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("better-opencode").join("sessions.db"))
}

/// Outcome of [`resolve_sessions_db`]: which file to open, and what
/// the user should be told about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionsDbResolution {
    /// The database file to open.
    pub path: PathBuf,
    /// Set when a legacy database was just moved to `path`.
    pub migrated_from: Option<PathBuf>,
    /// Set when something needs the user's attention (both files
    /// exist, or the move failed and the legacy file is in use).
    pub warning: Option<String>,
}

/// Resolve against the real OS locations: canonical under
/// `config_dir`, legacy under the data dir.
pub fn resolve_default_sessions_db(config_dir: &Path) -> SessionsDbResolution {
    resolve_sessions_db(
        &canonical_sessions_db_path(config_dir),
        legacy_sessions_db_path().as_deref(),
    )
}

/// Read-only view of the two locations, for `boc doctor` (which
/// must never move anything). Mirrors the cases
/// [`resolve_sessions_db`] acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionsDbState {
    /// No database anywhere yet.
    Neither,
    /// Only the canonical file exists (or legacy == canonical).
    CanonicalOnly,
    /// Only the pre-round-25 shell location exists; the next
    /// app/CLI launch migrates it.
    LegacyOnly,
    /// Both exist and differ: canonical wins, legacy is untouched
    /// and may hold sessions the canonical file does not.
    Both,
}

/// Classify without touching anything.
pub fn inspect_sessions_db(canonical: &Path, legacy: Option<&Path>) -> SessionsDbState {
    let canonical_present = present(canonical);
    let legacy_present = match legacy {
        Some(legacy) if legacy != canonical => present(legacy),
        _ => false,
    };
    match (canonical_present, legacy_present) {
        (true, true) => SessionsDbState::Both,
        (true, false) => SessionsDbState::CanonicalOnly,
        (false, true) => SessionsDbState::LegacyOnly,
        (false, false) => SessionsDbState::Neither,
    }
}

/// Round 366: `boc debug paths [name]` (OpenCode
/// `debug paths [name]`, parity row 44) — the global
/// locations this app actually uses, for scripts and
/// troubleshooting. Read-only: collecting them creates,
/// moves and opens nothing (in particular the sessions
/// database is never opened or migrated here, unlike
/// [`resolve_sessions_db`]).
///
/// OpenCode documents ten selectors (`db`, `home`,
/// `data`, `config`, `cache`, `state`, `tmp`, `bin`,
/// `log`, `repos`). Only the five that name a real
/// location here are supported; the other five are
/// refused by name by the CLI rather than answered
/// with an invented directory this app never writes.
pub const DEBUG_PATH_KEYS: &[&str] = &["home", "config", "data", "db", "tmp"];

/// Documented OpenCode selectors with no counterpart
/// directory here (no cache/state/bin/log/repos tree
/// is maintained), refused by name, never invented.
pub const DEBUG_PATH_UNSUPPORTED: &[&str] = &["cache", "state", "bin", "log", "repos"];

/// The supported global paths. `home`/`data` are
/// `None` when the OS reports no such directory —
/// named unavailable, never guessed. `config` is the
/// config directory the caller resolved (the CLI's
/// `.boc` fallback included, printed as-is), `db` is
/// where the sessions database is now (the legacy
/// file while it is the only one present, since that
/// is where the sessions are until the next launch
/// migrates it; the canonical path otherwise), and
/// `tmp` is the OS temporary directory itself (this
/// app keeps no named subdirectory there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugPaths {
    pub home: Option<PathBuf>,
    pub config: PathBuf,
    pub data: Option<PathBuf>,
    pub db: PathBuf,
    pub db_state: SessionsDbState,
    pub tmp: PathBuf,
}

impl DebugPaths {
    /// One supported selector's path: outer `None` =
    /// not a supported key, inner `None` = supported
    /// but unavailable on this system.
    pub fn get(&self, key: &str) -> Option<Option<&Path>> {
        match key {
            "home" => Some(self.home.as_deref()),
            "config" => Some(Some(&self.config)),
            "data" => Some(self.data.as_deref()),
            "db" => Some(Some(&self.db)),
            "tmp" => Some(Some(&self.tmp)),
            _ => None,
        }
    }
}

/// Pure assembly from resolved parts (tests inject
/// fixture locations; nothing is touched on disk
/// beyond the presence check [`inspect_sessions_db`]
/// already does).
pub fn debug_paths_from(
    home: Option<PathBuf>,
    config_dir: &Path,
    data_dir: Option<PathBuf>,
    legacy_db: Option<&Path>,
    tmp: PathBuf,
) -> DebugPaths {
    let canonical = canonical_sessions_db_path(config_dir);
    let db_state = inspect_sessions_db(&canonical, legacy_db);
    let db = match db_state {
        SessionsDbState::LegacyOnly => legacy_db
            .expect("LegacyOnly implies a legacy path")
            .to_path_buf(),
        _ => canonical,
    };
    DebugPaths {
        home,
        config: config_dir.to_path_buf(),
        data: data_dir,
        db,
        db_state,
        tmp,
    }
}

/// Collect against the real OS locations. The legacy
/// database is only claimed when `config_dir` is the
/// caller-resolved default config directory — the
/// caller passes `legacy_db: None` for a fallback
/// config dir, mirroring `open_session_store`.
pub fn debug_paths(config_dir: &Path, legacy_db: Option<&Path>) -> DebugPaths {
    debug_paths_from(
        dirs::home_dir(),
        config_dir,
        dirs::data_dir().map(|d| d.join("better-opencode")),
        legacy_db,
        std::env::temp_dir(),
    )
}

/// Pick the sessions database to open, migrating a legacy-only
/// database to the canonical location. See the module docs for
/// the exact rules. Never panics and never deletes a database:
/// on any migration failure the legacy file stays in use.
pub fn resolve_sessions_db(canonical: &Path, legacy: Option<&Path>) -> SessionsDbResolution {
    let legacy = legacy.filter(|legacy| *legacy != canonical);
    match inspect_sessions_db(canonical, legacy) {
        SessionsDbState::CanonicalOnly | SessionsDbState::Neither => SessionsDbResolution {
            path: canonical.to_path_buf(),
            migrated_from: None,
            warning: None,
        },
        SessionsDbState::Both => {
            let legacy = legacy.expect("Both implies a legacy path");
            SessionsDbResolution {
                path: canonical.to_path_buf(),
                migrated_from: None,
                warning: Some(format!(
                    "two sessions databases exist: using {} and leaving {} untouched — \
                     it may hold sessions this one does not (nothing was merged or deleted; \
                     export from one and import into the other to combine them)",
                    canonical.display(),
                    legacy.display()
                )),
            }
        }
        SessionsDbState::LegacyOnly => {
            let legacy = legacy.expect("LegacyOnly implies a legacy path");
            match migrate(legacy, canonical) {
                Ok(()) => SessionsDbResolution {
                    path: canonical.to_path_buf(),
                    migrated_from: Some(legacy.to_path_buf()),
                    warning: None,
                },
                Err(err) => {
                    // Another process may have finished the same
                    // migration while we tried; then canonical is
                    // simply there now.
                    if present(canonical) && !present(legacy) {
                        return SessionsDbResolution {
                            path: canonical.to_path_buf(),
                            migrated_from: None,
                            warning: None,
                        };
                    }
                    SessionsDbResolution {
                        path: legacy.to_path_buf(),
                        migrated_from: None,
                        warning: Some(format!(
                            "could not move the sessions database from {} to {} ({err}); \
                             using the old location for this run so no sessions are lost — \
                             fix the destination and restart to finish the move",
                            legacy.display(),
                            canonical.display()
                        )),
                    }
                }
            }
        }
    }
}

/// True if anything (file, directory, working or broken symlink)
/// sits at `path`.
fn present(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// SQLite sidecar path: `sessions.db` → `sessions.db-wal` etc.
fn sidecar(db: &Path, suffix: &str) -> PathBuf {
    let mut os = db.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

/// Move `legacy` (and sidecars) to `canonical`. Sidecars first,
/// database last (the commit point): a crash between moves leaves
/// canonical sidecars beside a legacy database, which the next
/// call recognises and finishes. On error, sidecars already moved
/// are moved back best-effort so the legacy database keeps its
/// write-ahead log.
fn migrate(legacy: &Path, canonical: &Path) -> std::io::Result<()> {
    if let Some(parent) = canonical.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let mut moved_sidecars: Vec<(PathBuf, PathBuf)> = Vec::new(); // (canonical, legacy)
    let attempt = (|| {
        for suffix in ["-wal", "-shm"] {
            let from = sidecar(legacy, suffix);
            let to = sidecar(canonical, suffix);
            match (present(&from), present(&to)) {
                (true, false) => {
                    move_file(&from, &to)?;
                    moved_sidecars.push((to, from));
                }
                // (false, true): an earlier interrupted migration
                // already brought this sidecar over — it belongs
                // to the legacy database; leave it waiting.
                // (true, true): both sides have one; moving would
                // clobber. Refuse and let the caller fall back to
                // the legacy file with its log intact.
                (true, true) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::AlreadyExists,
                        format!("both {} and {} exist", from.display(), to.display()),
                    ));
                }
                (false, false) | (false, true) => {}
            }
        }
        move_file(legacy, canonical)
    })();
    if let Err(err) = attempt {
        for (to, from) in moved_sidecars.iter().rev() {
            // Best effort: if a sidecar cannot go back, it stays
            // beside the canonical path and the next launch's
            // migration picks it up (see above).
            let _ = move_file(to, from);
        }
        return Err(err);
    }
    Ok(())
}

/// Move one file, preserving its bytes exactly. `rename` when
/// possible; across filesystems, copy to a temporary sibling of
/// the destination, flush, then rename into place and remove the
/// source — so the destination never appears half-written and a
/// crash leaves only an obvious `.migrating-<pid>` temp behind.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => copy_move(from, to),
    }
}

fn copy_move(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut temp_os = to.as_os_str().to_os_string();
    temp_os.push(format!(".migrating-{}", std::process::id()));
    let temp = PathBuf::from(temp_os);
    let result = (|| {
        {
            let mut source = std::fs::File::open(from)?;
            let mut dest = std::fs::File::create(&temp)?;
            std::io::copy(&mut source, &mut dest)?;
            dest.sync_all()?;
        }
        if let Ok(metadata) = std::fs::metadata(from) {
            let _ = std::fs::set_permissions(&temp, metadata.permissions());
        }
        std::fs::rename(&temp, to)?;
        std::fs::remove_file(from)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-paths-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// (canonical, legacy) in separate folders, like Linux
    /// `~/.config/better-opencode` vs `~/.local/share/better-opencode`.
    fn locations(base: &Path) -> (PathBuf, PathBuf) {
        (
            base.join("config").join("sessions.db"),
            base.join("data").join("sessions.db"),
        )
    }

    #[test]
    fn neither_creates_nothing_and_picks_canonical() {
        let base = temp_dir("neither");
        let (canonical, legacy) = locations(&base);
        assert_eq!(
            inspect_sessions_db(&canonical, Some(&legacy)),
            SessionsDbState::Neither
        );
        let resolved = resolve_sessions_db(&canonical, Some(&legacy));
        assert_eq!(resolved.path, canonical);
        assert_eq!(resolved.migrated_from, None);
        assert_eq!(resolved.warning, None);
        // Resolving alone must not create folders or files.
        assert!(!base.join("config").exists());
        assert!(!base.join("data").exists());
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn legacy_only_migrates_database_and_sidecars_byte_for_byte() {
        let base = temp_dir("legacy");
        let (canonical, legacy) = locations(&base);
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, b"database bytes").unwrap();
        std::fs::write(sidecar(&legacy, "-wal"), b"wal bytes").unwrap();
        std::fs::write(sidecar(&legacy, "-shm"), b"shm bytes").unwrap();

        let resolved = resolve_sessions_db(&canonical, Some(&legacy));
        assert_eq!(resolved.path, canonical);
        assert_eq!(resolved.migrated_from, Some(legacy.clone()));
        assert_eq!(resolved.warning, None);
        assert_eq!(std::fs::read(&canonical).unwrap(), b"database bytes");
        assert_eq!(
            std::fs::read(sidecar(&canonical, "-wal")).unwrap(),
            b"wal bytes"
        );
        assert_eq!(
            std::fs::read(sidecar(&canonical, "-shm")).unwrap(),
            b"shm bytes"
        );
        assert!(!present(&legacy));
        assert!(!present(&sidecar(&legacy, "-wal")));
        // Idempotent: resolving again is a plain canonical hit.
        let again = resolve_sessions_db(&canonical, Some(&legacy));
        assert_eq!(again.path, canonical);
        assert_eq!(again.migrated_from, None);
        assert_eq!(again.warning, None);
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn both_exist_canonical_wins_and_legacy_is_untouched() {
        let base = temp_dir("both");
        let (canonical, legacy) = locations(&base);
        std::fs::create_dir_all(canonical.parent().unwrap()).unwrap();
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&canonical, b"canonical sessions").unwrap();
        std::fs::write(&legacy, b"legacy sessions").unwrap();

        assert_eq!(
            inspect_sessions_db(&canonical, Some(&legacy)),
            SessionsDbState::Both
        );
        let resolved = resolve_sessions_db(&canonical, Some(&legacy));
        assert_eq!(resolved.path, canonical);
        assert_eq!(resolved.migrated_from, None);
        let warning = resolved.warning.expect("both-exist must warn");
        assert!(warning.contains("two sessions databases"), "{warning}");
        // Nothing merged, nothing deleted, bytes unchanged.
        assert_eq!(std::fs::read(&canonical).unwrap(), b"canonical sessions");
        assert_eq!(std::fs::read(&legacy).unwrap(), b"legacy sessions");
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn same_path_is_a_no_op() {
        // Windows/macOS: config and data dirs coincide.
        let base = temp_dir("same");
        let db = base.join("sessions.db");
        std::fs::write(&db, b"one file").unwrap();
        assert_eq!(
            inspect_sessions_db(&db, Some(&db)),
            SessionsDbState::CanonicalOnly
        );
        let resolved = resolve_sessions_db(&db, Some(&db));
        assert_eq!(resolved.path, db);
        assert_eq!(resolved.migrated_from, None);
        assert_eq!(resolved.warning, None);
        assert_eq!(std::fs::read(&db).unwrap(), b"one file");
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn interrupted_migration_is_finished_next_launch() {
        // Crash after the sidecars moved but before the database:
        // canonical sidecars waiting, database still legacy.
        let base = temp_dir("interrupted");
        let (canonical, legacy) = locations(&base);
        std::fs::create_dir_all(canonical.parent().unwrap()).unwrap();
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, b"database bytes").unwrap();
        std::fs::write(sidecar(&canonical, "-wal"), b"wal bytes").unwrap();

        let resolved = resolve_sessions_db(&canonical, Some(&legacy));
        assert_eq!(resolved.path, canonical);
        assert_eq!(resolved.migrated_from, Some(legacy.clone()));
        assert_eq!(std::fs::read(&canonical).unwrap(), b"database bytes");
        assert_eq!(
            std::fs::read(sidecar(&canonical, "-wal")).unwrap(),
            b"wal bytes"
        );
        assert!(!present(&legacy));
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn failed_move_falls_back_to_legacy_instead_of_starting_empty() {
        let base = temp_dir("blocked");
        let (canonical, legacy) = locations(&base);
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, b"database bytes").unwrap();
        std::fs::write(sidecar(&legacy, "-wal"), b"wal bytes").unwrap();
        // A regular file where the canonical folder must be:
        // create_dir_all fails, so the move cannot even start.
        std::fs::write(base.join("config"), b"not a folder").unwrap();

        let resolved = resolve_sessions_db(&canonical, Some(&legacy));
        assert_eq!(resolved.path, legacy);
        assert_eq!(resolved.migrated_from, None);
        let warning = resolved.warning.expect("failed move must warn");
        assert!(warning.contains("could not move"), "{warning}");
        // Legacy database and its log are exactly where they were.
        assert_eq!(std::fs::read(&legacy).unwrap(), b"database bytes");
        assert_eq!(
            std::fs::read(sidecar(&legacy, "-wal")).unwrap(),
            b"wal bytes"
        );
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn copy_move_preserves_bytes_and_removes_source() {
        // The cross-filesystem path, exercised directly.
        let base = temp_dir("copy");
        let from = base.join("from.db");
        let to = base.join("to.db");
        std::fs::write(&from, b"copy me exactly").unwrap();
        copy_move(&from, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"copy me exactly");
        assert!(!present(&from));
        // No temp file left behind.
        let leftovers: Vec<_> = std::fs::read_dir(&base)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("migrating"))
            .collect();
        assert!(leftovers.is_empty());
        std::fs::remove_dir_all(base).ok();
    }

    #[cfg(unix)]
    #[test]
    fn broken_symlink_at_canonical_is_never_clobbered() {
        let base = temp_dir("symlink");
        let (canonical, legacy) = locations(&base);
        std::fs::create_dir_all(canonical.parent().unwrap()).unwrap();
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(base.join("nowhere.db"), &canonical).unwrap();
        std::fs::write(&legacy, b"legacy sessions").unwrap();

        // The symlink counts as present: canonical "wins", the
        // legacy file is left alone, and the warning says so.
        let resolved = resolve_sessions_db(&canonical, Some(&legacy));
        assert_eq!(resolved.path, canonical);
        assert!(resolved.warning.is_some());
        assert!(std::fs::symlink_metadata(&canonical)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read(&legacy).unwrap(), b"legacy sessions");
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn project_chain_walks_to_git_boundary_nearest_first() {
        // Round 301: root, then ancestors up to and
        // including the `.git` directory; nothing
        // above it is inherited.
        let base = temp_dir("chain");
        let repo = base.join("repo");
        let deep = repo.join("packages").join("web");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(
            project_chain_dirs(&deep),
            vec![deep.clone(), repo.join("packages"), repo.clone()]
        );
        // The repo root itself has no ancestors.
        assert_eq!(project_chain_dirs(&repo), vec![repo.clone()]);
        // A `.git` file (linked worktree) bounds too.
        let wt = base.join("wt");
        let sub = wt.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(wt.join(".git"), b"gitdir: elsewhere").unwrap();
        assert_eq!(project_chain_dirs(&sub), vec![sub, wt]);
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn project_chain_without_git_boundary_is_root_only() {
        // No repo above: never inherit from arbitrary
        // parent folders, however close.
        let base = temp_dir("chain-nogit");
        let deep = base.join("a").join("b");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(project_chain_dirs(&deep), vec![deep]);
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn debug_paths_report_real_locations_and_legacy_db() {
        // Round 366: supported keys resolve, documented
        // but absent trees are listed unsupported, and
        // a legacy-only database is reported where it
        // actually is (nothing moved or created).
        let base = temp_dir("debug-paths");
        let config = base.join("config");
        let data = base.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let legacy = data.join("sessions.db");
        std::fs::write(&legacy, b"legacy sessions").unwrap();
        let paths = debug_paths_from(
            Some(base.clone()),
            &config,
            Some(data.clone()),
            Some(&legacy),
            base.join("tmp"),
        );
        assert_eq!(paths.db_state, SessionsDbState::LegacyOnly);
        assert_eq!(paths.get("db"), Some(Some(legacy.as_path())));
        assert_eq!(paths.get("config"), Some(Some(config.as_path())));
        assert_eq!(paths.get("data"), Some(Some(data.as_path())));
        assert_eq!(paths.get("home"), Some(Some(base.as_path())));
        for key in DEBUG_PATH_UNSUPPORTED {
            assert_eq!(paths.get(key), None, "{key}");
        }
        assert_eq!(paths.get("bogus"), None);
        // Unavailable home/data stay unavailable.
        let bare = debug_paths_from(None, &config, None, None, base.join("tmp"));
        assert_eq!(bare.get("home"), Some(None));
        assert_eq!(bare.get("data"), Some(None));
        assert_eq!(bare.db_state, SessionsDbState::Neither);
        assert_eq!(bare.db, config.join("sessions.db"));
        assert!(!config.exists(), "collecting paths creates nothing");
        std::fs::remove_dir_all(base).ok();
    }

    #[cfg(unix)]
    #[test]
    fn canonical_within_refuses_symlink_escape() {
        let base = temp_dir("within");
        let repo = base.join("repo");
        let outside = base.join("outside");
        std::fs::create_dir_all(repo.join(".opencode")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        assert!(canonical_within(&repo.join(".opencode"), &repo));
        std::os::unix::fs::symlink(&outside, repo.join("escape")).unwrap();
        assert!(!canonical_within(&repo.join("escape"), &repo));
        assert!(!canonical_within(&repo.join("missing"), &repo));
        std::fs::remove_dir_all(base).ok();
    }
}
