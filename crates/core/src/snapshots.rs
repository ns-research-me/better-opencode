//! File snapshots for "undo last edit".
//!
//! Before `write_file` / `edit_file` mutate a file, the tool captures
//! the file's previous contents into a shared [`SnapshotStore`]
//! (two-phase: [`SnapshotStore::begin`] reads the "before" state, the
//! tool writes, then [`PendingSnapshot::commit`] records the "after"
//! state — a failed write records nothing, and a no-op write records
//! nothing either). Undo restores the most recent snapshot; redo
//! re-applies it. A new edit clears the redo stack, as usual.
//!
//! Safety rules, because undo writes files too:
//!
//! * Undo/redo refuse when the file's current contents no longer match
//!   the snapshot's expected state (someone — the user, another tool,
//!   `bash` — changed it since). The snapshot stays on the stack and
//!   the caller may retry with `force` after telling the user. Nothing
//!   is ever silently clobbered.
//! * Snapshots only ever come from the sandboxed file tools, and
//!   undo/redo additionally refuse a snapshot whose path is outside
//!   the project root the caller passes (a session retargeted at a
//!   different folder must not restore files in the old one).
//! * `bash` mutations are NOT captured — there is no reliable way to
//!   know what a shell command touched. The UI/docs say so.
//! * Caps: at most [`MAX_SNAPSHOTS`] entries and
//!   [`MAX_SNAPSHOT_BYTES`] total; a file larger than
//!   [`MAX_SNAPSHOT_FILE_BYTES`] (or non-UTF-8) is not snapshotted and
//!   the tool output says undo is unavailable for that edit.
//!
//! The store is in-memory, per session, for the life of the app run:
//! undo does not survive a restart. That is stated in the UI/docs
//! rather than pretending otherwise.
//!
//! Per-hunk review builds on the same snapshots: the most recent
//! captured edit can be reviewed hunk by hunk
//! ([`SnapshotStore::latest_review`]) and partially rejected
//! ([`SnapshotStore::apply_hunk_review`]) — rejected hunks revert to
//! the before-text, accepted hunks stay. The snapshot is updated to
//! the partially-accepted result, so undo still restores the original
//! before-text and redo re-applies exactly what was kept. Rejecting
//! every hunk is exactly an undo (the snapshot moves to the redo
//! stack untouched). Same divergence/root rules as undo.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{anyhow, Context};

use crate::diff::{apply_hunk_decisions, diff_hunks, DiffHunk, HUNK_CONTEXT};
use serde::{Deserialize, Serialize};

/// Effective `snapshots`/`snapshot` setting
/// (round 234): optional, with the layer that
/// set it, merged across trusted config layers
/// by `crate::merged_config`. Absent keeps the
/// built-in behaviour (capture on). `false`
/// stops *new* capture only — snapshots already
/// on a session's stack stay undoable, because
/// discarding them would remove a safety net
/// the user may still need mid-session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SnapshotSettings {
    pub enabled: Option<bool>,
    pub source: Option<String>,
}

impl SnapshotSettings {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none()
    }
    /// Capture new undo snapshots this turn?
    pub fn capture(&self) -> bool {
        self.enabled != Some(false)
    }
}

/// Undo/redo stack depth cap (oldest entries evicted first).
pub const MAX_SNAPSHOTS: usize = 50;
/// A single file larger than this is not snapshotted.
pub const MAX_SNAPSHOT_FILE_BYTES: usize = 1024 * 1024;
/// Total before+after bytes kept across the undo stack.
pub const MAX_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;

/// One captured edit. `before: None` = the file did not exist;
/// `after: None` only occurs for a redo entry created by undoing a
/// file creation (undoing deletes the file, redo recreates it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSnapshot {
    pub id: String,
    /// Project-relative display path (`/`-separated).
    pub path: String,
    /// Absolute path the edit touched (validated against the root on
    /// undo/redo; never shown to the model).
    pub abs_path: PathBuf,
    pub before: Option<String>,
    pub after: Option<String>,
    /// Tool that made the edit (`write_file` / `edit_file`).
    pub tool: String,
    /// Unix epoch milliseconds.
    pub created_at: i64,
}

impl FileSnapshot {
    fn bytes(&self) -> usize {
        self.before.as_ref().map_or(0, |s| s.len()) + self.after.as_ref().map_or(0, |s| s.len())
    }
}

/// What an undo/redo did, for the UI toast and the diff pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoOutcome {
    /// Project-relative path restored.
    pub path: String,
    /// Tool that made the original edit.
    pub tool: String,
    /// `restored` (contents put back), `removed_created_file` (undo of
    /// a creation), `recreated_file` (redo of a creation), or
    /// `reapplied` (redo of an edit).
    pub action: String,
    /// Human-readable one-liner.
    pub message: String,
}

/// Stack summary for the UI (button enabled state + tooltips).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_depth: usize,
    pub redo_depth: usize,
    /// Path the next undo would restore, if any.
    pub last_path: Option<String>,
    /// Tool that made that edit, if any.
    pub last_tool: Option<String>,
    /// Path the next redo would re-apply, if any.
    pub next_redo_path: Option<String>,
    /// Id of the most recent snapshot (the hunk-review target).
    #[serde(default)]
    pub last_snapshot_id: Option<String>,
}

/// The most recent captured edit, split into hunks for per-hunk
/// accept/reject. `before`/`after` themselves are not exposed — the
/// hunks carry the display lines, and applying decisions re-derives
/// the result from the stored snapshot, so a client cannot smuggle
/// in different file contents through the review API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffReview {
    pub snapshot_id: String,
    pub path: String,
    pub tool: String,
    /// True when the edit created the file (reject-all removes it).
    pub created_file: bool,
    pub hunks: Vec<DiffHunk>,
}

/// What applying hunk decisions did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HunkReviewOutcome {
    pub path: String,
    pub tool: String,
    pub accepted: usize,
    pub rejected: usize,
    /// `kept_all` (nothing written), `partially_rejected` (file
    /// rewritten, snapshot updated), or `rejected_all` (equivalent
    /// to undo; snapshot moved to the redo stack).
    pub action: String,
    pub message: String,
}

/// Why a snapshot was not recorded. Surfaced in the tool output so
/// neither the model nor the user assumes undo covers that edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotSkip {
    /// File (before or after) exceeds the per-file cap.
    TooLarge { bytes: usize },
    /// Existing file is not valid UTF-8 text.
    NotText,
    /// Before == after; nothing to undo.
    Unchanged,
}

impl SnapshotSkip {
    pub fn describe(&self) -> String {
        match self {
            SnapshotSkip::TooLarge { bytes } => format!(
                "undo snapshot skipped: file is {bytes} bytes (cap {MAX_SNAPSHOT_FILE_BYTES}), so this edit cannot be undone"
            ),
            SnapshotSkip::NotText => {
                "undo snapshot skipped: existing file is not UTF-8 text, so this edit cannot be undone"
                    .to_string()
            }
            SnapshotSkip::Unchanged => "file unchanged; no undo snapshot needed".to_string(),
        }
    }
}

/// Two-phase capture: created by [`SnapshotStore::begin`] before the
/// mutation, resolved by [`PendingSnapshot::commit`] after it. Dropping
/// it (the write failed) records nothing.
pub struct PendingSnapshot {
    rel_path: String,
    abs_path: PathBuf,
    before: Option<String>,
    tool: String,
    skip: Option<SnapshotSkip>,
}

impl PendingSnapshot {
    /// Record the edit with its resulting contents (`None` = the file
    /// was deleted, which no current tool does). Returns `Some(skip)`
    /// when nothing was recorded and the caller should say so.
    pub fn commit(self, store: &SnapshotStore, after: Option<String>) -> Option<SnapshotSkip> {
        if let Some(skip) = self.skip {
            return Some(skip);
        }
        if let Some(after_text) = &after {
            if after_text.len() > MAX_SNAPSHOT_FILE_BYTES {
                return Some(SnapshotSkip::TooLarge {
                    bytes: after_text.len(),
                });
            }
        }
        if self.before == after {
            return Some(SnapshotSkip::Unchanged);
        }
        store.push(FileSnapshot {
            id: uuid::Uuid::new_v4().to_string(),
            path: self.rel_path,
            abs_path: self.abs_path,
            before: self.before,
            after,
            tool: self.tool,
            created_at: crate::time::now_ms(),
        });
        None
    }
}

#[derive(Default)]
struct Inner {
    undo: Vec<FileSnapshot>,
    redo: Vec<FileSnapshot>,
}

/// Shared undo/redo stacks for one session.
pub struct SnapshotStore {
    inner: Mutex<Inner>,
}

impl std::fmt::Debug for SnapshotStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SnapshotStore")
            .field("state", &self.state())
            .finish()
    }
}

impl Default for SnapshotStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SnapshotStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Capture the "before" state of `abs_path` (displayed as
    /// `rel_path`) ahead of a `tool` mutation. A missing file is
    /// `before: None` (undo will remove the created file); an
    /// oversized/non-UTF-8 file yields a pending snapshot that
    /// reports the skip on commit and records nothing.
    pub fn begin(&self, rel_path: &str, abs_path: &Path, tool: &str) -> PendingSnapshot {
        let (before, skip) = match std::fs::read(abs_path) {
            Ok(bytes) => {
                if bytes.len() > MAX_SNAPSHOT_FILE_BYTES {
                    (None, Some(SnapshotSkip::TooLarge { bytes: bytes.len() }))
                } else {
                    match String::from_utf8(bytes) {
                        Ok(text) => (Some(text), None),
                        Err(_) => (None, Some(SnapshotSkip::NotText)),
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (None, None),
            // Unreadable for another reason: the write itself will
            // surface the real error; do not snapshot a guess.
            Err(_) => (None, Some(SnapshotSkip::NotText)),
        };
        PendingSnapshot {
            rel_path: rel_path.to_string(),
            abs_path: abs_path.to_path_buf(),
            before,
            tool: tool.to_string(),
            skip,
        }
    }

    /// Like [`Self::begin`] when the caller already holds the exact
    /// "before" contents (`edit_file` just read them).
    pub fn begin_with_before(
        &self,
        rel_path: &str,
        abs_path: &Path,
        tool: &str,
        before: Option<String>,
    ) -> PendingSnapshot {
        let skip = match &before {
            Some(text) if text.len() > MAX_SNAPSHOT_FILE_BYTES => {
                Some(SnapshotSkip::TooLarge { bytes: text.len() })
            }
            _ => None,
        };
        PendingSnapshot {
            rel_path: rel_path.to_string(),
            abs_path: abs_path.to_path_buf(),
            before,
            tool: tool.to_string(),
            skip,
        }
    }

    fn push(&self, snapshot: FileSnapshot) {
        let mut inner = self.lock();
        inner.redo.clear(); // a new edit invalidates redo history
        inner.undo.push(snapshot);
        // Evict oldest until both caps hold.
        while inner.undo.len() > MAX_SNAPSHOTS
            || inner.undo.iter().map(FileSnapshot::bytes).sum::<usize>() > MAX_SNAPSHOT_BYTES
        {
            if inner.undo.len() <= 1 {
                break;
            }
            inner.undo.remove(0);
        }
    }

    pub fn state(&self) -> SnapshotState {
        let inner = self.lock();
        SnapshotState {
            can_undo: !inner.undo.is_empty(),
            can_redo: !inner.redo.is_empty(),
            undo_depth: inner.undo.len(),
            redo_depth: inner.redo.len(),
            last_path: inner.undo.last().map(|s| s.path.clone()),
            last_tool: inner.undo.last().map(|s| s.tool.clone()),
            next_redo_path: inner.redo.last().map(|s| s.path.clone()),
            last_snapshot_id: inner.undo.last().map(|s| s.id.clone()),
        }
    }

    /// Undo the most recent captured edit under `project_root`.
    /// Refuses (keeping the snapshot) when the file changed since the
    /// edit, unless `force`. See module docs.
    pub fn undo(&self, project_root: &Path, force: bool) -> anyhow::Result<UndoOutcome> {
        let snapshot = {
            let inner = self.lock();
            inner
                .undo
                .last()
                .cloned()
                .ok_or_else(|| anyhow!("nothing to undo: no captured edits in this session"))?
        };
        check_inside_root(&snapshot, project_root)?;
        check_current(&snapshot, &snapshot.after, force, "undo")?;
        apply_state(&snapshot.abs_path, &snapshot.before)
            .with_context(|| format!("undoing edit to {}", snapshot.path))?;
        // Only pop once the restore actually succeeded.
        let mut inner = self.lock();
        if inner.undo.last().map(|s| &s.id) == Some(&snapshot.id) {
            inner.undo.pop();
        }
        inner.redo.push(snapshot.clone());
        let (action, message) = if snapshot.before.is_none() {
            (
                "removed_created_file",
                format!(
                    "Undid {}: removed created file {}",
                    snapshot.tool, snapshot.path
                ),
            )
        } else {
            (
                "restored",
                format!("Undid {}: restored {}", snapshot.tool, snapshot.path),
            )
        };
        Ok(UndoOutcome {
            path: snapshot.path,
            tool: snapshot.tool,
            action: action.to_string(),
            message,
        })
    }

    /// Re-apply the most recently undone edit. Same divergence and
    /// root checks as [`Self::undo`].
    pub fn redo(&self, project_root: &Path, force: bool) -> anyhow::Result<UndoOutcome> {
        let snapshot = {
            let inner = self.lock();
            inner
                .redo
                .last()
                .cloned()
                .ok_or_else(|| anyhow!("nothing to redo"))?
        };
        check_inside_root(&snapshot, project_root)?;
        check_current(&snapshot, &snapshot.before, force, "redo")?;
        apply_state(&snapshot.abs_path, &snapshot.after)
            .with_context(|| format!("redoing edit to {}", snapshot.path))?;
        let mut inner = self.lock();
        if inner.redo.last().map(|s| &s.id) == Some(&snapshot.id) {
            inner.redo.pop();
        }
        inner.undo.push(snapshot.clone());
        let (action, message) = if snapshot.before.is_none() {
            (
                "recreated_file",
                format!("Redid {}: recreated {}", snapshot.tool, snapshot.path),
            )
        } else {
            (
                "reapplied",
                format!(
                    "Redid {}: re-applied edit to {}",
                    snapshot.tool, snapshot.path
                ),
            )
        };
        Ok(UndoOutcome {
            path: snapshot.path,
            tool: snapshot.tool,
            action: action.to_string(),
            message,
        })
    }

    /// Hunk review of the most recent captured edit, if any. Only
    /// the latest snapshot is reviewable: applying decisions to an
    /// older edit while newer ones sit on top could not keep the
    /// undo stack coherent, so the UI labels it "latest edit".
    pub fn latest_review(&self) -> Option<DiffReview> {
        let inner = self.lock();
        let snapshot = inner.undo.last()?;
        let before = snapshot.before.as_deref().unwrap_or("");
        let after = snapshot.after.as_deref().unwrap_or("");
        Some(DiffReview {
            snapshot_id: snapshot.id.clone(),
            path: snapshot.path.clone(),
            tool: snapshot.tool.clone(),
            created_file: snapshot.before.is_none(),
            hunks: diff_hunks(before, after, HUNK_CONTEXT),
        })
    }

    /// Apply per-hunk decisions to the latest captured edit.
    ///
    /// The file must still match the snapshot's after-text (same
    /// divergence rule as undo; `force` overrides divergence, never
    /// the project-root scope). `snapshot_id` must name the current
    /// top snapshot — a stale review (a newer edit landed since the
    /// pane rendered) is refused rather than applied to the wrong
    /// edit. See the module docs for the stack bookkeeping.
    pub fn apply_hunk_review(
        &self,
        project_root: &Path,
        snapshot_id: &str,
        accepted: &[bool],
        force: bool,
    ) -> anyhow::Result<HunkReviewOutcome> {
        let snapshot =
            {
                let inner = self.lock();
                inner.undo.last().cloned().ok_or_else(|| {
                    anyhow!("nothing to review: no captured edits in this session")
                })?
            };
        if snapshot.id != snapshot_id {
            return Err(anyhow!(
                "this diff review is stale: a newer edit to {} is now the latest —                  reload the review before applying decisions",
                snapshot.path
            ));
        }
        check_inside_root(&snapshot, project_root)?;
        let before = snapshot.before.as_deref().unwrap_or("");
        let after = snapshot.after.as_deref().unwrap_or("");
        let result = apply_hunk_decisions(before, after, HUNK_CONTEXT, accepted)?;
        let accepted_count = accepted.iter().filter(|a| **a).count();
        let rejected_count = accepted.len() - accepted_count;
        if rejected_count == 0 {
            return Ok(HunkReviewOutcome {
                path: snapshot.path.clone(),
                tool: snapshot.tool.clone(),
                accepted: accepted_count,
                rejected: 0,
                action: "kept_all".to_string(),
                message: format!(
                    "Kept all {} hunk(s) of {} — nothing changed",
                    accepted_count, snapshot.path
                ),
            });
        }
        check_current(&snapshot, &snapshot.after, force, "apply hunk decisions to")?;
        // Rejecting every hunk of a creation removes the file;
        // otherwise the result is written (possibly empty text).
        let new_state = if snapshot.before.is_none() && result.is_empty() {
            None
        } else {
            Some(result)
        };
        apply_state(&snapshot.abs_path, &new_state)
            .with_context(|| format!("applying hunk decisions to {}", snapshot.path))?;
        let mut inner = self.lock();
        // The stack may have moved while we wrote (another thread);
        // only bookkeep when the top is still our snapshot.
        if inner.undo.last().map(|s| &s.id) == Some(&snapshot.id) {
            if accepted_count == 0 {
                // Reject-all == undo: original snapshot to redo.
                let snap = inner.undo.pop().expect("top checked");
                inner.redo.push(snap);
            } else if let Some(top) = inner.undo.last_mut() {
                // Partial: undo -> original before, redo -> kept text.
                top.after = new_state;
            }
        }
        let (action, message) = if accepted_count == 0 {
            (
                "rejected_all",
                format!(
                    "Rejected all {} hunk(s) — {} reverted (Redo re-applies it)",
                    rejected_count, snapshot.path
                ),
            )
        } else {
            (
                "partially_rejected",
                format!(
                    "Kept {accepted_count} hunk(s), rejected {rejected_count} in {}",
                    snapshot.path
                ),
            )
        };
        Ok(HunkReviewOutcome {
            path: snapshot.path,
            tool: snapshot.tool,
            accepted: accepted_count,
            rejected: rejected_count,
            action: action.to_string(),
            message,
        })
    }

    /// Drop all snapshots (session deleted / project retargeted).
    pub fn clear(&self) {
        let mut inner = self.lock();
        inner.undo.clear();
        inner.redo.clear();
    }
}

/// The snapshot must belong to the project the caller is acting on.
/// Canonicalizes what exists; falls back to a lexical prefix check
/// when the root or file is gone (the current-state check then
/// decides). A snapshot outside the root is always refused — even
/// with `force`, which only overrides divergence, not scope.
fn check_inside_root(snapshot: &FileSnapshot, project_root: &Path) -> anyhow::Result<()> {
    let root_abs = if project_root.is_absolute() {
        project_root.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(project_root)
    };
    let inside = match (root_abs.canonicalize(), snapshot.abs_path.canonicalize()) {
        (Ok(root), Ok(file)) => file == root || file.starts_with(&root),
        (Ok(root), Err(_)) => {
            // File currently missing (undo of a creation after the
            // file was deleted, redo of a creation): check the parent.
            match snapshot
                .abs_path
                .parent()
                .and_then(|p| p.canonicalize().ok())
            {
                Some(parent) => parent == root || parent.starts_with(&root),
                None => snapshot.abs_path.starts_with(&root_abs),
            }
        }
        _ => snapshot.abs_path.starts_with(&root_abs),
    };
    if !inside {
        return Err(anyhow!(
            "refusing to touch {}: that edit was made in a different project folder ({})",
            snapshot.path,
            snapshot.abs_path.display()
        ));
    }
    Ok(())
}

/// Current on-disk state must equal `expected` (the snapshot side we
/// are moving away from), unless forced.
fn check_current(
    snapshot: &FileSnapshot,
    expected: &Option<String>,
    force: bool,
    verb: &str,
) -> anyhow::Result<()> {
    if force {
        return Ok(());
    }
    let current: Option<String> = match std::fs::read(&snapshot.abs_path) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => Some(text),
            Err(_) => {
                return Err(anyhow!(
                "cannot {verb} {}: the file changed since the edit (it is no longer UTF-8 text). \
                     Nothing was changed; force the {verb} to overwrite it anyway.",
                snapshot.path
            ))
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            return Err(anyhow!(
                "cannot {verb} {}: could not read the current file ({err})",
                snapshot.path
            ))
        }
    };
    if current != *expected {
        return Err(anyhow!(
            "cannot {verb} {}: the file changed since the edit, so restoring the snapshot would \
             overwrite newer changes. Nothing was changed; force the {verb} to overwrite anyway.",
            snapshot.path
        ));
    }
    Ok(())
}

/// Put `state` on disk: `Some(text)` writes (creating parents),
/// `None` removes the file (already-missing is fine).
fn apply_state(abs_path: &Path, state: &Option<String>) -> anyhow::Result<()> {
    match state {
        Some(text) => {
            if let Some(parent) = abs_path.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            std::fs::write(abs_path, text)
                .with_context(|| format!("writing {}", abs_path.display()))
        }
        None => match std::fs::remove_file(abs_path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err).with_context(|| format!("removing {}", abs_path.display())),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn temp_project() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-snap-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    /// Simulate a tool edit: begin -> write -> commit.
    fn edit(store: &SnapshotStore, root: &Path, rel: &str, new: &str) -> Option<SnapshotSkip> {
        let abs = root.join(rel);
        let pending = store.begin(rel, &abs, "write_file");
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&abs, new).unwrap();
        pending.commit(store, Some(new.to_string()))
    }

    #[test]
    fn undo_restores_and_redo_reapplies() {
        let root = temp_project();
        let store = SnapshotStore::new();
        std::fs::write(root.join("a.txt"), "one").unwrap();
        assert!(edit(&store, &root, "a.txt", "two").is_none());
        let state = store.state();
        assert!(state.can_undo && !state.can_redo);
        assert_eq!(state.last_path.as_deref(), Some("a.txt"));

        let outcome = store.undo(&root, false).unwrap();
        assert_eq!(outcome.action, "restored");
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "one");
        assert!(store.state().can_redo);

        let outcome = store.redo(&root, false).unwrap();
        assert_eq!(outcome.action, "reapplied");
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "two");
        assert!(store.state().can_undo && !store.state().can_redo);
    }

    #[test]
    fn undo_of_creation_removes_file_and_redo_recreates() {
        let root = temp_project();
        let store = SnapshotStore::new();
        assert!(edit(&store, &root, "sub/new.txt", "hello").is_none());
        let outcome = store.undo(&root, false).unwrap();
        assert_eq!(outcome.action, "removed_created_file");
        assert!(!root.join("sub/new.txt").exists());
        let outcome = store.redo(&root, false).unwrap();
        assert_eq!(outcome.action, "recreated_file");
        assert_eq!(
            std::fs::read_to_string(root.join("sub/new.txt")).unwrap(),
            "hello"
        );
    }

    #[test]
    fn stack_is_lifo_and_new_edit_clears_redo() {
        let root = temp_project();
        let store = SnapshotStore::new();
        std::fs::write(root.join("a.txt"), "1").unwrap();
        edit(&store, &root, "a.txt", "2");
        edit(&store, &root, "a.txt", "3");
        store.undo(&root, false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "2");
        // New edit from here clears redo (the "3" future is gone).
        edit(&store, &root, "a.txt", "2b");
        assert!(!store.state().can_redo);
        assert!(store.redo(&root, false).is_err());
        store.undo(&root, false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "2");
        store.undo(&root, false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "1");
        assert!(store.undo(&root, false).is_err(), "empty stack errors");
    }

    #[test]
    fn diverged_file_refuses_until_forced_and_keeps_snapshot() {
        let root = temp_project();
        let store = SnapshotStore::new();
        std::fs::write(root.join("a.txt"), "one").unwrap();
        edit(&store, &root, "a.txt", "two");
        // The user edits the file themselves after the agent.
        std::fs::write(root.join("a.txt"), "user change").unwrap();
        let err = store.undo(&root, false).unwrap_err();
        assert!(err.to_string().contains("changed since the edit"), "{err}");
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "user change",
            "refused undo must not touch the file"
        );
        assert!(store.state().can_undo, "snapshot kept after refusal");
        store.undo(&root, true).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "one");
    }

    #[test]
    fn deleted_file_is_divergence_for_undo_of_edit() {
        let root = temp_project();
        let store = SnapshotStore::new();
        std::fs::write(root.join("a.txt"), "one").unwrap();
        edit(&store, &root, "a.txt", "two");
        std::fs::remove_file(root.join("a.txt")).unwrap();
        assert!(store.undo(&root, false).is_err());
        store.undo(&root, true).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "one");
    }

    #[test]
    fn snapshot_outside_root_is_refused_even_forced() {
        let root = temp_project();
        let other = temp_project();
        let store = SnapshotStore::new();
        std::fs::write(other.join("a.txt"), "one").unwrap();
        edit(&store, &other, "a.txt", "two");
        let err = store.undo(&root, true).unwrap_err();
        assert!(err.to_string().contains("different project"), "{err}");
        assert_eq!(std::fs::read_to_string(other.join("a.txt")).unwrap(), "two");
    }

    #[test]
    fn unchanged_and_oversized_edits_are_not_recorded() {
        let root = temp_project();
        let store = SnapshotStore::new();
        std::fs::write(root.join("a.txt"), "same").unwrap();
        let skip = edit(&store, &root, "a.txt", "same");
        assert_eq!(skip, Some(SnapshotSkip::Unchanged));
        assert!(!store.state().can_undo);

        let big = "x".repeat(MAX_SNAPSHOT_FILE_BYTES + 1);
        let skip = edit(&store, &root, "big.txt", &big);
        assert!(matches!(skip, Some(SnapshotSkip::TooLarge { .. })));
        assert!(!store.state().can_undo);
        assert!(skip.unwrap().describe().contains("cannot be undone"));

        // Oversized *before* state also skips (undo could not restore it).
        let skip = edit(&store, &root, "big.txt", "small now");
        assert!(matches!(skip, Some(SnapshotSkip::TooLarge { .. })));
    }

    #[test]
    fn stack_depth_is_capped() {
        let root = temp_project();
        let store = Arc::new(SnapshotStore::new());
        std::fs::write(root.join("a.txt"), "0").unwrap();
        for i in 1..=(MAX_SNAPSHOTS + 5) {
            edit(&store, &root, "a.txt", &i.to_string());
        }
        assert_eq!(store.state().undo_depth, MAX_SNAPSHOTS);
    }
    fn two_hunk_file() -> (String, String) {
        let old: String = (1..=20).map(|i| format!("line {i}\n")).collect();
        let new = old
            .replace("line 2\n", "LINE TWO\n")
            .replace("line 18\n", "LINE EIGHTEEN\n");
        (old, new)
    }

    #[test]
    fn hunk_review_partial_reject_then_undo_redo() {
        let root = temp_project();
        let store = SnapshotStore::new();
        let (old, new) = two_hunk_file();
        std::fs::write(root.join("a.txt"), &old).unwrap();
        edit(&store, &root, "a.txt", &new);
        let review = store.latest_review().unwrap();
        assert_eq!(review.hunks.len(), 2);
        assert!(!review.created_file);
        assert_eq!(
            store.state().last_snapshot_id.as_deref(),
            Some(review.snapshot_id.as_str())
        );

        // Keep hunk 0, reject hunk 1.
        let outcome = store
            .apply_hunk_review(&root, &review.snapshot_id, &[true, false], false)
            .unwrap();
        assert_eq!(outcome.action, "partially_rejected");
        assert_eq!((outcome.accepted, outcome.rejected), (1, 1));
        let on_disk = std::fs::read_to_string(root.join("a.txt")).unwrap();
        assert!(on_disk.contains("LINE TWO") && on_disk.contains("line 18\n"));
        assert!(!on_disk.contains("EIGHTEEN"));

        // Undo restores the original; redo re-applies the kept text.
        store.undo(&root, false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), old);
        store.redo(&root, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            on_disk
        );
    }

    #[test]
    fn hunk_review_reject_all_is_undo_and_keep_all_writes_nothing() {
        let root = temp_project();
        let store = SnapshotStore::new();
        let (old, new) = two_hunk_file();
        std::fs::write(root.join("a.txt"), &old).unwrap();
        edit(&store, &root, "a.txt", &new);
        let review = store.latest_review().unwrap();

        let kept = store
            .apply_hunk_review(&root, &review.snapshot_id, &[true, true], false)
            .unwrap();
        assert_eq!(kept.action, "kept_all");
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), new);
        assert!(store.state().can_undo, "keep-all leaves the snapshot");

        let rejected = store
            .apply_hunk_review(&root, &review.snapshot_id, &[false, false], false)
            .unwrap();
        assert_eq!(rejected.action, "rejected_all");
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), old);
        assert!(store.state().can_redo && !store.state().can_undo);
        store.redo(&root, false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), new);
    }

    #[test]
    fn hunk_review_created_file_reject_all_removes_it() {
        let root = temp_project();
        let store = SnapshotStore::new();
        edit(&store, &root, "new.txt", "hello\nworld\n");
        let review = store.latest_review().unwrap();
        assert!(review.created_file);
        store
            .apply_hunk_review(&root, &review.snapshot_id, &[false], false)
            .unwrap();
        assert!(!root.join("new.txt").exists());
        store.redo(&root, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("new.txt")).unwrap(),
            "hello\nworld\n"
        );
    }

    #[test]
    fn hunk_review_refuses_stale_diverged_and_outside_root() {
        let root = temp_project();
        let other = temp_project();
        let store = SnapshotStore::new();
        let (old, new) = two_hunk_file();
        std::fs::write(root.join("a.txt"), &old).unwrap();
        edit(&store, &root, "a.txt", &new);
        let review = store.latest_review().unwrap();
        // Stale id.
        assert!(store
            .apply_hunk_review(&root, "nope", &[true, false], false)
            .is_err());
        // Wrong decision count.
        assert!(store
            .apply_hunk_review(&root, &review.snapshot_id, &[true], false)
            .is_err());
        // Diverged file refuses until forced; file untouched.
        std::fs::write(root.join("a.txt"), "user change").unwrap();
        let err = store
            .apply_hunk_review(&root, &review.snapshot_id, &[true, false], false)
            .unwrap_err();
        assert!(err.to_string().contains("changed since the edit"), "{err}");
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "user change"
        );
        store
            .apply_hunk_review(&root, &review.snapshot_id, &[true, false], true)
            .unwrap();
        // Outside-root scope is refused even forced (fresh edit first).
        let store2 = SnapshotStore::new();
        std::fs::write(other.join("b.txt"), &old).unwrap();
        edit(&store2, &other, "b.txt", &new);
        let review2 = store2.latest_review().unwrap();
        assert!(store2
            .apply_hunk_review(&root, &review2.snapshot_id, &[false, true], true)
            .is_err());
        assert_eq!(std::fs::read_to_string(other.join("b.txt")).unwrap(), new);
        // No edits -> no review.
        assert!(SnapshotStore::new().latest_review().is_none());
    }
}
