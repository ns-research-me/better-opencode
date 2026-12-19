//! Persistent chat sessions backed by SQLite (rusqlite, bundled).
//!
//! A [`SessionStore`] owns one database file. Sessions hold an ordered
//! list of [`Message`]s stored as JSON payloads, so the message schema can
//! evolve without migrations. Reopening the same path restores everything.
//! Each session also persists its agent task list (`todo_write` output,
//! see [`crate::todos`]) as one JSON payload, replaced wholesale on
//! every update and cascade-deleted with the session. (Undo snapshots
//! are deliberately not persisted — see [`crate::snapshots`].)
//! Provider-reported token usage is recorded per session too
//! (`usage_events`, see [`crate::usage`]), and [`SessionStore::search`]
//! does full-text search over titles and message bodies. A session
//! may be a *worktree session* (see [`crate::worktrees`]): its
//! `project_path` is a linked git worktree and `worktree_repo` /
//! `worktree_branch` record where it came from, so the UI can badge
//! it and offer worktree removal. Those columns are added by an
//! in-place migration when an older database is opened. Sessions
//! can also be *pinned* (kept at the top of the list) or
//! *archived* (kept, but out of the way) — `pinned_at` /
//! `archived_at`, also migrated in place. A session is never both:
//! archiving clears the pin and pinning unarchives. Stale active
//! sessions can be *archived in bulk* once they have been inactive
//! long enough (`stale_candidates` previews, `archive_stale_before`
//! archives in one transaction — nothing is deleted, and the prune
//! clock starts at that archive time), and archived sessions can
//! be *pruned* in bulk once they have been archived long enough
//! (`prune_candidates` previews, `prune_archived_before` deletes in
//! one transaction, worktree-bound sessions skipped unless
//! explicitly included in either bulk operation). `library_stats`
//! is the read-only overview behind `boc sessions stats`: counts,
//! cumulative stale/archived age buckets in exactly those two
//! candidate shapes (so thresholds can be chosen before a dry
//! run), and the largest sessions by stored message payload.
//! Deleting/pruning frees pages inside the file but does not
//! shrink it (and the deleted bytes linger in those free pages
//! and the WAL); `database_size` reports that honestly and
//! `compact` rebuilds the file from live data only (VACUUM +
//! WAL checkpoint), reclaiming the space without deleting any
//! session. Round 246: a session may be a *child session* —
//! one subagent run stored under its parent session
//! (`parent_session_id` + `agent_name`, depth exactly one:
//! a child cannot have children, mirroring the no-nesting
//! subagent rule). Children are real sessions (transcript,
//! export, fork-to-top-level) but stay out of the top-level
//! list/stats/bulk surfaces; they are reached through
//! the parent (`list_children`), found by cross-session
//! search labelled as children (round 274), included in
//! whole-library backup (`list_all`), and deleted with
//! the parent. Round 275: a child step's usage record is
//! owned by the parent (`session_id`, kind `subagent`)
//! and attributed to the child (`child_session_id`) when
//! the child was stored — counted once in library
//! totals, included in the parent scope, and visible as
//! the child scope's subset (see [`crate::usage`]).
//! Deleting a child alone clears the attribution and
//! keeps the parent's record; deleting the parent
//! cascades both.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::compaction::SUMMARY_HEADER;
use crate::provider::Usage;
use crate::todos::{TodoItem, TodoStatus};
use crate::types::{ImageAttachment, Message, Role};
use crate::usage::{
    recorded_tool_name, summarize, summarize_stats, summarize_tool_stats, ToolOutcomeRecord,
    UsageRecord, UsageStats, UsageSummary,
};

/// Longest session title `rename` / `boc chat --title`
/// accepts, in characters. The shell caps at the same bound
/// before calling, so the desktop rename never trips this;
/// the CLI reports it.
pub const MAX_SESSION_TITLE_CHARS: usize = 200;

/// Trim and validate a session title: non-empty, at most
/// [`MAX_SESSION_TITLE_CHARS`] characters, and no control
/// characters (a newline/tab in a title breaks every
/// one-line list rendering; round 71 made this the one
/// validator for `rename` and `boc chat --title` alike).
pub fn validate_session_title(title: &str) -> Result<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        anyhow::bail!("session title must not be empty");
    }
    if trimmed.chars().any(char::is_control) {
        anyhow::bail!("session title must not contain control characters");
    }
    if trimmed.chars().count() > MAX_SESSION_TITLE_CHARS {
        anyhow::bail!(
            "session title is {} characters; the limit is {MAX_SESSION_TITLE_CHARS}",
            trimmed.chars().count()
        );
    }
    Ok(trimmed.to_string())
}

/// One conversation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub title: String,
    /// Project / working directory this session belongs to, if any.
    /// For a worktree session this is the linked worktree checkout.
    pub project_path: Option<String>,
    /// Main repo root when this session runs in a git worktree.
    #[serde(default)]
    pub worktree_repo: Option<String>,
    /// Branch checked out in the worktree (`boc/<slug>` for sessions
    /// this app created).
    #[serde(default)]
    pub worktree_branch: Option<String>,
    /// Unix epoch milliseconds.
    pub created_at: i64,
    /// Unix epoch milliseconds; bumped whenever a message is appended.
    pub updated_at: i64,
    /// Unix epoch milliseconds when pinned, `None` if not pinned.
    /// Pinning is organisation, not activity: it does not bump
    /// `updated_at`.
    #[serde(default)]
    pub pinned_at: Option<i64>,
    /// Unix epoch milliseconds when archived, `None` if active.
    /// Archived sessions keep everything (transcript, todos,
    /// usage, search hits, backups) — they are only out of the
    /// way. Never set together with `pinned_at`.
    #[serde(default)]
    pub archived_at: Option<i64>,
    /// Round 246: parent session id when this is a
    /// subagent child session, `None` for a top-level
    /// session. Children never appear in the top-level
    /// list; round 274 cross-session search finds them
    /// labelled with this link, and navigation is from
    /// the parent.
    #[serde(default)]
    pub parent_session_id: Option<String>,
    /// Round 246: subagent name that ran this child
    /// session (`task`/`general`/`explore`/`scout` or a
    /// custom agent name), `None` for top-level.
    #[serde(default)]
    pub agent_name: Option<String>,
}

impl Session {
    pub fn is_pinned(&self) -> bool {
        self.pinned_at.is_some()
    }

    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }

    /// Bound to a git worktree checkout (repo and/or branch recorded).
    /// Deleting such a session row does not remove the checkout or
    /// its branch — that is the separate, explicit worktree removal.
    /// A subagent child session (round 246).
    pub fn is_child(&self) -> bool {
        self.parent_session_id.is_some()
    }

    pub fn is_worktree_bound(&self) -> bool {
        self.worktree_repo.is_some() || self.worktree_branch.is_some()
    }
}

/// Round 270: a stored on-demand session summary
/// (the hidden `summary` agent's job, explicit
/// only — never generated automatically). It is
/// point-in-time: `message_count` is how many
/// stored messages it covered, so a later reader
/// can say it is stale when the session has grown
/// or been rewritten since. `model` is the
/// `provider/model` reference that wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionSummary {
    pub summary: String,
    pub model: Option<String>,
    pub message_count: i64,
    /// Unix epoch milliseconds when generated.
    pub updated_at: i64,
}

/// Round 370: one locally registered share of a session
/// (`share.rs`). The registry is what makes list/unshare
/// real without a hosted service: unsharing stamps
/// `revoked_at`, and this library then refuses to open or
/// import that share id. No foreign key on purpose — deleting
/// the session must not erase a revocation. The title is the
/// share's redacted title, never the stored one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionShareRecord {
    pub share_id: String,
    pub session_id: String,
    pub title: String,
    /// Unix epoch milliseconds when the share was minted.
    pub created_at: i64,
    pub message_count: i64,
    pub secrets_redacted: i64,
    /// Unix epoch milliseconds when unshared, `None` while
    /// the share is active in this library.
    pub revoked_at: Option<i64>,
}

/// One row of a session listing: the session plus its stored
/// message count, fetched in the same query (the CLI list used
/// to run one COUNT per session). Ordering matches
/// [`SessionStore::list`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionListEntry {
    pub session: Session,
    pub message_count: i64,
}

/// Everything `boc sessions show` reports about one session:
/// its metadata plus the counts that otherwise take four
/// commands to piece together (messages, stored payload,
/// task list by status, recorded usage). Read-only aggregate;
/// token/cost sums cover only records that reported them —
/// `usage_events_without_cost` names the rest, so a partial
/// sum is never presented as a complete one.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionDetail {
    pub session: Session,
    pub message_count: i64,
    pub system_message_count: i64,
    /// Stored message-payload bytes (see
    /// [`SessionStore::message_payload_bytes`]).
    pub payload_bytes: i64,
    pub todos_total: usize,
    pub todos_pending: usize,
    pub todos_in_progress: usize,
    pub todos_completed: usize,
    pub todos_cancelled: usize,
    pub usage_events: usize,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// Round 287 split sums over reporting records
    /// only, with the reporting counts beside them.
    pub cached_tokens: u64,
    pub cache_write_tokens: u64,
    pub reasoning_tokens: u64,
    pub cache_read_reported_calls: usize,
    pub cache_write_reported_calls: usize,
    pub reasoning_reported_calls: usize,
    /// Sum of recorded cost estimates; `None` when no record
    /// carries one (unknown pricing is counted, not guessed).
    pub cost_usd: Option<f64>,
    pub usage_events_without_cost: usize,
    /// Round 246: subagent child sessions stored
    /// under this session (0 for a child itself).
    pub child_sessions: usize,
    /// Round 270: stored on-demand session summary,
    /// when one was generated.
    pub summary: Option<SessionSummary>,
}

/// One active session inactive long enough to archive in bulk,
/// with the counts a preview shows. Archiving deletes nothing —
/// transcript, task list and recorded usage all stay — so unlike
/// [`PruneCandidate`] there is no usage count to warn about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleCandidate {
    pub session: Session,
    pub message_count: i64,
    pub has_todos: bool,
}

/// Result of [`SessionStore::archive_stale_before`]: what was
/// archived, and what was left alone because it is worktree-bound
/// (only non-empty when worktrees were not included).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchiveStaleOutcome {
    pub archived: Vec<StaleCandidate>,
    pub skipped_worktree: Vec<StaleCandidate>,
}

impl ArchiveStaleOutcome {
    pub fn archived_messages(&self) -> i64 {
        self.archived.iter().map(|c| c.message_count).sum()
    }
}

/// One archived session old enough to prune, with what deleting it
/// would take with it (messages, task list and recorded usage all
/// cascade-delete with the session row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneCandidate {
    pub session: Session,
    pub message_count: i64,
    pub usage_events: i64,
    pub has_todos: bool,
}

/// Result of [`SessionStore::prune_archived_before`]: what was
/// deleted, and what was left alone because it is worktree-bound
/// (only non-empty when worktrees were not included).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PruneOutcome {
    pub pruned: Vec<PruneCandidate>,
    pub skipped_worktree: Vec<PruneCandidate>,
}

impl PruneOutcome {
    pub fn pruned_messages(&self) -> i64 {
        self.pruned.iter().map(|c| c.message_count).sum()
    }
}

/// One cumulative age bucket in [`LibraryStats`]: sessions at
/// least `days` old by the relevant clock (inactivity for stale,
/// time in the archive for archived), with the messages they
/// hold and how many are worktree-bound — the ones the bulk
/// operations skip unless explicitly included. Buckets nest:
/// the 180-day bucket is a subset of the 90-day one, and so on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgeBucket {
    pub days: i64,
    pub sessions: i64,
    pub messages: i64,
    pub worktree_bound: i64,
}

/// One session's stored size, for the largest-sessions list in
/// [`LibraryStats`]. `payload_bytes` is the stored message JSON
/// (image attachments included, as base64) — a comparison
/// between sessions, not the database file size, which also
/// holds indexes, free pages and the WAL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSize {
    pub session: Session,
    pub message_count: i64,
    pub payload_bytes: i64,
}

/// Read-only overview of the whole session library
/// ([`SessionStore::library_stats`]). `active` means not
/// archived, so `pinned` is a subset of it (a corrupt
/// both-pinned-and-archived row counts in both raw totals but
/// in neither age bucket, matching the bulk operations).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryStats {
    pub total: i64,
    pub active: i64,
    pub pinned: i64,
    pub archived: i64,
    pub worktree_bound: i64,
    /// Round 246: subagent child sessions in the
    /// library. Session counts above are top-level
    /// only; message/payload/usage totals include
    /// children (they are real stored data).
    pub child_sessions: i64,
    pub messages: i64,
    /// Stored message-payload bytes across the library (see
    /// [`SessionSize::payload_bytes`] for what this is not).
    pub message_payload_bytes: i64,
    pub usage_events: i64,
    pub sessions_with_todos: i64,
    /// Sessions with no messages at all.
    pub empty_sessions: i64,
    pub oldest_created_at: Option<i64>,
    pub newest_updated_at: Option<i64>,
    /// Cumulative buckets (30/90/180 days) in the
    /// `archive-stale` candidate shape: active, unpinned,
    /// inactive at least that long.
    pub stale: Vec<AgeBucket>,
    /// Cumulative buckets (30/90/180 days) in the `prune`
    /// candidate shape: archived at least that long ago,
    /// unpinned.
    pub archived_age: Vec<AgeBucket>,
    /// Up to five sessions with messages, largest stored
    /// payload first.
    pub largest: Vec<SessionSize>,
}

/// On-disk shape of the sessions database
/// ([`SessionStore::database_size`]). `database_bytes` is
/// SQLite's own accounting (`page_count * page_size`) — unlike
/// [`LibraryStats::message_payload_bytes`] this *is* the file's
/// logical size, indexes and free pages included.
/// `reclaimable_bytes` is the free-page share: an upper-bound
/// estimate of what [`SessionStore::compact`] can hand back
/// (a rebuild also packs partly-empty pages, so the real
/// saving is reported after the fact, not promised here).
/// `file_bytes`/`wal_bytes` are the actual files on disk
/// (`None` for an in-memory store; `wal_bytes` is `None` when
/// no WAL file exists).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseSize {
    pub page_size: i64,
    pub page_count: i64,
    pub freelist_count: i64,
    pub database_bytes: i64,
    pub reclaimable_bytes: i64,
    pub file_bytes: Option<i64>,
    pub wal_bytes: Option<i64>,
}

/// Result of [`SessionStore::compact`]: sizes before/after
/// (both measured after a WAL checkpoint, so the comparison is
/// apples-to-apples), the live row counts it preserved, and
/// the post-compact integrity check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactOutcome {
    pub before: DatabaseSize,
    pub after: DatabaseSize,
    pub sessions: i64,
    pub messages: i64,
    pub integrity_ok: bool,
}

impl CompactOutcome {
    /// Database bytes handed back (never negative in practice;
    /// clamped so a rebuild that somehow grew the file reports
    /// 0 reclaimed rather than a negative saving).
    pub fn reclaimed_bytes(&self) -> i64 {
        (self.before.database_bytes - self.after.database_bytes).max(0)
    }
}

/// Age thresholds (days) reported by [`SessionStore::library_stats`].
pub const STATS_AGE_DAYS: [i64; 3] = [30, 90, 180];

fn now_ms() -> i64 {
    crate::time::now_ms()
}

/// Bump one session's `updated_at` to now — strictly past every
/// other session's, even when two appends land in the same
/// millisecond (or the clock steps backwards). Recency order
/// (`list`, `boc chat --continue`) is only as honest as this
/// column: with a plain `= now_ms()` a rapid touch could tie
/// with the previous session and the tie-break (created_at/id)
/// would silently pick the wrong "most recent" one — the
/// round-52 `--continue` test flaked on exactly that. The
/// `+1` only ever wins inside the same millisecond, so the
/// value stays a real timestamp for age/staleness math.
const TOUCH_SESSION_SQL: &str = "UPDATE sessions SET updated_at = \
    MAX(?2, (SELECT COALESCE(MAX(updated_at), 0) + 1 FROM sessions)) \
    WHERE id = ?1";

/// SQLite-backed store for sessions and their messages.
///
/// Internally mutex-guarded, so a single store can be shared across
/// threads (e.g. Tauri commands) behind an `Arc`.
pub struct SessionStore {
    conn: Mutex<Connection>,
    /// Database file, when file-backed (for on-disk sizes).
    path: Option<PathBuf>,
}

impl SessionStore {
    /// Open (creating if needed) the database at `path`.
    /// Parent directories are created.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("creating session dir {}", parent.display()))?;
            }
        }
        let conn = Connection::open(path)
            .with_context(|| format!("opening session database {}", path.display()))?;
        Self::from_connection(conn, Some(path.to_path_buf()))
    }

    /// Ephemeral in-memory store (tests, previews).
    pub fn open_in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?, None)
    }

    fn from_connection(conn: Connection, path: Option<PathBuf>) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS sessions (
                 id           TEXT PRIMARY KEY,
                 title        TEXT NOT NULL,
                 project_path TEXT,
                 worktree_repo   TEXT,
                 worktree_branch TEXT,
                 created_at   INTEGER NOT NULL,
                 updated_at   INTEGER NOT NULL,
                 pinned_at    INTEGER,
                 archived_at  INTEGER,
                 parent_session_id TEXT,
                 agent_name   TEXT
             );
             CREATE TABLE IF NOT EXISTS messages (
                 id         INTEGER PRIMARY KEY AUTOINCREMENT,
                 session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                 payload    TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_messages_session
                 ON messages(session_id, id);
             CREATE TABLE IF NOT EXISTS session_todos (
                 session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
                 payload    TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS usage_events (
                 id                INTEGER PRIMARY KEY AUTOINCREMENT,
                 session_id        TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                 kind              TEXT,
                 child_session_id  TEXT,
                 preset            TEXT NOT NULL,
                 model             TEXT NOT NULL,
                 prompt_tokens     INTEGER,
                 completion_tokens INTEGER,
                 total_tokens      INTEGER,
                 cached_tokens     INTEGER,
                 cache_write_tokens INTEGER,
                 reasoning_tokens  INTEGER,
                 cost_usd          REAL,
                 created_at        INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_usage_session
                 ON usage_events(session_id, id);
             CREATE TABLE IF NOT EXISTS tool_events (
                 id               INTEGER PRIMARY KEY AUTOINCREMENT,
                 session_id       TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                 child_session_id TEXT,
                 tool             TEXT NOT NULL,
                 is_error         INTEGER NOT NULL,
                 created_at       INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_tool_events_session
                 ON tool_events(session_id, id);
             CREATE TABLE IF NOT EXISTS session_shares (
                 share_id    TEXT PRIMARY KEY,
                 session_id  TEXT NOT NULL,
                 title       TEXT NOT NULL,
                 created_at  INTEGER NOT NULL,
                 message_count INTEGER NOT NULL,
                 secrets_redacted INTEGER NOT NULL,
                 revoked_at  INTEGER
             );
             CREATE INDEX IF NOT EXISTS idx_session_shares_session
                 ON session_shares(session_id, created_at);
             CREATE TABLE IF NOT EXISTS session_summaries (
                 session_id    TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
                 summary       TEXT NOT NULL,
                 model         TEXT,
                 message_count INTEGER NOT NULL,
                 updated_at    INTEGER NOT NULL
             );",
        )?;
        // Migration for databases created before worktree sessions
        // or pin/archive: add the columns in place when missing
        // (existing rows get NULL = ordinary, active, unpinned
        // session). Idempotent.
        {
            let mut stmt = conn.prepare("PRAGMA table_info(sessions)")?;
            let columns: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<std::result::Result<_, _>>()?;
            drop(stmt);
            for (column, kind) in [
                ("worktree_repo", "TEXT"),
                ("worktree_branch", "TEXT"),
                ("pinned_at", "INTEGER"),
                ("archived_at", "INTEGER"),
                ("parent_session_id", "TEXT"),
                ("agent_name", "TEXT"),
            ] {
                if !columns.iter().any(|c| c == column) {
                    conn.execute(
                        &format!("ALTER TABLE sessions ADD COLUMN {column} {kind}"),
                        [],
                    )?;
                }
            }
        }
        // Round 272 migration: usage_events.kind
        // (turn/title/compaction/summary). Existing
        // rows keep NULL and read back as `turn` —
        // they were all agent steps. Round 275:
        // usage_events.child_session_id (attribution
        // for subagent steps; existing rows keep NULL
        // and stay parent-only — which child ran a
        // pre-275 step is not guessed). Plain TEXT,
        // no foreign key: deleting a child clears the
        // attribution in the delete transaction and
        // keeps the parent-owned record, which an
        // ON DELETE CASCADE would destroy and an
        // ALTER TABLE cannot retrofit as SET NULL.
        {
            let mut stmt = conn.prepare("PRAGMA table_info(usage_events)")?;
            let columns: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<std::result::Result<_, _>>()?;
            drop(stmt);
            for column in ["kind", "child_session_id"] {
                if !columns.iter().any(|c| c == column) {
                    conn.execute(
                        &format!("ALTER TABLE usage_events ADD COLUMN {column} TEXT"),
                        [],
                    )?;
                }
            }
            // Round 287: cache/reasoning split columns.
            // Existing rows keep NULL = not reported
            // (the split was not recorded before, and
            // none is reconstructed from transcripts).
            for column in ["cached_tokens", "cache_write_tokens", "reasoning_tokens"] {
                if !columns.iter().any(|c| c == column) {
                    conn.execute(
                        &format!("ALTER TABLE usage_events ADD COLUMN {column} INTEGER"),
                        [],
                    )?;
                }
            }
            // The child index is created here, after
            // the column exists — in the schema batch
            // above it would fail on a pre-275 table.
            conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_usage_child \
                 ON usage_events(child_session_id, id);",
            )?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
            path,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        // A poisoned lock only means another thread panicked mid-query;
        // the connection itself is still usable.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Create a new empty session.
    pub fn create(&self, title: impl Into<String>, project_path: Option<&str>) -> Result<Session> {
        self.create_inner(title.into(), project_path, None, None, false)
    }

    /// Round 362: create a new empty session already archived
    /// (OpenCode `run --archived`): the archive stamp is the
    /// creation moment, written in the same insert, so a
    /// scripted run never appears in the active list even
    /// briefly and a failed turn still leaves it archived.
    /// It stays fully stored and searchable; unarchiving is
    /// the explicit way back to continuing it.
    pub fn create_archived(
        &self,
        title: impl Into<String>,
        project_path: Option<&str>,
    ) -> Result<Session> {
        self.create_inner(title.into(), project_path, None, None, true)
    }

    /// Create a session bound to a git worktree checkout:
    /// `project_path` is the worktree, `worktree_repo` the main repo
    /// root and `worktree_branch` its branch (see
    /// [`crate::worktrees::create_worktree`]).
    pub fn create_worktree_session(
        &self,
        title: impl Into<String>,
        worktree_path: &str,
        worktree_repo: &str,
        worktree_branch: &str,
    ) -> Result<Session> {
        self.create_inner(
            title.into(),
            Some(worktree_path),
            Some(worktree_repo),
            Some(worktree_branch),
            false,
        )
    }

    /// Round 362: [`Self::create_worktree_session`] already
    /// archived (see [`Self::create_archived`]); the worktree
    /// checkout and branch are created exactly as usual —
    /// archiving organises the session, it does not remove
    /// the checkout.
    pub fn create_worktree_session_archived(
        &self,
        title: impl Into<String>,
        worktree_path: &str,
        worktree_repo: &str,
        worktree_branch: &str,
    ) -> Result<Session> {
        self.create_inner(
            title.into(),
            Some(worktree_path),
            Some(worktree_repo),
            Some(worktree_branch),
            true,
        )
    }

    fn create_inner(
        &self,
        title: String,
        project_path: Option<&str>,
        worktree_repo: Option<&str>,
        worktree_branch: Option<&str>,
        archived: bool,
    ) -> Result<Session> {
        self.create_inner_linked(
            title,
            project_path,
            worktree_repo,
            worktree_branch,
            None,
            None,
            archived,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_inner_linked(
        &self,
        title: String,
        project_path: Option<&str>,
        worktree_repo: Option<&str>,
        worktree_branch: Option<&str>,
        parent_session_id: Option<&str>,
        agent_name: Option<&str>,
        archived: bool,
    ) -> Result<Session> {
        let now = now_ms();
        let session = Session {
            id: uuid::Uuid::new_v4().to_string(),
            title,
            project_path: project_path.map(str::to_string),
            worktree_repo: worktree_repo.map(str::to_string),
            worktree_branch: worktree_branch.map(str::to_string),
            created_at: now,
            updated_at: now,
            pinned_at: None,
            // Round 362: archived-at-creation stamps the
            // creation moment (never both pinned+archived).
            archived_at: archived.then_some(now),
            parent_session_id: parent_session_id.map(str::to_string),
            agent_name: agent_name.map(str::to_string),
        };
        self.lock().execute(
            "INSERT INTO sessions (id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at, archived_at, parent_session_id, agent_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                session.id,
                session.title,
                session.project_path,
                session.worktree_repo,
                session.worktree_branch,
                session.created_at,
                session.updated_at,
                session.archived_at,
                session.parent_session_id,
                session.agent_name
            ],
        )?;
        Ok(session)
    }

    /// Round 246: create a subagent child session
    /// under `parent_id`. Depth is exactly one: the
    /// parent must exist and be top-level (a child
    /// spawning children would break the no-nesting
    /// subagent rule). Title/agent are validated like
    /// a rename; callers cap long descriptions first.
    pub fn create_child_session(
        &self,
        parent_id: &str,
        title: impl Into<String>,
        project_path: Option<&str>,
        agent_name: &str,
    ) -> Result<Session> {
        let title = validate_session_title(&title.into())?;
        let agent = agent_name.trim();
        if agent.is_empty() || agent.chars().count() > 64 || agent.chars().any(char::is_control) {
            anyhow::bail!("child session agent name {agent_name:?} is not usable");
        }
        let parent = self
            .get(parent_id)?
            .ok_or_else(|| anyhow::anyhow!("no such parent session: {parent_id}"))?;
        if parent.is_child() {
            anyhow::bail!(
                "session {parent_id} is itself a subagent child session — children cannot have children"
            );
        }
        self.create_inner_linked(
            title,
            project_path,
            None,
            None,
            Some(parent_id),
            Some(agent),
            // A child of an archived-at-creation parent is
            // still a normal child row (children list under
            // their parent, never in the active list).
            false,
        )
    }

    /// Round 246: link/unlink a stored session as a
    /// child (backup restore relinking, single-import
    /// agent label). `parent_id: None` keeps it
    /// top-level. Validates the parent exists, is
    /// top-level, and is not the session itself.
    pub fn set_child_link(
        &self,
        id: &str,
        parent_id: Option<&str>,
        agent_name: Option<&str>,
    ) -> Result<bool> {
        if let Some(parent_id) = parent_id {
            if parent_id == id {
                anyhow::bail!("a session cannot be its own parent");
            }
            let parent = self
                .get(parent_id)?
                .ok_or_else(|| anyhow::anyhow!("no such parent session: {parent_id}"))?;
            if parent.is_child() {
                anyhow::bail!(
                    "session {parent_id} is itself a subagent child session — children cannot have children"
                );
            }
        }
        let n = self.lock().execute(
            "UPDATE sessions SET parent_session_id = ?2, agent_name = ?3 WHERE id = ?1",
            params![id, parent_id, agent_name],
        )?;
        Ok(n > 0)
    }

    /// Clear a session's worktree binding (the worktree was removed;
    /// the session itself and its transcript stay, retargeted at
    /// `project_path` — usually the main repo — or left unbound).
    /// Returns `false` if the session does not exist.
    pub fn clear_worktree(&self, id: &str, project_path: Option<&str>) -> Result<bool> {
        let n = self.lock().execute(
            "UPDATE sessions SET project_path = ?2, worktree_repo = NULL, \
             worktree_branch = NULL, updated_at = ?3 WHERE id = ?1",
            params![id, project_path, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// Top-level sessions: pinned first (most recently pinned
    /// first), then active sessions most recently updated
    /// first, archived last. Archived sessions are included —
    /// callers that show a sidebar filter them out. Round 246:
    /// subagent child sessions are excluded (reach them via
    /// [`Self::list_children`]); search is the one
    /// cross-session surface that includes them, labelled
    /// (round 274), and whole-library backup uses
    /// [`Self::list_all`] so no
    /// child transcript is lost.
    pub fn list(&self) -> Result<Vec<Session>> {
        self.list_inner(false)
    }

    /// Every session including subagent children, same order
    /// as [`Self::list`] (whole-library backup).
    pub fn list_all(&self) -> Result<Vec<Session>> {
        self.list_inner(true)
    }

    fn list_inner(&self, include_children: bool) -> Result<Vec<Session>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(if include_children {
            "SELECT id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at, pinned_at, archived_at, parent_session_id, agent_name
             FROM sessions
             ORDER BY (archived_at IS NOT NULL), (pinned_at IS NULL),
                      pinned_at DESC, updated_at DESC, created_at DESC, id"
        } else {
            "SELECT id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at, pinned_at, archived_at, parent_session_id, agent_name
             FROM sessions WHERE parent_session_id IS NULL
             ORDER BY (archived_at IS NOT NULL), (pinned_at IS NULL),
                      pinned_at DESC, updated_at DESC, created_at DESC, id"
        })?;
        let rows = stmt.query_map([], row_to_session)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// [`Self::list`] with each session's stored message count,
    /// in one query (LEFT JOIN so empty sessions count 0, never
    /// vanish). Same order as `list`. Read-only; this is what
    /// `boc sessions [--json]` renders.
    pub fn list_with_message_counts(&self) -> Result<Vec<SessionListEntry>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT s.id, s.title, s.project_path, s.worktree_repo, s.worktree_branch, \
                    s.created_at, s.updated_at, s.pinned_at, s.archived_at, s.parent_session_id, s.agent_name, \
                    COUNT(m.id) \
             FROM sessions s LEFT JOIN messages m ON m.session_id = s.id \
             WHERE s.parent_session_id IS NULL \
             GROUP BY s.id \
             ORDER BY (s.archived_at IS NOT NULL), (s.pinned_at IS NULL), \
                      s.pinned_at DESC, s.updated_at DESC, s.created_at DESC, s.id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SessionListEntry {
                session: row_to_session(row)?,
                message_count: row.get(11)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Round 246: one parent's subagent child
    /// sessions with message counts, oldest first
    /// (insertion order — sibling navigation
    /// order). Empty for a child/unknown parent.
    pub fn list_children(&self, parent_id: &str) -> Result<Vec<SessionListEntry>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT s.id, s.title, s.project_path, s.worktree_repo, s.worktree_branch, \
                    s.created_at, s.updated_at, s.pinned_at, s.archived_at, s.parent_session_id, s.agent_name, \
                    COUNT(m.id) \
             FROM sessions s LEFT JOIN messages m ON m.session_id = s.id \
             WHERE s.parent_session_id = ?1 \
             GROUP BY s.id \
             ORDER BY s.created_at ASC, s.rowid ASC",
        )?;
        let rows = stmt.query_map(params![parent_id], |row| {
            Ok(SessionListEntry {
                session: row_to_session(row)?,
                message_count: row.get(11)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// One session by id, or `None` if it does not exist.
    pub fn get(&self, id: &str) -> Result<Option<Session>> {
        let conn = self.lock();
        let session = conn
            .query_row(
                "SELECT id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at, pinned_at, archived_at, parent_session_id, agent_name
                 FROM sessions WHERE id = ?1",
                params![id],
                row_to_session,
            )
            .optional()?;
        Ok(session)
    }

    /// Rename a session. The title is trimmed, must be
    /// non-empty and at most [`MAX_SESSION_TITLE_CHARS`]
    /// characters (an over-long title is an error here, never
    /// silently truncated — callers that cap for display, like
    /// the shell, do so before calling). Renaming is
    /// organisation, not activity: like pin/archive it does
    /// not bump `updated_at`, so it neither reorders the list
    /// nor resets the archive-stale inactivity clock.
    /// Returns `false` if the session does not exist.
    pub fn rename(&self, id: &str, title: &str) -> Result<bool> {
        let title = validate_session_title(title)?;
        let n = self.lock().execute(
            "UPDATE sessions SET title = ?2 WHERE id = ?1",
            params![id, title],
        )?;
        Ok(n > 0)
    }

    /// One session's metadata plus its message/task/usage
    /// counts ([`SessionDetail`]), or `None` if it does not
    /// exist. Read-only.
    pub fn detail(&self, id: &str) -> Result<Option<SessionDetail>> {
        let conn = self.lock();
        Self::detail_on(&conn, id)
    }

    /// [`Self::detail`] against an already-held connection (or
    /// transaction), so a caller can read the detail and act on
    /// it atomically under the same lock — see
    /// [`Self::delete_returning_detail`].
    fn detail_on(conn: &Connection, id: &str) -> Result<Option<SessionDetail>> {
        let Some(session) = conn
            .query_row(
                "SELECT id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at, pinned_at, archived_at, parent_session_id, agent_name \
                 FROM sessions WHERE id = ?1",
                params![id],
                row_to_session,
            )
            .optional()?
        else {
            return Ok(None);
        };
        let todos: Vec<TodoItem> = match conn
            .query_row(
                "SELECT payload FROM session_todos WHERE session_id = ?1",
                params![id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            None => Vec::new(),
            Some(payload) => {
                serde_json::from_str(&payload).context("decoding stored todo payload")?
            }
        };
        let count_status = |status: TodoStatus| todos.iter().filter(|t| t.status == status).count();
        let mut usage_stmt = conn.prepare(
            // Round 275: a child's detail shows its
            // attributed subset (owned by the parent);
            // a parent's shows its own, child steps
            // included. OR, counted once per row.
            "SELECT prompt_tokens, completion_tokens, total_tokens, cost_usd, \
                    cached_tokens, cache_write_tokens, reasoning_tokens \
             FROM usage_events \
             WHERE session_id = ?1 OR child_session_id = ?1 ORDER BY id ASC",
        )?;
        let usage_rows = usage_stmt.query_map(params![id], |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<f64>>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, Option<i64>>(6)?,
            ))
        })?;
        let mut usage_events = 0usize;
        let (mut prompt_tokens, mut completion_tokens, mut total_tokens) = (0u64, 0u64, 0u64);
        let (mut cached_tokens, mut cache_write_tokens, mut reasoning_tokens) = (0u64, 0u64, 0u64);
        let (mut cache_read_reported_calls, mut cache_write_reported_calls) = (0usize, 0usize);
        let mut reasoning_reported_calls = 0usize;
        let mut cost_usd: Option<f64> = None;
        let mut usage_events_without_cost = 0usize;
        for row in usage_rows {
            let (prompt, completion, total, cost, cached, cache_write, reasoning) = row?;
            usage_events += 1;
            prompt_tokens += prompt.map(|v| v as u64).unwrap_or(0);
            completion_tokens += completion.map(|v| v as u64).unwrap_or(0);
            total_tokens += total.map(|v| v as u64).unwrap_or(0);
            if let Some(v) = cached {
                cached_tokens += v as u64;
                cache_read_reported_calls += 1;
            }
            if let Some(v) = cache_write {
                cache_write_tokens += v as u64;
                cache_write_reported_calls += 1;
            }
            if let Some(v) = reasoning {
                reasoning_tokens += v as u64;
                reasoning_reported_calls += 1;
            }
            match cost {
                Some(cost) => *cost_usd.get_or_insert(0.0) += cost,
                None => usage_events_without_cost += 1,
            }
        }
        drop(usage_stmt);
        let mut msg_stmt =
            conn.prepare("SELECT payload FROM messages WHERE session_id = ?1 ORDER BY id ASC")?;
        let payloads = msg_stmt.query_map(params![id], |r| r.get::<_, String>(0))?;
        let mut message_count = 0i64;
        let mut system_message_count = 0i64;
        let mut payload_bytes = 0i64;
        for payload in payloads {
            let payload = payload?;
            message_count += 1;
            payload_bytes += payload.len() as i64;
            let message: Message =
                serde_json::from_str(&payload).context("decoding stored message payload")?;
            if message.role == Role::System {
                system_message_count += 1;
            }
        }
        let summary = conn
            .query_row(
                "SELECT summary, model, message_count, updated_at \
                 FROM session_summaries WHERE session_id = ?1",
                params![id],
                |r| {
                    Ok(SessionSummary {
                        summary: r.get(0)?,
                        model: r.get(1)?,
                        message_count: r.get(2)?,
                        updated_at: r.get(3)?,
                    })
                },
            )
            .optional()?;
        let child_sessions: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sessions WHERE parent_session_id = ?1",
            params![id],
            |r| r.get(0),
        )?;
        Ok(Some(SessionDetail {
            session,
            message_count,
            system_message_count,
            payload_bytes,
            todos_total: todos.len(),
            todos_pending: count_status(TodoStatus::Pending),
            todos_in_progress: count_status(TodoStatus::InProgress),
            todos_completed: count_status(TodoStatus::Completed),
            todos_cancelled: count_status(TodoStatus::Cancelled),
            usage_events,
            prompt_tokens,
            completion_tokens,
            total_tokens,
            cached_tokens,
            cache_write_tokens,
            reasoning_tokens,
            cache_read_reported_calls,
            cache_write_reported_calls,
            reasoning_reported_calls,
            cost_usd,
            usage_events_without_cost,
            child_sessions: child_sessions as usize,
            summary,
        }))
    }

    /// Pin or unpin a session. Pinned sessions list first.
    /// Pinning an archived session unarchives it (a session is
    /// never both pinned and archived). Does not bump
    /// `updated_at` — pinning is organisation, not activity, and
    /// must not pretend the conversation just changed. Returns
    /// `false` if the session does not exist.
    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<bool> {
        let n = if pinned {
            self.lock().execute(
                "UPDATE sessions SET pinned_at = ?2, archived_at = NULL WHERE id = ?1",
                params![id, now_ms()],
            )?
        } else {
            self.lock().execute(
                "UPDATE sessions SET pinned_at = NULL WHERE id = ?1",
                params![id],
            )?
        };
        Ok(n > 0)
    }

    /// Archive or unarchive a session. Archived sessions keep
    /// their transcript, todos, usage and search hits; they only
    /// leave the active list. Archiving clears any pin (never
    /// both); unarchiving does not restore the pin. Does not
    /// bump `updated_at`. Returns `false` if the session does
    /// not exist.
    pub fn set_archived(&self, id: &str, archived: bool) -> Result<bool> {
        let n = if archived {
            self.lock().execute(
                "UPDATE sessions SET archived_at = ?2, pinned_at = NULL WHERE id = ?1",
                params![id, now_ms()],
            )?
        } else {
            self.lock().execute(
                "UPDATE sessions SET archived_at = NULL WHERE id = ?1",
                params![id],
            )?
        };
        Ok(n > 0)
    }

    /// Restore exact pin/archive timestamps (session import /
    /// backup restore, so a restored library keeps its
    /// organisation). Both set is an error — the invariant is
    /// never both — as is a negative timestamp. Does not bump
    /// `updated_at`. Returns `false` if the session does not
    /// exist.
    pub fn set_organization(
        &self,
        id: &str,
        pinned_at: Option<i64>,
        archived_at: Option<i64>,
    ) -> Result<bool> {
        if pinned_at.is_some() && archived_at.is_some() {
            anyhow::bail!("a session cannot be both pinned and archived");
        }
        if pinned_at.is_some_and(|t| t < 0) || archived_at.is_some_and(|t| t < 0) {
            anyhow::bail!("pin/archive timestamps must not be negative");
        }
        let n = self.lock().execute(
            "UPDATE sessions SET pinned_at = ?2, archived_at = ?3 WHERE id = ?1",
            params![id, pinned_at, archived_at],
        )?;
        Ok(n > 0)
    }

    /// Retarget a session at a different project folder (`None`
    /// clears it, so the caller falls back to its default root).
    /// Retargeting also clears any worktree binding — the session no
    /// longer runs in that checkout (the worktree itself is left on
    /// disk; removing it is a separate, explicit action).
    /// Returns `false` if the session does not exist.
    pub fn set_project_path(&self, id: &str, project_path: Option<&str>) -> Result<bool> {
        let n = self.lock().execute(
            "UPDATE sessions SET project_path = ?2, worktree_repo = NULL, worktree_branch = NULL, updated_at = ?3 WHERE id = ?1",
            params![id, project_path, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// Delete a session and (via cascade) all of its messages.
    /// Returns `false` if it did not exist.
    pub fn delete(&self, id: &str) -> Result<bool> {
        // Round 246: children go with the parent —
        // orphaning them would surface subagent runs
        // as top-level sessions. Round 275: deleting
        // a child alone keeps its parent-owned usage
        // records, attribution cleared (the spend
        // happened; only the link to the gone child
        // goes). For a parent the records cascade
        // with it anyway.
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE usage_events SET child_session_id = NULL \
             WHERE child_session_id = ?1 \
                OR child_session_id IN \
                   (SELECT id FROM sessions WHERE parent_session_id = ?1)",
            params![id],
        )?;
        // Round 286: tool outcomes follow the same
        // rule — parent-owned rows stay, attribution
        // to the gone child clears.
        tx.execute(
            "UPDATE tool_events SET child_session_id = NULL \
             WHERE child_session_id = ?1 \
                OR child_session_id IN \
                   (SELECT id FROM sessions WHERE parent_session_id = ?1)",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM sessions WHERE parent_session_id = ?1",
            params![id],
        )?;
        let n = tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(n > 0)
    }

    /// Permanently delete one session and return what it held
    /// ([`SessionDetail`] captured in the same transaction as
    /// the delete, so the report can never describe a different
    /// state than the one removed), or `None` if it did not
    /// exist — in which case nothing is deleted. Messages, the
    /// task list and recorded usage cascade with the row. A
    /// worktree checkout/branch is never touched: deleting the
    /// session row only orphans that tracking, which is why the
    /// CLI preview names the binding before `--yes`. This is
    /// the write half of `boc sessions delete`; the desktop
    /// sidebar keeps using [`Self::delete`] behind its own
    /// confirm dialog.
    pub fn delete_returning_detail(&self, id: &str) -> Result<Option<SessionDetail>> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let Some(detail) = Self::detail_on(&tx, id)? else {
            return Ok(None);
        };
        // Round 275: as in `delete` — a child deleted
        // alone leaves its parent-owned usage records
        // behind, unattributed.
        tx.execute(
            "UPDATE usage_events SET child_session_id = NULL \
             WHERE child_session_id = ?1 \
                OR child_session_id IN \
                   (SELECT id FROM sessions WHERE parent_session_id = ?1)",
            params![id],
        )?;
        // Round 286: tool outcomes follow the same
        // rule — parent-owned rows stay, attribution
        // to the gone child clears.
        tx.execute(
            "UPDATE tool_events SET child_session_id = NULL \
             WHERE child_session_id = ?1 \
                OR child_session_id IN \
                   (SELECT id FROM sessions WHERE parent_session_id = ?1)",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM sessions WHERE parent_session_id = ?1",
            params![id],
        )?;
        let n = tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        if n != 1 {
            anyhow::bail!(
                "session {id} changed while deleting it; nothing was deleted — preview again"
            );
        }
        tx.commit()?;
        Ok(Some(detail))
    }

    /// Archive several sessions in one transaction, stamping
    /// `archived_at_ms`, re-checking each row is still active,
    /// unpinned and not worktree-bound. Any mismatch (pinned,
    /// archived or bound after the caller's preview, or a
    /// duplicate/unknown id) aborts the whole operation and
    /// archives nothing. This is the write half of duplicate
    /// cleanup (`export::archive_duplicate_copies`): archiving
    /// deletes nothing, does not bump `updated_at`, and each
    /// session can be brought back with [`Self::set_archived`].
    /// The prune clock starts at this stamp, like bulk
    /// archive-stale. Returns how many were archived.
    pub fn archive_sessions(&self, ids: &[String], archived_at_ms: i64) -> Result<usize> {
        if archived_at_ms < 0 {
            anyhow::bail!("archive time must not be negative");
        }
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        for id in ids {
            let n = tx.execute(
                "UPDATE sessions SET archived_at = ?2, pinned_at = NULL \
                 WHERE id = ?1 AND archived_at IS NULL AND pinned_at IS NULL \
                   AND worktree_repo IS NULL AND worktree_branch IS NULL",
                params![id, archived_at_ms],
            )?;
            if n != 1 {
                anyhow::bail!(
                    "session {id} changed while archiving duplicate copies \
                     (pinned, archived or worktree-bound?); nothing was \
                     archived — preview again"
                );
            }
        }
        tx.commit()?;
        Ok(ids.len())
    }

    /// Permanently delete several sessions in one transaction,
    /// re-checking each row is still archived, unpinned and not
    /// worktree-bound. Any mismatch (unarchived, pinned or bound
    /// after the caller's preview, or a duplicate/unknown id)
    /// aborts the whole operation and deletes nothing. This is
    /// the write half of duplicate cleanup
    /// (`export::delete_archived_duplicate_copies`): only copies
    /// that already went through the reversible archive step can
    /// be deleted this way, and messages/task list/usage cascade
    /// with each row. Returns how many were deleted.
    pub fn delete_archived_sessions(&self, ids: &[String]) -> Result<usize> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        for id in ids {
            let n = tx.execute(
                "DELETE FROM sessions \
                 WHERE id = ?1 AND archived_at IS NOT NULL AND pinned_at IS NULL \
                   AND worktree_repo IS NULL AND worktree_branch IS NULL",
                params![id],
            )?;
            if n != 1 {
                anyhow::bail!(
                    "session {id} changed while deleting archived duplicate \
                     copies (unarchived, pinned or worktree-bound?); nothing \
                     was deleted — preview again"
                );
            }
            // Round 246: its child sessions go too.
            tx.execute(
                "DELETE FROM sessions WHERE parent_session_id = ?1",
                params![id],
            )?;
        }
        tx.commit()?;
        Ok(ids.len())
    }

    /// Active sessions inactive since at or before `cutoff_ms`
    /// (epoch millis), longest-inactive first — the candidates for
    /// [`Self::archive_stale_before`]. Inactivity is measured from
    /// `updated_at` (bumped when a message is appended), so a
    /// session touched recently is never stale however old it is.
    /// Pinned sessions are never candidates (pinning is the
    /// explicit "keep this in front of me" signal) and neither are
    /// already-archived ones. Read-only.
    pub fn stale_candidates(&self, cutoff_ms: i64) -> Result<Vec<StaleCandidate>> {
        if cutoff_ms < 0 {
            anyhow::bail!("stale cutoff must not be negative");
        }
        let conn = self.lock();
        Self::stale_candidates_on(&conn, cutoff_ms)
    }

    fn stale_candidates_on(conn: &Connection, cutoff_ms: i64) -> Result<Vec<StaleCandidate>> {
        let mut stmt = conn.prepare(
            "SELECT s.id, s.title, s.project_path, s.worktree_repo, s.worktree_branch, \
                    s.created_at, s.updated_at, s.pinned_at, s.archived_at, s.parent_session_id, s.agent_name, \
                    (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id), \
                    EXISTS(SELECT 1 FROM session_todos t WHERE t.session_id = s.id) \
             FROM sessions s \
             WHERE s.parent_session_id IS NULL AND s.archived_at IS NULL AND s.pinned_at IS NULL \
               AND s.updated_at <= ?1 \
             ORDER BY s.updated_at ASC, s.created_at ASC, s.id",
        )?;
        let rows = stmt.query_map(params![cutoff_ms], |row| {
            Ok(StaleCandidate {
                session: row_to_session(row)?,
                message_count: row.get(11)?,
                has_todos: row.get::<_, i64>(12)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Archive every active session inactive since at or before
    /// `cutoff_ms`, stamping `archived_at_ms` as the archive time.
    /// Nothing is deleted: transcripts, task lists, recorded usage
    /// and search hits all survive, and each session can be brought
    /// back with [`Self::set_archived`]. The stamp is the moment
    /// the prune clock starts — a session archived here is *not*
    /// immediately prune-eligible however long it was inactive,
    /// which is why `archived_at_ms` before the cutoff is refused.
    /// `updated_at` is untouched (archiving is organisation, not
    /// activity). Callers preview with [`Self::stale_candidates`]
    /// and confirm first (the CLI is dry-run by default). One
    /// transaction: candidates are re-selected inside it and each
    /// update re-checks the active/unpinned/inactive condition, so
    /// a session pinned or touched by another process after the
    /// preview is not archived out from under its owner — a
    /// mismatch aborts the whole operation and archives nothing.
    ///
    /// Worktree-bound sessions are skipped (and reported) unless
    /// `include_worktrees`: archiving one hides the session that
    /// tracks a checkout, and that should be a deliberate choice,
    /// even though the checkout and branch are never touched here.
    pub fn archive_stale_before(
        &self,
        cutoff_ms: i64,
        include_worktrees: bool,
        archived_at_ms: i64,
    ) -> Result<ArchiveStaleOutcome> {
        if cutoff_ms < 0 {
            anyhow::bail!("stale cutoff must not be negative");
        }
        if archived_at_ms < cutoff_ms {
            anyhow::bail!(
                "archive time must not be before the stale cutoff — \
                 bulk-archived sessions start their prune clock when \
                 they are archived, not when they went inactive"
            );
        }
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let candidates = Self::stale_candidates_on(&tx, cutoff_ms)?;
        let mut outcome = ArchiveStaleOutcome::default();
        for candidate in candidates {
            if candidate.session.is_worktree_bound() && !include_worktrees {
                outcome.skipped_worktree.push(candidate);
                continue;
            }
            let n = tx.execute(
                "UPDATE sessions SET archived_at = ?2, pinned_at = NULL \
                 WHERE id = ?1 AND archived_at IS NULL AND pinned_at IS NULL \
                   AND updated_at <= ?3",
                params![candidate.session.id, archived_at_ms, cutoff_ms],
            )?;
            if n != 1 {
                anyhow::bail!(
                    "session {} changed while archiving stale sessions \
                     (pinned or touched?); nothing was archived — preview again",
                    candidate.session.id
                );
            }
            outcome.archived.push(candidate);
        }
        tx.commit()?;
        Ok(outcome)
    }

    /// Archived sessions archived at or before `cutoff_ms` (epoch
    /// millis), oldest-archived first — the candidates for
    /// [`Self::prune_archived_before`]. Age is measured from when a
    /// session was archived, not from its last message: archiving
    /// is the "I am done with this" signal, and a session archived
    /// yesterday after a year of silence is not old. Active and
    /// pinned sessions are never candidates (the `pinned_at IS
    /// NULL` check is defence in depth — the invariant already
    /// says a session is never both). Read-only.
    pub fn prune_candidates(&self, cutoff_ms: i64) -> Result<Vec<PruneCandidate>> {
        if cutoff_ms < 0 {
            anyhow::bail!("prune cutoff must not be negative");
        }
        let conn = self.lock();
        Self::prune_candidates_on(&conn, cutoff_ms)
    }

    fn prune_candidates_on(conn: &Connection, cutoff_ms: i64) -> Result<Vec<PruneCandidate>> {
        let mut stmt = conn.prepare(
            "SELECT s.id, s.title, s.project_path, s.worktree_repo, s.worktree_branch, \
                    s.created_at, s.updated_at, s.pinned_at, s.archived_at, s.parent_session_id, s.agent_name, \
                    (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id), \
                    (SELECT COUNT(*) FROM usage_events u WHERE u.session_id = s.id), \
                    EXISTS(SELECT 1 FROM session_todos t WHERE t.session_id = s.id) \
             FROM sessions s \
             WHERE s.parent_session_id IS NULL AND s.archived_at IS NOT NULL AND s.archived_at <= ?1 \
               AND s.pinned_at IS NULL \
             ORDER BY s.archived_at ASC, s.created_at ASC, s.id",
        )?;
        let rows = stmt.query_map(params![cutoff_ms], |row| {
            Ok(PruneCandidate {
                session: row_to_session(row)?,
                message_count: row.get(11)?,
                usage_events: row.get(12)?,
                has_todos: row.get::<_, i64>(13)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Permanently delete every archived session archived at or
    /// before `cutoff_ms` — transcript, task list and recorded
    /// usage cascade with it, so this is the one session operation
    /// archiving was designed to avoid; callers preview with
    /// [`Self::prune_candidates`] and confirm first (the CLI is
    /// dry-run by default). One transaction: candidates are
    /// re-selected inside it and each delete re-checks the
    /// archived/pinned/cutoff condition, so a session unarchived
    /// or pinned by another process after the preview is not
    /// deleted out from under its owner — a mismatch aborts the
    /// whole prune and deletes nothing.
    ///
    /// Worktree-bound sessions are skipped (and reported) unless
    /// `include_worktrees`: deleting the row would orphan the
    /// checkout/branch tracking, and removing the checkout itself
    /// is a separate explicit action that prune never does — even
    /// with `include_worktrees`, only the session row goes; the
    /// checkout and branch stay on disk.
    pub fn prune_archived_before(
        &self,
        cutoff_ms: i64,
        include_worktrees: bool,
    ) -> Result<PruneOutcome> {
        if cutoff_ms < 0 {
            anyhow::bail!("prune cutoff must not be negative");
        }
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let candidates = Self::prune_candidates_on(&tx, cutoff_ms)?;
        let mut outcome = PruneOutcome::default();
        for candidate in candidates {
            if candidate.session.is_worktree_bound() && !include_worktrees {
                outcome.skipped_worktree.push(candidate);
                continue;
            }
            let n = tx.execute(
                "DELETE FROM sessions WHERE id = ?1 \
                 AND archived_at IS NOT NULL AND archived_at <= ?2 \
                 AND pinned_at IS NULL",
                params![candidate.session.id, cutoff_ms],
            )?;
            if n != 1 {
                anyhow::bail!(
                    "session {} changed while pruning (unarchived or pinned?); \
                     nothing was deleted — preview again",
                    candidate.session.id
                );
            }
            // Round 246: child sessions prune with the parent.
            tx.execute(
                "DELETE FROM sessions WHERE parent_session_id = ?1",
                params![candidate.session.id],
            )?;
            outcome.pruned.push(candidate);
        }
        tx.commit()?;
        Ok(outcome)
    }

    /// Read-only overview of the library at `now_ms` (epoch
    /// millis; a parameter so callers and tests share one clock):
    /// counts, stored-payload size, cumulative stale/archived
    /// age buckets, and the largest sessions. The buckets use
    /// exactly the bulk operations' candidate shapes —
    /// `archive-stale` counts active, unpinned sessions inactive
    /// since the cutoff, `prune` counts unpinned sessions
    /// archived since its cutoff — so a bucket number is what
    /// the corresponding dry run would list (worktree-bound
    /// sessions included in the count, and also reported
    /// separately, because the bulk operations skip those by
    /// default). Changes nothing.
    pub fn library_stats(&self, now_ms: i64) -> Result<LibraryStats> {
        if now_ms < 0 {
            anyhow::bail!("stats time must not be negative");
        }
        let conn = self.lock();
        let (
            total,
            active,
            pinned,
            archived,
            worktree_bound,
            child_sessions,
            messages,
            message_payload_bytes,
            usage_events,
            sessions_with_todos,
            empty_sessions,
            oldest_created_at,
            newest_updated_at,
        ) = conn.query_row(
            "SELECT COUNT(*), \
                    COALESCE(SUM(archived_at IS NULL), 0), \
                    COALESCE(SUM(pinned_at IS NOT NULL), 0), \
                    COALESCE(SUM(archived_at IS NOT NULL), 0), \
                    COALESCE(SUM(worktree_repo IS NOT NULL \
                                 OR worktree_branch IS NOT NULL), 0), \
                    (SELECT COUNT(*) FROM sessions WHERE parent_session_id IS NOT NULL), \
                    (SELECT COUNT(*) FROM messages), \
                    COALESCE((SELECT SUM(LENGTH(CAST(payload AS BLOB))) \
                              FROM messages), 0), \
                    (SELECT COUNT(*) FROM usage_events), \
                    (SELECT COUNT(*) FROM session_todos), \
                    COALESCE(SUM(NOT EXISTS(SELECT 1 FROM messages m \
                                            WHERE m.session_id = sessions.id)), 0), \
                    MIN(created_at), MAX(updated_at) \
             FROM sessions WHERE parent_session_id IS NULL",
            [],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, i64>(10)?,
                    row.get::<_, Option<i64>>(11)?,
                    row.get::<_, Option<i64>>(12)?,
                ))
            },
        )?;

        // One bucket query per clock; only the WHERE clause (the
        // candidate shape) differs. `condition` is a fixed
        // literal from this function, never caller input.
        let buckets = |condition: &str| -> Result<Vec<AgeBucket>> {
            let sql = format!(
                "SELECT COUNT(*), \
                        COALESCE(SUM((SELECT COUNT(*) FROM messages m \
                                      WHERE m.session_id = s.id)), 0), \
                        COALESCE(SUM(s.worktree_repo IS NOT NULL \
                                     OR s.worktree_branch IS NOT NULL), 0) \
                 FROM sessions s WHERE {condition} AND s.pinned_at IS NULL"
            );
            let mut out = Vec::new();
            for days in STATS_AGE_DAYS {
                let cutoff = now_ms.saturating_sub(days * 86_400_000);
                let (sessions, bucket_messages, bucket_worktree) =
                    conn.query_row(&sql, params![cutoff], |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, i64>(2)?,
                        ))
                    })?;
                out.push(AgeBucket {
                    days,
                    sessions,
                    messages: bucket_messages,
                    worktree_bound: bucket_worktree,
                });
            }
            Ok(out)
        };
        let stale = buckets(
            "s.parent_session_id IS NULL AND s.archived_at IS NULL AND s.updated_at <= ?1",
        )?;
        let archived_age = buckets(
            "s.parent_session_id IS NULL AND s.archived_at IS NOT NULL AND s.archived_at <= ?1",
        )?;

        let largest = {
            let mut stmt = conn.prepare(
                "SELECT s.id, s.title, s.project_path, s.worktree_repo, s.worktree_branch, \
                        s.created_at, s.updated_at, s.pinned_at, s.archived_at, s.parent_session_id, s.agent_name, \
                        COUNT(m.id), \
                        COALESCE(SUM(LENGTH(CAST(m.payload AS BLOB))), 0) \
                 FROM sessions s LEFT JOIN messages m ON m.session_id = s.id \
                 WHERE s.parent_session_id IS NULL \
                 GROUP BY s.id HAVING COUNT(m.id) > 0 \
                 ORDER BY 13 DESC, 12 DESC, s.title ASC, s.id ASC LIMIT 5",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(SessionSize {
                    session: row_to_session(row)?,
                    message_count: row.get(11)?,
                    payload_bytes: row.get(12)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            out
        };

        Ok(LibraryStats {
            total,
            active,
            pinned,
            archived,
            worktree_bound,
            child_sessions,
            messages,
            message_payload_bytes,
            usage_events,
            sessions_with_todos,
            empty_sessions,
            oldest_created_at,
            newest_updated_at,
            stale,
            archived_age,
            largest,
        })
    }

    /// On-disk shape of the database file: page/freelist
    /// accounting plus the real file and WAL sizes. Read-only —
    /// no checkpoint, no vacuum — so a preview changes nothing.
    /// This is the number `library_stats` deliberately is not:
    /// payload bytes say which sessions are big, this says how
    /// much disk the library actually holds, free pages (where
    /// deleted/pruned content still sits) included.
    pub fn database_size(&self) -> Result<DatabaseSize> {
        let conn = self.lock();
        Self::database_size_on(&conn, self.path.as_deref())
    }

    fn database_size_on(conn: &Connection, path: Option<&Path>) -> Result<DatabaseSize> {
        let pragma = |name: &str| -> Result<i64> {
            Ok(conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))?)
        };
        let page_size = pragma("page_size")?;
        let page_count = pragma("page_count")?;
        let freelist_count = pragma("freelist_count")?;
        let file_len = |candidate: PathBuf| -> Option<i64> {
            std::fs::metadata(candidate)
                .ok()
                .map(|m| m.len().min(i64::MAX as u64) as i64)
        };
        Ok(DatabaseSize {
            page_size,
            page_count,
            freelist_count,
            database_bytes: page_size.saturating_mul(page_count),
            reclaimable_bytes: page_size.saturating_mul(freelist_count),
            file_bytes: path.and_then(|p| file_len(p.to_path_buf())),
            wal_bytes: path.and_then(|p| file_len(PathBuf::from(format!("{}-wal", p.display())))),
        })
    }

    /// Rebuild the database file from live data only
    /// (`VACUUM`, with the WAL checkpointed/truncated on both
    /// sides): free pages are handed back to the filesystem,
    /// and content deleted or pruned earlier — which otherwise
    /// lingers in those free pages and the WAL — is not carried
    /// into the rebuilt file. No session, message, task list or
    /// usage record is deleted; the live counts are checked
    /// across the rebuild. Backups and any other copies of the
    /// old file are untouched, so this is disk/privacy hygiene
    /// for this file, not secure erasure of every copy.
    ///
    /// Refuses up front when the pre-compact integrity check
    /// fails (compacting a corrupt database helps no one — see
    /// `boc doctor` and restore from a backup instead), and
    /// fails plainly when another connection holds the database
    /// (close the desktop app and retry). Needs temporary disk
    /// space of roughly the database size while it rebuilds.
    pub fn compact(&self) -> Result<CompactOutcome> {
        let conn = self.lock();
        // Wait briefly for a passing writer instead of failing
        // instantly; a long-held lock still errors below.
        conn.execute_batch("PRAGMA busy_timeout = 5000;")?;
        let quick_check = |conn: &Connection| -> Result<Vec<String>> {
            let mut stmt = conn.prepare("PRAGMA quick_check")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        };
        let checkpoint = |conn: &Connection| -> Result<()> {
            // (busy, wal_pages, checkpointed_pages): busy means a
            // reader/writer elsewhere prevented the fold.
            let busy: i64 =
                conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
            if busy != 0 {
                anyhow::bail!(
                    "the sessions database is in use by another connection                      (is the desktop app open?) — close it and retry;                      nothing was compacted"
                );
            }
            Ok(())
        };
        let counts = |conn: &Connection| -> Result<(i64, i64)> {
            Ok(conn.query_row(
                "SELECT (SELECT COUNT(*) FROM sessions), \
                        (SELECT COUNT(*) FROM messages)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?)
        };

        let problems = quick_check(&conn)?;
        if problems != ["ok"] {
            anyhow::bail!(
                "integrity check failed before compacting ({}); nothing was                  changed — run `boc doctor`, and restore from a backup if                  it confirms corruption",
                problems.join("; ")
            );
        }
        checkpoint(&conn)?;
        let before = Self::database_size_on(&conn, self.path.as_deref())?;
        let (sessions_before, messages_before) = counts(&conn)?;
        conn.execute_batch("VACUUM;").with_context(|| {
            "compacting the sessions database (if the desktop app is open,              close it and retry)"
        })?;
        checkpoint(&conn)?;
        let after = Self::database_size_on(&conn, self.path.as_deref())?;
        let (sessions, messages) = counts(&conn)?;
        if (sessions, messages) != (sessions_before, messages_before) {
            anyhow::bail!(
                "compact changed live row counts ({sessions_before} sessions /                  {messages_before} messages before, {sessions} / {messages}                  after) — this should not happen; verify with `boc sessions`                  and restore from a backup if anything is missing"
            );
        }
        let integrity_ok = quick_check(&conn)? == ["ok"];
        Ok(CompactOutcome {
            before,
            after,
            sessions,
            messages,
            integrity_ok,
        })
    }

    /// Resolve a full session id or a unique id prefix (at least 4
    /// chars, case-insensitive — the form `boc sessions` listings
    /// invite copying) to the full id. `Ok(None)` when nothing
    /// matches; an ambiguous prefix is an error naming how many
    /// sessions matched, never a guess.
    pub fn resolve_id(&self, id_or_prefix: &str) -> Result<Option<String>> {
        let needle = id_or_prefix.trim();
        if needle.is_empty() {
            anyhow::bail!("session id must not be empty");
        }
        if self.get(needle)?.is_some() {
            return Ok(Some(needle.to_string()));
        }
        if needle.chars().count() < 4 {
            anyhow::bail!(
                "session id prefix {needle:?} is too short — use at least 4 characters \
                 (see `boc sessions`)"
            );
        }
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id FROM sessions \
             WHERE substr(lower(id), 1, ?1) = lower(?2) ORDER BY id LIMIT 3",
        )?;
        let matches: Vec<String> = stmt
            .query_map(params![needle.len() as i64, needle], |r| {
                r.get::<_, String>(0)
            })?
            .collect::<std::result::Result<_, _>>()?;
        match matches.len() {
            0 => Ok(None),
            1 => Ok(Some(matches.into_iter().next().unwrap())),
            n => anyhow::bail!(
                "session id prefix {needle:?} is ambiguous ({n} sessions match) — \
                 use more characters"
            ),
        }
    }

    /// Fork a session: atomically copy it into a new session with a
    /// fresh id, so the conversation can branch — e.g. fork before
    /// an edit/regenerate (which discards the old tail) and keep
    /// both directions. Message payloads are copied verbatim
    /// (tool calls/results and image attachments included), as are
    /// the project path and worktree binding — note a worktree fork
    /// therefore shares the original's checkout, it does not get
    /// its own. A full fork also copies the task list and
    /// the stored session summary (round 271 — it describes
    /// exactly the copied transcript; a truncated fork gets
    /// none, because the summary would describe messages
    /// the branch does not contain); a truncated
    /// fork (`keep_messages` below the stored count, i.e. branch
    /// from an earlier point) starts with an empty task list,
    /// because the list's state at that point is not recorded.
    /// Recorded token usage is deliberately **not** copied: those
    /// calls were spent once, and copying them would double-count
    /// tokens and cost in the usage panel. Undo snapshots are
    /// in-memory per session and do not carry over either.
    ///
    /// `title: None` derives one via [`fork_title`]; an explicit
    /// title is trimmed and must be non-empty. `keep_messages`
    /// above the stored count is an error and creates nothing.
    /// A truncated fork's branch point is also checked here, in
    /// core, so every caller (CLI `--upto`, the desktop shell)
    /// gets the same guard: a boundary that keeps an assistant
    /// tool call but drops its result — or keeps a result whose
    /// call is not in the kept history — is refused and creates
    /// nothing, because the provider would reject that history
    /// mid-turn, after the fork row existed. (Round 73 checked
    /// this only in `boc chat --fork --upto`; `boc sessions fork
    /// --upto` and the shell could still create such a fork.)
    /// A full fork creates no new boundary, so it copies even a
    /// source that is already stranded, verbatim.
    /// Returns `Ok(None)` when the source session does not exist.
    pub fn fork(
        &self,
        id: &str,
        title: Option<&str>,
        keep_messages: Option<usize>,
    ) -> Result<Option<Session>> {
        self.fork_with_archived(id, title, keep_messages, false)
    }

    /// Round 362: [`Self::fork`] with the new branch created
    /// already archived when `archived` is set (OpenCode
    /// `run --archived` beside a fork): the stamp is the
    /// fork moment, written in the same transaction as the
    /// copied transcript, and the source keeps whatever
    /// state it had. `archived: false` is exactly
    /// [`Self::fork`] — a fork never inherits the source's
    /// pin/archive state either way.
    pub fn fork_with_archived(
        &self,
        id: &str,
        title: Option<&str>,
        keep_messages: Option<usize>,
        archived: bool,
    ) -> Result<Option<Session>> {
        let title = match title {
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    anyhow::bail!("fork title must not be empty");
                }
                Some(trimmed.to_string())
            }
            None => None,
        };
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let source = tx
            .query_row(
                "SELECT id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at, pinned_at, archived_at, parent_session_id, agent_name
                 FROM sessions WHERE id = ?1",
                params![id],
                row_to_session,
            )
            .optional()?;
        let Some(source) = source else {
            return Ok(None);
        };
        let total: i64 = tx.query_row(
            "SELECT COUNT(*) FROM messages WHERE session_id = ?1",
            params![id],
            |r| r.get(0),
        )?;
        let keep = match keep_messages {
            Some(keep) if keep as i64 > total => {
                anyhow::bail!(
                    "cannot fork at message {keep}: session {id} has only {total} message(s)"
                );
            }
            Some(keep) => keep as i64,
            None => total,
        };
        if keep < total {
            // Branch-point check (see the doc comment): parse
            // the kept prefix inside the same transaction, so
            // the history checked is the history copied.
            let payloads: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT payload FROM messages
                     WHERE session_id = ?1 ORDER BY id ASC LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![id, keep], |r| r.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let mut kept: Vec<Message> = Vec::with_capacity(payloads.len());
            for (index, payload) in payloads.iter().enumerate() {
                let message: Message = serde_json::from_str(payload).map_err(|_| {
                    anyhow::anyhow!(
                        "cannot fork at message {keep}: stored message {} is \
                         unreadable, so the branch point cannot be checked — \
                         a full fork copies it verbatim",
                        index + 1
                    )
                })?;
                kept.push(message);
            }
            let answered: std::collections::HashSet<&str> = kept
                .iter()
                .filter(|m| m.role == Role::Tool)
                .filter_map(|m| m.tool_call_id.as_deref())
                .collect();
            let called: std::collections::HashSet<&str> = kept
                .iter()
                .flat_map(|m| m.tool_calls.iter().map(|c| c.id.as_str()))
                .collect();
            for (index, message) in kept.iter().enumerate() {
                for call in &message.tool_calls {
                    if !answered.contains(call.id.as_str()) {
                        anyhow::bail!(
                            "cannot fork at message {keep}: message {} carries a \
                             tool call whose result is past the branch point, \
                             which the provider would reject — keep {index} or \
                             fewer messages to branch before it, or keep enough \
                             to include its tool result",
                            index + 1
                        );
                    }
                }
                if message.role == Role::Tool {
                    if let Some(call_id) = message.tool_call_id.as_deref() {
                        if !called.contains(call_id) {
                            anyhow::bail!(
                                "cannot fork at message {keep}: message {} is a \
                                 tool result whose call is not in the kept \
                                 history, which the provider would reject — \
                                 pick a different branch point",
                                index + 1
                            );
                        }
                    }
                }
            }
        }
        let now = now_ms();
        let forked = Session {
            id: uuid::Uuid::new_v4().to_string(),
            title: title.unwrap_or_else(|| fork_title(&source.title)),
            project_path: source.project_path.clone(),
            worktree_repo: source.worktree_repo.clone(),
            worktree_branch: source.worktree_branch.clone(),
            created_at: now,
            updated_at: now,
            // A fork is a new branch: it inherits neither
            // the pin nor the archive state of its source (forking
            // an archived session must not produce an invisible
            // fork). Round 362: it is archived only when the
            // caller explicitly asked for an archived branch.
            pinned_at: None,
            archived_at: archived.then_some(now),
            // Round 246: a fork is top-level even when
            // forking a child — that is how a child
            // transcript becomes continuable.
            parent_session_id: None,
            agent_name: None,
        };
        tx.execute(
            "INSERT INTO sessions (id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at, archived_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                forked.id,
                forked.title,
                forked.project_path,
                forked.worktree_repo,
                forked.worktree_branch,
                forked.created_at,
                forked.updated_at,
                forked.archived_at
            ],
        )?;
        tx.execute(
            "INSERT INTO messages (session_id, payload, created_at)
             SELECT ?1, payload, created_at FROM messages
             WHERE session_id = ?2 ORDER BY id ASC LIMIT ?3",
            params![forked.id, id, keep],
        )?;
        if keep == total {
            tx.execute(
                "INSERT INTO session_todos (session_id, payload, updated_at)
                 SELECT ?1, payload, ?3 FROM session_todos WHERE session_id = ?2",
                params![forked.id, id, now],
            )?;
            // Round 271: full fork only (see doc).
            tx.execute(
                "INSERT INTO session_summaries (session_id, summary, model, message_count, updated_at)
                 SELECT ?1, summary, model, message_count, updated_at
                 FROM session_summaries WHERE session_id = ?2",
                params![forked.id, id],
            )?;
        }
        tx.commit()?;
        Ok(Some(forked))
    }

    /// Append a message to a session; returns the message row id.
    /// Errors if the session does not exist.
    pub fn append_message(&self, session_id: &str, message: &Message) -> Result<i64> {
        let payload = serde_json::to_string(message)?;
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)",
            params![session_id],
            |r| r.get(0),
        )?;
        if !exists {
            anyhow::bail!("no such session: {session_id}");
        }
        tx.execute(
            "INSERT INTO messages (session_id, payload, created_at) VALUES (?1, ?2, ?3)",
            params![session_id, payload, now_ms()],
        )?;
        let row_id = tx.last_insert_rowid();
        tx.execute(TOUCH_SESSION_SQL, params![session_id, now_ms()])?;
        tx.commit()?;
        Ok(row_id)
    }

    /// Atomically replace a session's whole transcript with
    /// `messages` (in the given order; an empty slice clears it).
    /// This is how a compacted transcript is persisted: the summary
    /// message and kept tail overwrite the pre-compaction history, so
    /// the next turn starts from the compacted context instead of
    /// re-compacting (and re-summarizing) the full history every
    /// turn. Other sessions are untouched, and the session's
    /// `updated_at` is bumped. Errors if the session does not exist
    /// (like [`Self::append_message`]); on any error the stored
    /// transcript is left exactly as it was.
    pub fn replace_messages(&self, session_id: &str, messages: &[Message]) -> Result<()> {
        // Serialize before taking the lock / opening the transaction,
        // so an encoding failure cannot half-replace the transcript.
        let payloads: Vec<String> = messages
            .iter()
            .map(serde_json::to_string)
            .collect::<std::result::Result<_, _>>()?;
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)",
            params![session_id],
            |r| r.get(0),
        )?;
        if !exists {
            anyhow::bail!("no such session: {session_id}");
        }
        tx.execute(
            "DELETE FROM messages WHERE session_id = ?1",
            params![session_id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO messages (session_id, payload, created_at) VALUES (?1, ?2, ?3)",
            )?;
            let now = now_ms();
            for payload in &payloads {
                stmt.execute(params![session_id, payload, now])?;
            }
        }
        tx.execute(TOUCH_SESSION_SQL, params![session_id, now_ms()])?;
        tx.commit()?;
        Ok(())
    }

    /// Atomically drop every message from position `keep` onward
    /// (0-based; `keep` >= count drops nothing), returning how
    /// many were removed. This is the storage half of message
    /// edit/regenerate: truncate at the user message being
    /// re-run, then run a fresh turn from there — everything the
    /// old turn produced (assistant text, tool calls/results) is
    /// gone from the stored transcript, so the model never sees
    /// the superseded reply. Errors if the session does not exist.
    pub fn truncate_messages(&self, session_id: &str, keep: usize) -> Result<usize> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)",
            params![session_id],
            |r| r.get(0),
        )?;
        if !exists {
            anyhow::bail!("no such session: {session_id}");
        }
        let removed = tx.execute(
            "DELETE FROM messages WHERE session_id = ?1 AND id NOT IN \
             (SELECT id FROM messages WHERE session_id = ?1 ORDER BY id ASC LIMIT ?2)",
            params![session_id, keep as i64],
        )?;
        tx.execute(TOUCH_SESSION_SQL, params![session_id, now_ms()])?;
        tx.commit()?;
        Ok(removed)
    }

    /// All messages in a session, in append order.
    /// Empty for an unknown session id.
    pub fn list_messages(&self, session_id: &str) -> Result<Vec<Message>> {
        let conn = self.lock();
        let mut stmt =
            conn.prepare("SELECT payload FROM messages WHERE session_id = ?1 ORDER BY id ASC")?;
        let rows = stmt.query_map(params![session_id], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            let payload = row?;
            out.push(
                serde_json::from_str::<Message>(&payload)
                    .context("decoding stored message payload")?,
            );
        }
        Ok(out)
    }

    /// The session's persisted task list, in order. Empty when the
    /// session has none (or does not exist — same contract as
    /// [`Self::list_messages`]).
    pub fn get_todos(&self, session_id: &str) -> Result<Vec<TodoItem>> {
        let conn = self.lock();
        let payload: Option<String> = conn
            .query_row(
                "SELECT payload FROM session_todos WHERE session_id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()?;
        match payload {
            None => Ok(Vec::new()),
            Some(payload) => {
                Ok(serde_json::from_str(&payload).context("decoding stored todo payload")?)
            }
        }
    }

    /// Replace the session's task list wholesale (the `todo_write`
    /// persistence path; the caller passes the already-normalized
    /// list). Errors if the session does not exist, like
    /// [`Self::append_message`] — a todo update for a deleted session
    /// must not resurrect anything.
    pub fn set_todos(&self, session_id: &str, todos: &[TodoItem]) -> Result<()> {
        let payload = serde_json::to_string(todos)?;
        let conn = self.lock();
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)",
            params![session_id],
            |r| r.get(0),
        )?;
        if !exists {
            anyhow::bail!("no such session: {session_id}");
        }
        conn.execute(
            "INSERT INTO session_todos (session_id, payload, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(session_id) DO UPDATE SET
                 payload = excluded.payload,
                 updated_at = excluded.updated_at",
            params![session_id, payload, now_ms()],
        )?;
        Ok(())
    }

    /// Number of messages in a session.
    pub fn message_count(&self, session_id: &str) -> Result<i64> {
        let conn = self.lock();
        let n = conn.query_row(
            "SELECT COUNT(*) FROM messages WHERE session_id = ?1",
            params![session_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    /// Stored message-payload bytes for one session: the message
    /// JSON exactly as stored (image attachments included as
    /// base64), summed in bytes not characters — the same measure
    /// [`Self::library_stats`] reports per session. It is a
    /// comparison between sessions, not the database file size
    /// (indexes, free pages and WAL are not in it). Zero for a
    /// session with no messages (or an unknown id).
    pub fn message_payload_bytes(&self, session_id: &str) -> Result<i64> {
        let conn = self.lock();
        let n = conn.query_row(
            "SELECT COALESCE(SUM(LENGTH(CAST(payload AS BLOB))), 0) \
             FROM messages WHERE session_id = ?1",
            params![session_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    /// Full-text search over session titles, project paths, and
    /// message bodies (including tool-call names/arguments and
    /// tool results; stored system messages are excluded — they
    /// are prompt, not conversation). Query terms are
    /// whitespace-separated and ANDed across the whole session
    /// (each term must appear somewhere in it); `"quoted text"`
    /// is one phrase term. Matching is case-insensitive
    /// substring, not stemming — what you type is what is found.
    ///
    /// Returns one hit per matching message (plus a title hit
    /// when the title/project matches), best sessions first
    /// (title match, then match count, then recency), messages
    /// in transcript order within a session. `limit` caps total
    /// hits (clamped to 1..=200). An empty query returns no hits.
    /// Archived sessions are searched too and flagged on the hit.
    /// Round 274: subagent child sessions are searched too —
    /// their stored prompt/tool calls/report are real
    /// transcript a user may need to find again — but every
    /// child hit carries `parent_session_id`/`parent_title`/
    /// `agent_name` so it is never mistaken for a top-level
    /// session, and children still stay out of the top-level
    /// list. Terms are ANDed within one session only: a term
    /// in the parent and a term in its child do not combine,
    /// and the parent's title is not part of the child's
    /// searchable title text. Stored system messages stay
    /// excluded in children exactly as at top level.
    /// Implemented as a decoded scan: session stores are local
    /// and modest, and scanning the real message shape avoids
    /// JSON-payload false positives an FTS index over payloads
    /// would need careful escaping to prevent.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SessionSearchHit>> {
        let terms = parse_search_terms(query);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let limit = limit.clamp(1, 200);
        let sessions = self.list_all()?;
        let parent_titles: std::collections::HashMap<String, String> = sessions
            .iter()
            .map(|s| (s.id.clone(), s.title.clone()))
            .collect();
        struct Scored {
            title_match: bool,
            matches: usize,
            updated_at: i64,
            hits: Vec<SessionSearchHit>,
        }
        let mut scored: Vec<Scored> = Vec::new();
        for session in sessions {
            let messages = self.list_messages(&session.id)?;
            let title_text = format!(
                "{} {} {} {}",
                session.title,
                session.project_path.as_deref().unwrap_or(""),
                session.worktree_branch.as_deref().unwrap_or(""),
                session.agent_name.as_deref().unwrap_or("")
            )
            .to_ascii_lowercase();
            let mut term_found = vec![false; terms.len()];
            let mut title_matches = 0usize;
            for (i, term) in terms.iter().enumerate() {
                let n = title_text.matches(term.as_str()).count();
                if n > 0 {
                    term_found[i] = true;
                    title_matches += n;
                }
            }
            let mut message_hits: Vec<(usize, SessionSearchHit)> = Vec::new();
            let mut total_matches = title_matches;
            let parent_title = session
                .parent_session_id
                .as_ref()
                .and_then(|id| parent_titles.get(id).cloned());
            for (index, message) in messages.iter().enumerate() {
                if message.role == Role::System {
                    continue;
                }
                let text = message_search_text(message);
                let lower = text.to_ascii_lowercase();
                let mut matches = 0usize;
                for (i, term) in terms.iter().enumerate() {
                    let n = lower.matches(term.as_str()).count();
                    if n > 0 {
                        term_found[i] = true;
                        matches += n;
                    }
                }
                if matches > 0 {
                    total_matches += matches;
                    message_hits.push((
                        index,
                        SessionSearchHit {
                            session_id: session.id.clone(),
                            title: session.title.clone(),
                            project_path: session.project_path.clone(),
                            updated_at: session.updated_at,
                            message_index: Some(index),
                            role: Some(message_role_label(message).to_string()),
                            snippet: search_snippet(&text, &terms),
                            match_count: matches,
                            pinned: session.is_pinned(),
                            archived: session.is_archived(),
                            parent_session_id: session.parent_session_id.clone(),
                            parent_title: parent_title.clone(),
                            agent_name: session.agent_name.clone(),
                        },
                    ));
                }
            }
            if !term_found.iter().all(|found| *found) {
                continue;
            }
            let mut hits = Vec::new();
            if title_matches > 0 {
                hits.push(SessionSearchHit {
                    session_id: session.id.clone(),
                    title: session.title.clone(),
                    project_path: session.project_path.clone(),
                    updated_at: session.updated_at,
                    message_index: None,
                    role: None,
                    snippet: search_snippet(
                        &format!(
                            "{} {} {} {}",
                            session.title,
                            session.project_path.as_deref().unwrap_or(""),
                            session.worktree_branch.as_deref().unwrap_or(""),
                            session.agent_name.as_deref().unwrap_or("")
                        ),
                        &terms,
                    ),
                    match_count: title_matches,
                    pinned: session.is_pinned(),
                    archived: session.is_archived(),
                    parent_session_id: session.parent_session_id.clone(),
                    parent_title: parent_title.clone(),
                    agent_name: session.agent_name.clone(),
                });
            }
            hits.extend(message_hits.into_iter().map(|(_, hit)| hit));
            scored.push(Scored {
                title_match: title_matches > 0,
                matches: total_matches,
                updated_at: session.updated_at,
                hits,
            });
        }
        scored.sort_by(|a, b| {
            b.title_match
                .cmp(&a.title_match)
                .then(b.matches.cmp(&a.matches))
                .then(b.updated_at.cmp(&a.updated_at))
        });
        Ok(scored
            .into_iter()
            .flat_map(|s| s.hits)
            .take(limit)
            .collect())
    }

    /// Round 270: store (or replace) the on-demand
    /// session summary. The text is re-sanitized
    /// here so no caller can store an unbounded or
    /// control-laden summary; an empty one refuses.
    /// Does not bump the session's `updated_at` —
    /// summarizing is organisation, not activity,
    /// like pinning/renaming.
    pub fn set_session_summary(
        &self,
        session_id: &str,
        summary: &str,
        model: Option<&str>,
        message_count: i64,
    ) -> Result<SessionSummary> {
        let Some(summary) = crate::small_model::sanitize_session_summary(summary) else {
            anyhow::bail!("session summary is empty — nothing stored");
        };
        let conn = self.lock();
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)",
            params![session_id],
            |r| r.get(0),
        )?;
        if !exists {
            anyhow::bail!("no such session: {session_id}");
        }
        let stored = SessionSummary {
            summary,
            model: model.map(str::to_string),
            message_count,
            updated_at: now_ms(),
        };
        conn.execute(
            "INSERT INTO session_summaries (session_id, summary, model, message_count, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(session_id) DO UPDATE SET
                 summary = excluded.summary, model = excluded.model,
                 message_count = excluded.message_count, updated_at = excluded.updated_at",
            params![
                session_id,
                stored.summary,
                stored.model,
                stored.message_count,
                stored.updated_at
            ],
        )?;
        Ok(stored)
    }

    /// Round 370: register a minted share (see
    /// `share.rs`). A duplicate share id refuses — ids are
    /// fresh UUIDs, so a collision means a bug, not a retry.
    pub fn register_share(&self, record: &SessionShareRecord) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO session_shares
                 (share_id, session_id, title, created_at, message_count,
                  secrets_redacted, revoked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                record.share_id,
                record.session_id,
                record.title,
                record.created_at,
                record.message_count,
                record.secrets_redacted,
                record.revoked_at
            ],
        )?;
        Ok(())
    }

    fn share_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SessionShareRecord> {
        Ok(SessionShareRecord {
            share_id: r.get(0)?,
            session_id: r.get(1)?,
            title: r.get(2)?,
            created_at: r.get(3)?,
            message_count: r.get(4)?,
            secrets_redacted: r.get(5)?,
            revoked_at: r.get(6)?,
        })
    }

    /// Round 370: one registered share by id, if this
    /// library minted (or otherwise recorded) it.
    pub fn share_record(&self, share_id: &str) -> Result<Option<SessionShareRecord>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT share_id, session_id, title, created_at, message_count,
                    secrets_redacted, revoked_at
             FROM session_shares WHERE share_id = ?1",
        )?;
        let mut rows = stmt.query_map(params![share_id], Self::share_from_row)?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    /// Round 370: every registered share, newest first.
    pub fn list_shares(&self) -> Result<Vec<SessionShareRecord>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT share_id, session_id, title, created_at, message_count,
                    secrets_redacted, revoked_at
             FROM session_shares ORDER BY created_at DESC, share_id",
        )?;
        let rows = stmt.query_map([], Self::share_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Round 370: unshare — stamp `revoked_at` on the active
    /// share(s) named by share id, or on every active share
    /// of the session named by session id. Returns how many
    /// were revoked (0 = unknown or already unshared).
    pub fn revoke_share(&self, id: &str, now_ms: i64) -> Result<usize> {
        let conn = self.lock();
        let by_share = conn.execute(
            "UPDATE session_shares SET revoked_at = ?2
             WHERE share_id = ?1 AND revoked_at IS NULL",
            params![id, now_ms],
        )?;
        if by_share > 0 {
            return Ok(by_share);
        }
        Ok(conn.execute(
            "UPDATE session_shares SET revoked_at = ?2
             WHERE session_id = ?1 AND revoked_at IS NULL",
            params![id, now_ms],
        )?)
    }

    /// Round 270: the stored session summary, if
    /// one was ever generated. Read-only; no model
    /// is contacted to show it.
    pub fn session_summary(&self, session_id: &str) -> Result<Option<SessionSummary>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT summary, model, message_count, updated_at
             FROM session_summaries WHERE session_id = ?1",
        )?;
        let mut rows = stmt.query_map(params![session_id], |r| {
            Ok(SessionSummary {
                summary: r.get(0)?,
                model: r.get(1)?,
                message_count: r.get(2)?,
                updated_at: r.get(3)?,
            })
        })?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    /// Round 271: restore a summary carried by an
    /// export/backup, preserving its original
    /// provenance and generation timestamp (unlike
    /// [`Self::set_session_summary`], which stamps
    /// now). Same sanitization/validation: empty
    /// text, negative counts/timestamps refuse;
    /// the model label is control-stripped and
    /// capped. Does not bump `updated_at`.
    pub fn restore_session_summary(
        &self,
        session_id: &str,
        summary: &SessionSummary,
    ) -> Result<SessionSummary> {
        let Some(text) = crate::small_model::sanitize_session_summary(&summary.summary) else {
            anyhow::bail!("session summary is empty — nothing stored");
        };
        if summary.message_count < 0 || summary.updated_at < 0 {
            anyhow::bail!("session summary provenance is out of range — nothing stored");
        }
        let conn = self.lock();
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)",
            params![session_id],
            |r| r.get(0),
        )?;
        if !exists {
            anyhow::bail!("no such session: {session_id}");
        }
        let stored = SessionSummary {
            summary: text,
            model: summary
                .model
                .as_deref()
                .map(|m| {
                    m.chars()
                        .filter(|c| !c.is_control())
                        .take(512)
                        .collect::<String>()
                        .trim()
                        .to_string()
                })
                .filter(|m| !m.is_empty()),
            message_count: summary.message_count,
            updated_at: summary.updated_at,
        };
        conn.execute(
            "INSERT INTO session_summaries (session_id, summary, model, message_count, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(session_id) DO UPDATE SET
                 summary = excluded.summary, model = excluded.model,
                 message_count = excluded.message_count, updated_at = excluded.updated_at",
            params![
                session_id,
                stored.summary,
                stored.model,
                stored.message_count,
                stored.updated_at
            ],
        )?;
        Ok(stored)
    }

    /// Record one provider step's reported usage against a
    /// session. `cost_usd` is the estimate at record time, or
    /// `None` when pricing was unknown (see [`crate::usage`]).
    /// Errors if the session does not exist.
    pub fn record_usage(
        &self,
        session_id: &str,
        preset: &str,
        model: &str,
        usage: Usage,
        cost_usd: Option<f64>,
    ) -> Result<UsageRecord> {
        self.record_usage_kind(session_id, "turn", preset, model, usage, cost_usd)
    }

    /// Round 272: [`SessionStore::record_usage`] with
    /// the call kind (`turn` / `title` / `compaction`
    /// / `summary`), so a system-agent job's spend is
    /// recorded against the session it served and
    /// stays distinguishable from turn steps. An
    /// unknown kind is refused by name (the value is
    /// a label this app chose, never user text).
    pub fn record_usage_kind(
        &self,
        session_id: &str,
        kind: &str,
        preset: &str,
        model: &str,
        usage: Usage,
        cost_usd: Option<f64>,
    ) -> Result<UsageRecord> {
        self.record_usage_attributed(session_id, kind, None, preset, model, usage, cost_usd)
    }

    /// Round 275: [`SessionStore::record_usage_kind`]
    /// with child attribution for a `subagent` step.
    /// The parent (`session_id`) stays the accounting
    /// owner; `child_session_id` names the stored
    /// child session that ran the step so its scope
    /// can show the subset, counted once in library
    /// totals (see [`crate::usage`]). Attribution is
    /// validated, never guessed: only kind
    /// `subagent` may carry it, and the child must
    /// exist as a child of `session_id` — anything
    /// else is refused and nothing is recorded, so a
    /// caller that still wants the spend on the
    /// parent retries unattributed and says so.
    #[allow(clippy::too_many_arguments)]
    pub fn record_usage_attributed(
        &self,
        session_id: &str,
        kind: &str,
        child_session_id: Option<&str>,
        preset: &str,
        model: &str,
        usage: Usage,
        cost_usd: Option<f64>,
    ) -> Result<UsageRecord> {
        if !crate::usage::valid_usage_kind(kind) {
            anyhow::bail!(
                "unknown usage kind {kind:?} — expected turn, subagent, title, compaction or summary"
            );
        }
        if child_session_id.is_some() && kind != "subagent" {
            anyhow::bail!(
                "child-session attribution is only for subagent usage, not kind {kind:?}"
            );
        }
        let conn = self.lock();
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)",
            params![session_id],
            |r| r.get(0),
        )?;
        if !exists {
            anyhow::bail!("no such session: {session_id}");
        }
        if let Some(child_id) = child_session_id {
            let parent: Option<Option<String>> = conn
                .query_row(
                    "SELECT parent_session_id FROM sessions WHERE id = ?1",
                    params![child_id],
                    |r| r.get(0),
                )
                .optional()?;
            match parent {
                None => anyhow::bail!("no such child session: {child_id}"),
                Some(Some(parent_id)) if parent_id == session_id => {}
                Some(_) => anyhow::bail!(
                    "session {child_id} is not a subagent child of {session_id} —                      usage attribution refused"
                ),
            }
        }
        let created_at = now_ms();
        conn.execute(
            "INSERT INTO usage_events
                 (session_id, kind, child_session_id, preset, model, prompt_tokens,
                  completion_tokens, total_tokens, cached_tokens, cache_write_tokens,
                  reasoning_tokens, cost_usd, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                session_id,
                kind,
                child_session_id,
                preset,
                model,
                usage.prompt_tokens.map(|v| v as i64),
                usage.completion_tokens.map(|v| v as i64),
                usage.total_tokens.map(|v| v as i64),
                usage.cached_tokens.map(|v| v as i64),
                usage.cache_write_tokens.map(|v| v as i64),
                usage.reasoning_tokens.map(|v| v as i64),
                cost_usd,
                created_at
            ],
        )?;
        Ok(UsageRecord {
            id: conn.last_insert_rowid(),
            session_id: session_id.to_string(),
            kind: kind.to_string(),
            child_session_id: child_session_id.map(str::to_string),
            preset: preset.to_string(),
            model: model.to_string(),
            prompt_tokens: usage.prompt_tokens,
            completion_tokens: usage.completion_tokens,
            total_tokens: usage.total_tokens,
            cached_tokens: usage.cached_tokens,
            cache_write_tokens: usage.cache_write_tokens,
            reasoning_tokens: usage.reasoning_tokens,
            cost_usd,
            created_at,
        })
    }

    /// Record one tool outcome (round 286, behind
    /// `boc stats --tools`): the tool's name and
    /// ok/error only — arguments, outputs, paths
    /// and error text are never stored here (see
    /// [`crate::usage::ToolOutcomeRecord`]). The
    /// name passes [`recorded_tool_name`], so a
    /// model-invented name outside the built-in/MCP
    /// label shape counts under the sentinel, never
    /// verbatim. `session_id` is the accounting
    /// owner (the parent for a child's tools);
    /// `child_session_id` attribution is validated
    /// exactly like usage attribution — the child
    /// must exist as a child of the owner, else
    /// nothing is recorded and the caller retries
    /// unattributed and says so. Errors if the
    /// owning session does not exist; deleting it
    /// cascades the rows away with its usage.
    pub fn record_tool_outcome(
        &self,
        session_id: &str,
        child_session_id: Option<&str>,
        tool: &str,
        is_error: bool,
    ) -> Result<ToolOutcomeRecord> {
        let tool = recorded_tool_name(tool);
        let conn = self.lock();
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)",
            params![session_id],
            |r| r.get(0),
        )?;
        if !exists {
            anyhow::bail!("no such session: {session_id}");
        }
        if let Some(child_id) = child_session_id {
            let parent: Option<Option<String>> = conn
                .query_row(
                    "SELECT parent_session_id FROM sessions WHERE id = ?1",
                    params![child_id],
                    |r| r.get(0),
                )
                .optional()?;
            match parent {
                None => anyhow::bail!("no such child session: {child_id}"),
                Some(Some(parent_id)) if parent_id == session_id => {}
                Some(_) => anyhow::bail!(
                    "session {child_id} is not a subagent child of {session_id} — \
                     tool-outcome attribution refused"
                ),
            }
        }
        let created_at = now_ms();
        conn.execute(
            "INSERT INTO tool_events
                 (session_id, child_session_id, tool, is_error, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![session_id, child_session_id, tool, is_error, created_at],
        )?;
        Ok(ToolOutcomeRecord {
            id: conn.last_insert_rowid(),
            session_id: session_id.to_string(),
            child_session_id: child_session_id.map(str::to_string),
            tool: tool.to_string(),
            is_error,
            created_at,
        })
    }

    /// Recorded tool outcomes, oldest first, every
    /// session's exactly once (round 286; the stats
    /// slice scopes them by owner/window in
    /// [`summarize_tool_stats`]).
    pub fn list_tool_outcomes(&self) -> Result<Vec<ToolOutcomeRecord>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, child_session_id, tool, is_error, created_at
             FROM tool_events ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ToolOutcomeRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                child_session_id: row.get(2)?,
                tool: row.get(3)?,
                is_error: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Tool outcomes owned by one session (round
    /// 286; a parent's count includes its children's
    /// attributed rows, counted once). Used where a
    /// deletion preview must name what would cascade
    /// away beside recorded usage.
    pub fn tool_outcome_count(&self, session_id: &str) -> Result<usize> {
        let conn = self.lock();
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tool_events WHERE session_id = ?1",
            params![session_id],
            |r| r.get(0),
        )?;
        Ok(n.max(0) as usize)
    }

    /// Recorded usage, oldest first; one session's when
    /// `session_id` is given, otherwise every session's.
    /// Round 275: a scoped list is the records the
    /// session owns plus (for a child) the records
    /// attributed to it — the same scope
    /// [`crate::usage::summarize`] totals, so the two
    /// never disagree. Unscoped lists every record
    /// exactly once.
    pub fn list_usage(&self, session_id: Option<&str>) -> Result<Vec<UsageRecord>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, COALESCE(kind, 'turn'), child_session_id, preset,
                    model, prompt_tokens, completion_tokens, total_tokens, cost_usd,
                    created_at, cached_tokens, cache_write_tokens, reasoning_tokens
             FROM usage_events
             WHERE (?1 IS NULL OR session_id = ?1 OR child_session_id = ?1)
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            Ok(UsageRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                kind: row.get(2)?,
                child_session_id: row.get(3)?,
                preset: row.get(4)?,
                model: row.get(5)?,
                prompt_tokens: row.get::<_, Option<i64>>(6)?.map(|v| v as u64),
                completion_tokens: row.get::<_, Option<i64>>(7)?.map(|v| v as u64),
                total_tokens: row.get::<_, Option<i64>>(8)?.map(|v| v as u64),
                cost_usd: row.get(9)?,
                created_at: row.get(10)?,
                cached_tokens: row.get::<_, Option<i64>>(11)?.map(|v| v as u64),
                cache_write_tokens: row.get::<_, Option<i64>>(12)?.map(|v| v as u64),
                reasoning_tokens: row.get::<_, Option<i64>>(13)?.map(|v| v as u64),
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Aggregated usage for the panel: all-time totals, the
    /// given session's totals, per-model breakdown, recent calls.
    pub fn usage_summary(
        &self,
        session_id: Option<&str>,
        recent_limit: usize,
    ) -> Result<UsageSummary> {
        Ok(summarize(&self.list_usage(None)?, session_id, recent_limit))
    }

    /// Windowed/project-scoped usage statistics
    /// (round 284, behind `boc stats`): records inside
    /// the inclusive `[start_ms, end_ms]` window (open
    /// when `None`), optionally only those owned by a
    /// session bound to `project`. A session matches
    /// the project when its `project_path` or its
    /// worktree's main repo (`worktree_repo`) is that
    /// directory, so `--project <main repo>` includes
    /// its worktree sessions and `--project <worktree>`
    /// includes just that checkout's. Child steps are
    /// owned by the parent session, so they count once
    /// under the parent's project. Sessions with no
    /// project binding never match a project filter.
    pub fn usage_stats(
        &self,
        start_ms: Option<i64>,
        end_ms: Option<i64>,
        project: Option<&Path>,
    ) -> Result<UsageStats> {
        let owners = match project {
            None => None,
            Some(project) => {
                let wanted = normalize_project_path(project);
                let mut ids = std::collections::BTreeSet::new();
                for session in self.list_all()? {
                    let bound = [
                        session.project_path.as_deref(),
                        session.worktree_repo.as_deref(),
                    ];
                    if bound
                        .into_iter()
                        .flatten()
                        .any(|path| normalize_project_path(Path::new(path)) == wanted)
                    {
                        ids.insert(session.id);
                    }
                }
                Some(ids)
            }
        };
        let mut stats = summarize_stats(&self.list_usage(None)?, owners.as_ref(), start_ms, end_ms);
        // Round 286: tool outcomes slice by the same
        // window/owner set, so `--tools` and the
        // desktop tool table describe the same scope
        // as the usage rows beside them.
        stats.by_tool = summarize_tool_stats(
            &self.list_tool_outcomes()?,
            owners.as_ref(),
            start_ms,
            end_ms,
        );
        Ok(stats)
    }
}

/// Normalise a project path for equality (round 284):
/// canonicalised when it exists (symlinks resolved),
/// otherwise made absolute against the current
/// directory with `.`/`..` resolved lexically, so a
/// deleted project's stored path still matches the
/// same spelling typed again. No filesystem writes.
fn normalize_project_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return canonical;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// One session-search result: a title/project match
/// (`message_index: None`) or one matching message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionSearchHit {
    pub session_id: String,
    pub title: String,
    pub project_path: Option<String>,
    /// Session last-updated, unix epoch milliseconds.
    pub updated_at: i64,
    /// Transcript index of the matching message; `None` for a
    /// title/project-path match.
    pub message_index: Option<usize>,
    /// `user` / `assistant` / `tool` / `summary`; `None` for a
    /// title match.
    pub role: Option<String>,
    /// Whitespace-collapsed excerpt around the first match.
    pub snippet: String,
    /// Occurrences of the query terms in this hit.
    pub match_count: usize,
    /// The session is pinned (listed first in the sidebar).
    #[serde(default)]
    pub pinned: bool,
    /// The session is archived. Search still finds it — archiving
    /// is organisation, not deletion — but the hit says so, so
    /// opening it is not a surprise.
    #[serde(default)]
    pub archived: bool,
    /// Round 274: parent session id when this hit is in a
    /// subagent child session, `None` at top level. Older
    /// payloads without the field read as top-level.
    #[serde(default)]
    pub parent_session_id: Option<String>,
    /// Round 274: the parent session's title at search
    /// time, for labelling a child hit; `None` at top
    /// level (or if the parent row is somehow gone).
    #[serde(default)]
    pub parent_title: Option<String>,
    /// Round 274: subagent name that ran the child
    /// session (`explore`/`scout`/custom…), `None` at
    /// top level.
    #[serde(default)]
    pub agent_name: Option<String>,
}

impl SessionSearchHit {
    /// This hit is in a subagent child session (round 274).
    pub fn is_child(&self) -> bool {
        self.parent_session_id.is_some()
    }
}

/// Split a search query into lowercase terms; `"quoted phrases"`
/// stay together. Empty terms are dropped.
pub fn parse_search_terms(query: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in query.chars() {
        match ch {
            '"' => {
                if quoted && !current.trim().is_empty() {
                    terms.push(current.trim().to_ascii_lowercase());
                    current.clear();
                }
                quoted = !quoted;
            }
            c if c.is_whitespace() && !quoted => {
                if !current.trim().is_empty() {
                    terms.push(current.trim().to_ascii_lowercase());
                    current.clear();
                }
            }
            c => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        terms.push(current.trim().to_ascii_lowercase());
    }
    terms
}

fn message_role_label(message: &Message) -> &'static str {
    if is_compaction_summary(message) {
        return "summary";
    }
    match message.role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    }
}

/// Text a message is searched by: its content plus tool-call
/// names and arguments (so searching a file path or command
/// finds the call that touched it).
fn message_search_text(message: &Message) -> String {
    let mut text = message.content.clone();
    for call in &message.tool_calls {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&call.name);
        text.push(' ');
        text.push_str(&call.arguments.to_string());
    }
    text
}

/// Excerpt of `text` around the earliest term occurrence,
/// whitespace-collapsed, char-safe, ellipsized.
fn search_snippet(text: &str, terms: &[String]) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = collapsed.to_ascii_lowercase();
    let mut first: Option<(usize, usize)> = None; // (byte index, term byte len)
    for term in terms {
        if let Some(pos) = lower.find(term.as_str()) {
            if first.is_none_or(|(best, _)| pos < best) {
                first = Some((pos, term.len()));
            }
        }
    }
    let Some((pos, term_len)) = first else {
        return collapsed.chars().take(160).collect();
    };
    // Window in chars around the match (byte pos -> char pos).
    let chars: Vec<char> = collapsed.chars().collect();
    let match_char = collapsed[..pos].chars().count();
    let match_end = match_char + collapsed[pos..pos + term_len].chars().count();
    let start = match_char.saturating_sub(60);
    let end = (match_end + 80).min(chars.len());
    let mut snippet: String = chars[start..end].iter().collect();
    if start > 0 {
        snippet = format!("\u{2026}{snippet}");
    }
    if end < chars.len() {
        snippet.push('\u{2026}');
    }
    snippet
}

/// Whether `message` is a persisted compaction summary (a `user`
/// message carrying [`SUMMARY_HEADER`]). Summaries are context, not
/// something the user said, so they are never edit/regenerate
/// targets.
pub fn is_compaction_summary(message: &Message) -> bool {
    message.role == Role::User && message.content.starts_with(SUMMARY_HEADER)
}

/// Default title for a forked session: `"<title> (fork)"`, then
/// `"<title> (fork 2)"`, `"<title> (fork 3)"`, … when forking a
/// fork, so repeated forks stay distinguishable in the sidebar.
pub fn fork_title(title: &str) -> String {
    let title = title.trim();
    if let Some(base) = title.strip_suffix(" (fork)") {
        return format!("{base} (fork 2)");
    }
    if let Some(open) = title.rfind(" (fork ") {
        if let Some(number) = title[open + " (fork ".len()..].strip_suffix(')') {
            if let Ok(n) = number.parse::<u64>() {
                return format!("{} (fork {})", &title[..open], n + 1);
            }
        }
    }
    format!("{title} (fork)")
}

/// Index of the most recent real user message, if any — the
/// regenerate target. Compaction summaries do not count.
pub fn last_user_message_index(messages: &[Message]) -> Option<usize> {
    messages
        .iter()
        .rposition(|m| m.role == Role::User && !is_compaction_summary(m))
}

/// Indices of the real user messages (compaction summaries
/// excluded), in order. UIs address edit targets by *ordinal*
/// among user messages — stable across system/tool rows — and the
/// shell maps ordinal → transcript index through this, verifying
/// the expected content so a transcript changed by compaction
/// cannot make an edit land on the wrong message.
pub fn user_message_indices(messages: &[Message]) -> Vec<usize> {
    messages
        .iter()
        .enumerate()
        .filter(|(_, m)| m.role == Role::User && !is_compaction_summary(m))
        .map(|(i, _)| i)
        .collect()
}

/// Transcript index of the `ordinal`-th real user message.
pub fn nth_user_message_index(messages: &[Message], ordinal: usize) -> Option<usize> {
    user_message_indices(messages).get(ordinal).copied()
}

/// Validate an edit/regenerate target and split the transcript
/// there: returns `(history_before, user_text, images)` — everything
/// before the user message at `index`, that message's text, and its
/// image attachments (edit/regenerate re-send the same images; the
/// editor only changes text).
/// The caller truncates the store to `index` (see
/// [`SessionStore::truncate_messages`]) and runs a fresh turn with
/// `user_text` (or an edited replacement) on top of
/// `history_before`. Errors when `index` is out of range, not a
/// user message, or a compaction summary.
pub fn prepare_rerun(
    messages: &[Message],
    index: usize,
) -> Result<(Vec<Message>, String, Vec<ImageAttachment>)> {
    let message = messages
        .get(index)
        .ok_or_else(|| anyhow::anyhow!("message index {index} out of range"))?;
    if message.role != Role::User {
        anyhow::bail!("message {index} is not a user message");
    }
    if is_compaction_summary(message) {
        anyhow::bail!("message {index} is a compaction summary, not a user message");
    }
    Ok((
        messages[..index].to_vec(),
        message.content.clone(),
        message.images.clone(),
    ))
}

fn row_to_session(row: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get(0)?,
        title: row.get(1)?,
        project_path: row.get(2)?,
        worktree_repo: row.get(3)?,
        worktree_branch: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
        pinned_at: row.get(7)?,
        archived_at: row.get(8)?,
        parent_session_id: row.get(9)?,
        agent_name: row.get(10)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::todos::{TodoPriority, TodoStatus};
    use crate::types::{Role, ToolCall};
    use std::path::PathBuf;

    fn temp_db() -> PathBuf {
        std::env::temp_dir().join(format!("boc-sessions-test-{}.db", uuid::Uuid::new_v4()))
    }

    fn cleanup(path: &Path) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }

    #[test]
    fn create_list_get_rename_set_project_path_delete() {
        let store = SessionStore::open_in_memory().unwrap();
        let a = store.create("first", Some("/tmp/proj")).unwrap();
        let b = store.create("second", None).unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(store.get(&a.id).unwrap().unwrap().title, "first");
        assert_eq!(
            store.get(&a.id).unwrap().unwrap().project_path.as_deref(),
            Some("/tmp/proj")
        );
        assert!(store.get("nope").unwrap().is_none());
        assert_eq!(store.list().unwrap().len(), 2);

        assert!(store.rename(&a.id, "renamed").unwrap());
        assert_eq!(store.get(&a.id).unwrap().unwrap().title, "renamed");
        assert!(!store.rename("nope", "x").unwrap());

        // Retargeting an existing session (folder picker) sticks,
        // clearing works, and a missing id is a plain `false`.
        assert!(store.set_project_path(&b.id, Some("/tmp/other")).unwrap());
        assert_eq!(
            store.get(&b.id).unwrap().unwrap().project_path.as_deref(),
            Some("/tmp/other")
        );
        assert!(store.set_project_path(&b.id, None).unwrap());
        assert_eq!(store.get(&b.id).unwrap().unwrap().project_path, None);
        assert!(!store.set_project_path("nope", Some("/tmp/other")).unwrap());

        assert!(store.delete(&a.id).unwrap());
        assert!(!store.delete(&a.id).unwrap());
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[test]
    fn rapid_appends_keep_strict_recency_order() {
        // Same-millisecond appends must not tie on updated_at:
        // recency (list order, --continue) follows append order.
        let store = SessionStore::open_in_memory().unwrap();
        let a = store.create("a", None).unwrap();
        let b = store.create("b", None).unwrap();
        let mut last = 0;
        for i in 0..20 {
            let id = if i % 2 == 0 { &a.id } else { &b.id };
            store.append_message(id, &Message::user("x")).unwrap();
            let updated = store.get(id).unwrap().unwrap().updated_at;
            assert!(updated > last, "append {i}: {updated} <= {last}");
            last = updated;
            // The just-touched session is the most recent.
            assert_eq!(store.list().unwrap()[0].id, *id);
        }
    }

    #[test]
    fn list_with_message_counts_orders_and_counts_empty() {
        let store = SessionStore::open_in_memory().unwrap();
        assert!(store.list_with_message_counts().unwrap().is_empty());
        let active = store.create("active", None).unwrap();
        let pinned = store.create("pinned", None).unwrap();
        let archived = store.create("archived", None).unwrap();
        let empty = store.create("empty", None).unwrap();
        store
            .append_message(&active.id, &Message::user("hi"))
            .unwrap();
        store
            .append_message(&active.id, &Message::assistant("hello"))
            .unwrap();
        store
            .append_message(&pinned.id, &Message::user("keep"))
            .unwrap();
        store
            .append_message(&archived.id, &Message::user("old"))
            .unwrap();
        store.set_pinned(&pinned.id, true).unwrap();
        store.set_archived(&archived.id, true).unwrap();
        let entries = store.list_with_message_counts().unwrap();
        // Same order as list(): pinned, active (recent first),
        // archived last; empty sessions count 0, never vanish.
        let ids: Vec<_> = entries.iter().map(|e| e.session.id.as_str()).collect();
        let listed: Vec<_> = store.list().unwrap().iter().map(|s| s.id.clone()).collect();
        assert_eq!(ids, listed.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        assert_eq!(entries[0].session.id, pinned.id);
        assert_eq!(entries.last().unwrap().session.id, archived.id);
        let count = |id: &str| {
            entries
                .iter()
                .find(|e| e.session.id == id)
                .unwrap()
                .message_count
        };
        assert_eq!(count(&active.id), 2);
        assert_eq!(count(&pinned.id), 1);
        assert_eq!(count(&archived.id), 1);
        assert_eq!(count(&empty.id), 0);
        // Read-only: listing again changes nothing.
        assert_eq!(store.list_with_message_counts().unwrap(), entries);
    }

    #[test]
    fn rename_trims_validates_and_does_not_bump_updated_at() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("old title", None).unwrap();
        // Backdate activity: renaming must not look like activity
        // (list order + archive-stale clock read updated_at).
        store
            .lock()
            .execute(
                "UPDATE sessions SET created_at = 1000, updated_at = 2000 WHERE id = ?1",
                params![s.id],
            )
            .unwrap();
        assert!(store.rename(&s.id, "  new title  ").unwrap());
        let renamed = store.get(&s.id).unwrap().unwrap();
        assert_eq!(renamed.title, "new title");
        assert_eq!(renamed.updated_at, 2000, "rename is not activity");
        // Empty / over-long titles are errors, title unchanged.
        assert!(store.rename(&s.id, "   ").is_err());
        assert!(store.rename(&s.id, "two\nlines").is_err());
        let long = "x".repeat(MAX_SESSION_TITLE_CHARS + 1);
        let err = store.rename(&s.id, &long).unwrap_err().to_string();
        assert!(err.contains("limit is 200"), "{err}");
        assert_eq!(store.get(&s.id).unwrap().unwrap().title, "new title");
        // Exactly at the cap is fine; unknown id is a plain false
        // (after validation, so a bad title still errors first).
        assert!(store.rename(&s.id, &"y".repeat(200)).unwrap());
        assert!(!store.rename("nope", "fine").unwrap());
        assert!(store.rename("nope", " ").is_err());
    }

    #[test]
    fn detail_aggregates_counts_and_unknown_cost() {
        let store = SessionStore::open_in_memory().unwrap();
        assert!(store.detail("nope").unwrap().is_none());
        let s = store
            .create_worktree_session("bound", "/tmp/wt", "/tmp/repo", "boc/x")
            .unwrap();
        store
            .append_message(&s.id, &Message::system("ctx"))
            .unwrap();
        store.append_message(&s.id, &Message::user("hi")).unwrap();
        store
            .append_message(&s.id, &Message::assistant("hello"))
            .unwrap();
        store
            .set_todos(
                &s.id,
                &[
                    TodoItem::new("a", TodoStatus::Completed),
                    TodoItem::new("b", TodoStatus::InProgress),
                    TodoItem::new("c", TodoStatus::Pending),
                    TodoItem::new("d", TodoStatus::Cancelled),
                ],
            )
            .unwrap();
        let usage = |p, c, t| Usage {
            prompt_tokens: Some(p),
            completion_tokens: Some(c),
            total_tokens: Some(t),
            ..Default::default()
        };
        store
            .record_usage(&s.id, "inferway", "qwen", usage(100, 50, 150), Some(0.0))
            .unwrap();
        store
            .record_usage(&s.id, "zen", "mystery", usage(10, 5, 15), None)
            .unwrap();
        let before = store.list().unwrap();
        let d = store.detail(&s.id).unwrap().unwrap();
        assert_eq!(d.session.id, s.id);
        assert!(d.session.is_worktree_bound());
        assert_eq!(d.message_count, 3);
        assert_eq!(d.system_message_count, 1);
        assert_eq!(d.payload_bytes, store.message_payload_bytes(&s.id).unwrap());
        assert!(d.payload_bytes > 0);
        assert_eq!(
            (
                d.todos_total,
                d.todos_pending,
                d.todos_in_progress,
                d.todos_completed,
                d.todos_cancelled
            ),
            (4, 1, 1, 1, 1)
        );
        assert_eq!(d.usage_events, 2);
        assert_eq!(
            (d.prompt_tokens, d.completion_tokens, d.total_tokens),
            (110, 55, 165)
        );
        assert_eq!(d.cost_usd, Some(0.0));
        assert_eq!(d.usage_events_without_cost, 1);
        // Read-only: nothing moved.
        assert_eq!(store.list().unwrap(), before);
        // A session with no priced records reports cost unknown,
        // never a fabricated $0.
        let bare = store.create("bare", None).unwrap();
        let d = store.detail(&bare.id).unwrap().unwrap();
        assert_eq!((d.message_count, d.todos_total, d.usage_events), (0, 0, 0));
        assert_eq!(d.cost_usd, None);
        assert_eq!(d.usage_events_without_cost, 0);
    }

    #[test]
    fn delete_returning_detail_reports_what_cascaded() {
        let store = SessionStore::open_in_memory().unwrap();
        // Unknown id: None, and nothing is deleted.
        let keep = store.create("keep", None).unwrap();
        store
            .append_message(&keep.id, &Message::user("stay"))
            .unwrap();
        assert!(store.delete_returning_detail("nope").unwrap().is_none());
        assert_eq!(store.list().unwrap().len(), 1);

        let s = store
            .create_worktree_session("doomed", "/tmp/wt", "/tmp/repo", "boc/doomed")
            .unwrap();
        store.set_pinned(&s.id, true).unwrap();
        store
            .append_message(&s.id, &Message::system("ctx"))
            .unwrap();
        store
            .append_message(&s.id, &Message::user("unique-delete-marker"))
            .unwrap();
        store
            .set_todos(&s.id, &[TodoItem::new("a", TodoStatus::Pending)])
            .unwrap();
        store
            .record_usage(
                &s.id,
                "inferway",
                "qwen",
                Usage {
                    prompt_tokens: Some(10),
                    completion_tokens: Some(5),
                    total_tokens: Some(15),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        let expected = store.detail(&s.id).unwrap().unwrap();
        let deleted = store.delete_returning_detail(&s.id).unwrap().unwrap();
        // The report is exactly the pre-delete detail: pinned,
        // worktree-bound, counts and unpriced usage included.
        assert_eq!(deleted, expected);
        assert!(deleted.session.is_pinned());
        assert!(deleted.session.is_worktree_bound());
        assert_eq!(
            (deleted.message_count, deleted.system_message_count),
            (2, 1)
        );
        assert_eq!(deleted.todos_total, 1);
        assert_eq!(deleted.usage_events, 1);
        assert_eq!(deleted.cost_usd, None);
        // Row and everything cascading from it are gone; the
        // other session and its search hits are untouched.
        assert!(store.get(&s.id).unwrap().is_none());
        assert!(store.list_messages(&s.id).unwrap().is_empty());
        assert!(store.get_todos(&s.id).unwrap().is_empty());
        assert!(store.list_usage(Some(&s.id)).unwrap().is_empty());
        assert!(store.search("unique-delete-marker", 10).unwrap().is_empty());
        assert_eq!(store.list().unwrap().len(), 1);
        assert_eq!(store.message_count(&keep.id).unwrap(), 1);
        // Deleting again is a plain None, not an error.
        assert!(store.delete_returning_detail(&s.id).unwrap().is_none());
    }

    #[test]
    fn delete_returning_detail_bare_session() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("bare", None).unwrap();
        let deleted = store.delete_returning_detail(&s.id).unwrap().unwrap();
        assert_eq!(
            (
                deleted.message_count,
                deleted.todos_total,
                deleted.usage_events,
                deleted.payload_bytes
            ),
            (0, 0, 0, 0)
        );
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn messages_round_trip_in_order() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("chat", None).unwrap();
        store
            .append_message(&s.id, &Message::system("be nice"))
            .unwrap();
        store.append_message(&s.id, &Message::user("hi")).unwrap();
        let mut assistant = Message::assistant("");
        assistant.tool_calls.push(ToolCall {
            id: "call_1".into(),
            name: "read".into(),
            arguments: serde_json::json!({"path": "a.txt"}),
        });
        store.append_message(&s.id, &assistant).unwrap();
        store
            .append_message(&s.id, &Message::tool("call_1", "file body"))
            .unwrap();

        let msgs = store.list_messages(&s.id).unwrap();
        assert_eq!(msgs.len(), 4);
        assert_eq!(msgs[0].role, Role::System);
        assert_eq!(msgs[1].content, "hi");
        assert_eq!(msgs[2].tool_calls[0].name, "read");
        assert_eq!(msgs[2].tool_calls[0].arguments["path"], "a.txt");
        assert_eq!(msgs[3].tool_call_id.as_deref(), Some("call_1"));
        assert_eq!(store.message_count(&s.id).unwrap(), 4);
    }

    #[test]
    fn append_to_missing_session_errors() {
        let store = SessionStore::open_in_memory().unwrap();
        assert!(store
            .append_message("missing", &Message::user("hi"))
            .is_err());
        assert!(store.list_messages("missing").unwrap().is_empty());
    }

    #[test]
    fn replace_messages_swaps_transcript_and_leaves_other_sessions() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("chat", None).unwrap();
        let other = store.create("other", None).unwrap();
        for text in ["old 1", "old 2", "old 3"] {
            store.append_message(&s.id, &Message::user(text)).unwrap();
        }
        store
            .append_message(&other.id, &Message::user("keep me"))
            .unwrap();

        // The compacted shape: one summary message + the kept tail,
        // tool call/result pairing included.
        let mut assistant = Message::assistant("");
        assistant.tool_calls.push(ToolCall {
            id: "call_9".into(),
            name: "read".into(),
            arguments: serde_json::json!({"path": "b.txt"}),
        });
        let compacted = vec![
            Message::user("[Context summary] old 1..2 summarized"),
            Message::user("old 3"),
            assistant,
            Message::tool("call_9", "body"),
            Message::assistant("done"),
        ];
        store.replace_messages(&s.id, &compacted).unwrap();

        assert_eq!(store.list_messages(&s.id).unwrap(), compacted);
        assert_eq!(store.message_count(&s.id).unwrap(), 5);
        let other_msgs = store.list_messages(&other.id).unwrap();
        assert_eq!(other_msgs.len(), 1);
        assert_eq!(other_msgs[0].content, "keep me");

        // Appending after a replace continues after the new tail.
        store
            .append_message(&s.id, &Message::user("next turn"))
            .unwrap();
        let msgs = store.list_messages(&s.id).unwrap();
        assert_eq!(msgs.len(), 6);
        assert_eq!(msgs[5].content, "next turn");
    }

    #[test]
    fn replace_messages_empty_clears_and_missing_session_errors() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("chat", None).unwrap();
        store.append_message(&s.id, &Message::user("hi")).unwrap();

        store.replace_messages(&s.id, &[]).unwrap();
        assert!(store.list_messages(&s.id).unwrap().is_empty());
        assert_eq!(store.message_count(&s.id).unwrap(), 0);
        // The session itself survives an empty replace.
        assert!(store.get(&s.id).unwrap().is_some());

        assert!(store
            .replace_messages("missing", &[Message::user("hi")])
            .is_err());
        assert!(store.get("missing").unwrap().is_none());
    }

    #[test]
    fn truncate_messages_drops_tail_atomically() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("chat", None).unwrap();
        let other = store.create("other", None).unwrap();
        for text in ["u1", "a1", "u2", "a2"] {
            store.append_message(&s.id, &Message::user(text)).unwrap();
        }
        store
            .append_message(&other.id, &Message::user("keep"))
            .unwrap();

        // Edit/regenerate shape: drop from the second user message.
        assert_eq!(store.truncate_messages(&s.id, 2).unwrap(), 2);
        let msgs = store.list_messages(&s.id).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[1].content, "a1");
        // Other session untouched; appending continues from the cut.
        assert_eq!(store.message_count(&other.id).unwrap(), 1);
        store
            .append_message(&s.id, &Message::user("u2 edited"))
            .unwrap();
        assert_eq!(store.list_messages(&s.id).unwrap()[2].content, "u2 edited");

        // keep >= count is a no-op; keep = 0 clears; missing errors.
        assert_eq!(store.truncate_messages(&s.id, 99).unwrap(), 0);
        assert_eq!(store.truncate_messages(&s.id, 0).unwrap(), 3);
        assert!(store.list_messages(&s.id).unwrap().is_empty());
        assert!(store.truncate_messages("missing", 0).is_err());
    }

    #[test]
    fn prepare_rerun_validates_target_and_skips_summaries() {
        let summary = Message::user(format!("{SUMMARY_HEADER}\n\nold stuff"));
        let messages = vec![
            summary,
            Message::user("first"),
            Message::assistant("answer"),
            Message::user("second"),
            Message::assistant("answer 2"),
        ];
        assert!(is_compaction_summary(&messages[0]));
        assert_eq!(last_user_message_index(&messages), Some(3));
        assert_eq!(user_message_indices(&messages), vec![1, 3]);
        assert_eq!(nth_user_message_index(&messages, 0), Some(1));
        assert_eq!(nth_user_message_index(&messages, 2), None);

        let (history, text, images) = prepare_rerun(&messages, 3).unwrap();
        assert!(images.is_empty());
        assert_eq!(history.len(), 3);
        assert_eq!(text, "second");
        let (history, text, _images) = prepare_rerun(&messages, 1).unwrap();
        assert_eq!(history.len(), 1); // summary stays as context
        assert_eq!(text, "first");

        assert!(
            prepare_rerun(&messages, 0).is_err(),
            "summary is not editable"
        );
        assert!(
            prepare_rerun(&messages, 2).is_err(),
            "assistant is not editable"
        );
        assert!(prepare_rerun(&messages, 99).is_err());
        assert_eq!(last_user_message_index(&[]), None);
        assert_eq!(last_user_message_index(&[Message::assistant("hi")]), None);
    }

    #[test]
    fn todos_round_trip_replace_and_cascade() {
        use crate::todos::{TodoPriority, TodoStatus};
        let path = temp_db();
        let id;
        let todos = vec![
            TodoItem {
                id: "todo-1".into(),
                content: "inspect".into(),
                status: TodoStatus::Completed,
                priority: TodoPriority::Medium,
            },
            TodoItem {
                id: "todo-2".into(),
                content: "fix".into(),
                status: TodoStatus::InProgress,
                priority: TodoPriority::High,
            },
        ];
        {
            let store = SessionStore::open(&path).unwrap();
            let session = store.create("chat", None).unwrap();
            id = session.id.clone();
            assert!(store.get_todos(&id).unwrap().is_empty());
            store.set_todos(&id, &todos).unwrap();
            assert_eq!(store.get_todos(&id).unwrap(), todos);
            // Replace wholesale, including clearing.
            store.set_todos(&id, &todos[..1]).unwrap();
            assert_eq!(store.get_todos(&id).unwrap().len(), 1);
            store.set_todos(&id, &todos).unwrap();
            // Unknown session: get is empty, set errors.
            assert!(store.get_todos("missing").unwrap().is_empty());
            assert!(store.set_todos("missing", &todos).is_err());
        }
        {
            // Survives reopen; deleting the session cascades.
            let store = SessionStore::open(&path).unwrap();
            assert_eq!(store.get_todos(&id).unwrap(), todos);
            assert!(store.delete(&id).unwrap());
            assert!(store.get_todos(&id).unwrap().is_empty());
        }
        cleanup(&path);
    }

    #[test]
    fn survives_reopen_and_delete_cascades() {
        let path = temp_db();
        let id;
        {
            let store = SessionStore::open(&path).unwrap();
            let s = store.create("persisted", Some("/work")).unwrap();
            id = s.id.clone();
            store
                .append_message(&id, &Message::user("remember me"))
                .unwrap();
            store
                .append_message(&id, &Message::assistant("ok"))
                .unwrap();
        }
        {
            let store = SessionStore::open(&path).unwrap();
            let s = store.get(&id).unwrap().expect("session survives reopen");
            assert_eq!(s.title, "persisted");
            let msgs = store.list_messages(&id).unwrap();
            assert_eq!(msgs.len(), 2);
            assert_eq!(msgs[0].content, "remember me");

            assert!(store.delete(&id).unwrap());
            assert_eq!(store.message_count(&id).unwrap(), 0, "messages cascade");
        }
        cleanup(&path);
    }
    #[test]
    fn search_titles_messages_tools_and_phrases() {
        let store = SessionStore::open_in_memory().unwrap();
        let a = store
            .create("Parser trailing comma", Some("/work/parser"))
            .unwrap();
        store
            .append_message(&a.id, &Message::system("secret system words"))
            .unwrap();
        store
            .append_message(&a.id, &Message::user("Why does TrailingComma fail?"))
            .unwrap();
        let mut assistant = Message::assistant("");
        assistant.tool_calls.push(ToolCall {
            id: "c1".into(),
            name: "edit_file".into(),
            arguments: serde_json::json!({"path": "src/main.rs"}),
        });
        store.append_message(&a.id, &assistant).unwrap();
        store
            .append_message(&a.id, &Message::tool("c1", "applied"))
            .unwrap();
        let b = store.create("Other chat", None).unwrap();
        store
            .append_message(&b.id, &Message::user("trailing off topic"))
            .unwrap();

        // AND across the session: only `a` has both terms.
        let hits = store.search("trailingcomma main.rs", 50).unwrap();
        assert!(hits.iter().all(|h| h.session_id == a.id), "{hits:?}");
        assert!(hits.iter().any(|h| h.role.as_deref() == Some("user")));
        assert!(
            hits.iter().any(|h| h.snippet.contains("edit_file")),
            "tool calls searchable"
        );
        // Title hit ranks first for its session.
        let hits = store.search("parser", 50).unwrap();
        assert_eq!(hits[0].session_id, a.id);
        assert_eq!(hits[0].message_index, None, "title hit first");
        // Quoted phrase + case-insensitivity.
        let hits = store.search("\"why does trailingcomma\"", 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].message_index, Some(1));
        // System messages are not searched; empty query, no hits.
        assert!(store.search("secret system", 50).unwrap().is_empty());
        assert!(store.search("  ", 50).unwrap().is_empty());
        assert!(store.search("nonexistentterm", 50).unwrap().is_empty());
        // Limit clamps.
        assert_eq!(store.search("trailing", 1).unwrap().len(), 1);
        assert_eq!(parse_search_terms("a \"b c\" d"), vec!["a", "b c", "d"]);
    }

    #[test]
    fn usage_records_summary_and_cascade() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("chat", None).unwrap();
        let usage = Usage {
            prompt_tokens: Some(100),
            completion_tokens: Some(50),
            total_tokens: Some(150),
            ..Default::default()
        };
        let rec = store
            .record_usage(&s.id, "inferway", "qwen", usage, Some(0.0))
            .unwrap();
        assert_eq!(rec.effective_total(), 150);
        store
            .record_usage(&s.id, "opencode-zen", "big", usage, None)
            .unwrap();
        assert!(store
            .record_usage("missing", "x", "y", usage, None)
            .is_err());
        let summary = store.usage_summary(Some(&s.id), 10).unwrap();
        assert_eq!(summary.all.calls, 2);
        assert_eq!(summary.all.total_tokens, 300);
        assert_eq!(summary.all.unknown_cost_calls, 1);
        assert_eq!(summary.session.unwrap().calls, 2);
        assert_eq!(store.list_usage(Some(&s.id)).unwrap().len(), 2);
        assert!(store.delete(&s.id).unwrap());
        assert!(store.list_usage(None).unwrap().is_empty(), "usage cascades");
    }

    #[test]
    fn usage_stats_window_and_project_scope() {
        // Round 284: window + project slicing over
        // the real store. The worktree session matches
        // its main repo and its checkout; the unbound
        // session matches no project; a record outside
        // the window is excluded from both.
        let store = SessionStore::open_in_memory().unwrap();
        let main = store.create("main", Some("/tmp/boc-stats-main")).unwrap();
        let worktree = store
            .create_worktree_session(
                "wt",
                "/tmp/boc-stats-main-wt",
                "/tmp/boc-stats-main",
                "boc/x",
            )
            .unwrap();
        let unbound = store.create("free", None).unwrap();
        let usage = Usage {
            prompt_tokens: Some(10),
            completion_tokens: Some(5),
            total_tokens: Some(15),
            ..Default::default()
        };
        for session in [&main, &worktree, &unbound] {
            store
                .record_usage(&session.id, "inferway", "qwen", usage, Some(0.0))
                .unwrap();
        }
        let old = store
            .record_usage(&main.id, "inferway", "qwen", usage, Some(0.0))
            .unwrap();
        store
            .lock()
            .execute(
                "UPDATE usage_events SET created_at = 1000 WHERE id = ?1",
                params![old.id],
            )
            .unwrap();
        let now = crate::time::now_ms();
        let start = crate::usage::stats_window_start_ms(now, 7);
        let week = store.usage_stats(Some(start), Some(now), None).unwrap();
        assert_eq!(week.totals.calls, 3, "old record outside the window");
        assert_eq!(week.sessions, 3);
        let project = store
            .usage_stats(
                Some(start),
                Some(now),
                Some(Path::new("/tmp/boc-stats-main")),
            )
            .unwrap();
        assert_eq!(project.totals.calls, 2, "main + its worktree session");
        assert_eq!(project.sessions, 2);
        let checkout = store
            .usage_stats(None, None, Some(Path::new("/tmp/boc-stats-main-wt/")))
            .unwrap();
        assert_eq!(checkout.totals.calls, 1, "trailing slash normalised");
        let none = store
            .usage_stats(None, None, Some(Path::new("/tmp/boc-stats-elsewhere")))
            .unwrap();
        assert_eq!(none.totals.calls, 0);
        assert_eq!(store.usage_stats(None, None, None).unwrap().totals.calls, 4);
    }

    #[test]
    fn tool_outcomes_record_attribute_and_slice() {
        // Round 286: name + ok/error only; a child's
        // tools are owned by the parent and attributed
        // to the child; attribution is validated, an
        // unusable name counts under the sentinel, and
        // deleting the owner cascades the rows away.
        let store = SessionStore::open_in_memory().unwrap();
        let main = store.create("main", Some("/tmp/boc-tools-main")).unwrap();
        let child = store
            .create_child_session(&main.id, "explore", None, "explore")
            .unwrap();
        let other = store.create("other", None).unwrap();
        store
            .record_tool_outcome(&main.id, None, "read_file", false)
            .unwrap();
        store
            .record_tool_outcome(&main.id, Some(&child.id), "search", true)
            .unwrap();
        let sentinel = store
            .record_tool_outcome(&main.id, None, "evil name with spaces", true)
            .unwrap();
        assert_eq!(sentinel.tool, crate::usage::UNUSABLE_TOOL_NAME);
        store
            .record_tool_outcome(&other.id, None, "bash", false)
            .unwrap();
        // Attribution refused: not a child of the
        // owner, unknown child, unknown owner — and
        // nothing is recorded for any of them.
        assert!(store
            .record_tool_outcome(&other.id, Some(&child.id), "search", false)
            .is_err());
        assert!(store
            .record_tool_outcome(&main.id, Some("missing"), "search", false)
            .is_err());
        assert!(store
            .record_tool_outcome("missing", None, "search", false)
            .is_err());
        assert_eq!(store.list_tool_outcomes().unwrap().len(), 4);
        // The stats slice carries the same scope:
        // project = main (child tools count once
        // under the parent), all = plus other's bash.
        let project = store
            .usage_stats(None, None, Some(Path::new("/tmp/boc-tools-main")))
            .unwrap();
        let tools: Vec<(&str, u64, u64)> = project
            .by_tool
            .iter()
            .map(|row| (row.tool.as_str(), row.calls, row.errors))
            .collect();
        assert_eq!(tools.len(), 3);
        assert!(tools.contains(&("read_file", 1, 0)));
        assert!(tools.contains(&("search", 1, 1)));
        assert!(tools.contains(&(crate::usage::UNUSABLE_TOOL_NAME, 1, 1)));
        let all = store.usage_stats(None, None, None).unwrap();
        assert_eq!(all.by_tool.iter().map(|row| row.calls).sum::<u64>(), 4);
        // Window excludes everything recorded before it.
        let future = store
            .usage_stats(Some(crate::time::now_ms() + 60_000), None, None)
            .unwrap();
        assert!(future.by_tool.is_empty());
        // Deleting the child alone keeps its
        // parent-owned outcome, attribution cleared.
        assert!(store.delete(&child.id).unwrap());
        let rows = store.list_tool_outcomes().unwrap();
        let search = rows.iter().find(|row| row.tool == "search").unwrap();
        assert_eq!(search.child_session_id, None);
        assert_eq!(search.session_id, main.id);
        assert!(store.delete(&main.id).unwrap());
        let left = store.list_tool_outcomes().unwrap();
        assert_eq!(left.len(), 1, "owner delete cascades; other's row stays");
        assert_eq!(left[0].tool, "bash");
    }

    #[test]
    fn usage_kinds_record_list_and_refuse_unknown() {
        // Round 272: job kinds persist and read back;
        // plain record_usage is a turn; an unknown
        // kind is refused, storing nothing.
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("chat", None).unwrap();
        let usage = Usage {
            prompt_tokens: Some(10),
            completion_tokens: Some(5),
            total_tokens: Some(15),
            ..Default::default()
        };
        for kind in ["subagent", "title", "compaction", "summary"] {
            let rec = store
                .record_usage_kind(&s.id, kind, "inferway", "qwen/small", usage, Some(0.0))
                .unwrap();
            assert_eq!(rec.kind, kind);
        }
        let turn = store
            .record_usage(&s.id, "inferway", "qwen", usage, Some(0.0))
            .unwrap();
        assert_eq!(turn.kind, "turn");
        assert!(store
            .record_usage_kind(&s.id, "background", "inferway", "qwen", usage, None)
            .is_err());
        let listed = store.list_usage(Some(&s.id)).unwrap();
        assert_eq!(listed.len(), 5, "refused kind stored nothing");
        assert_eq!(
            listed.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>(),
            vec!["subagent", "title", "compaction", "summary", "turn"]
        );
        let summary = store.usage_summary(Some(&s.id), 10).unwrap();
        assert_eq!(
            summary
                .by_kind
                .iter()
                .map(|row| (row.kind.as_str(), row.totals.calls))
                .collect::<Vec<_>>(),
            vec![
                ("turn", 1),
                ("subagent", 1),
                ("title", 1),
                ("compaction", 1),
                ("summary", 1),
            ]
        );
    }
    #[test]
    fn child_usage_attributed_subset_no_double_count() {
        // Round 275 accounting rule: parent owns the
        // subagent record, child attribution makes the
        // subset visible on the child; library counts
        // it once, parent scope includes it.
        let store = SessionStore::open_in_memory().unwrap();
        let parent = store.create("chat", None).unwrap();
        let other = store.create("other", None).unwrap();
        let child = store
            .create_child_session(&parent.id, "@explore: look", None, "explore")
            .unwrap();
        let usage = |p: u64, c: u64| Usage {
            prompt_tokens: Some(p),
            completion_tokens: Some(c),
            total_tokens: Some(p + c),
            ..Default::default()
        };
        store
            .record_usage(&parent.id, "inferway", "qwen", usage(100, 50), Some(0.0))
            .unwrap();
        let rec = store
            .record_usage_attributed(
                &parent.id,
                "subagent",
                Some(&child.id),
                "inferway",
                "qwen",
                usage(300, 50),
                Some(0.0),
            )
            .unwrap();
        assert_eq!(rec.session_id, parent.id, "parent is the owner");
        assert_eq!(rec.child_session_id.as_deref(), Some(child.id.as_str()));
        // Legacy/unattributed child step: parent-only.
        store
            .record_usage_kind(
                &parent.id,
                "subagent",
                "inferway",
                "qwen",
                usage(10, 5),
                Some(0.0),
            )
            .unwrap();
        let all = store.usage_summary(None, 10).unwrap();
        assert_eq!(all.all.calls, 3, "counted once in the library");
        assert_eq!(all.all.total_tokens, 515);
        let parent_scope = store.usage_summary(Some(&parent.id), 10).unwrap();
        assert_eq!(parent_scope.session.unwrap().calls, 3);
        let child_scope = store.usage_summary(Some(&child.id), 10).unwrap();
        assert_eq!(child_scope.all.calls, 3);
        let subset = child_scope.session.unwrap();
        assert_eq!(subset.calls, 1, "attributed subset only");
        assert_eq!(subset.total_tokens, 350);
        assert_eq!(store.list_usage(Some(&child.id)).unwrap().len(), 1);
        assert_eq!(store.list_usage(None).unwrap().len(), 3);
        // Detail agrees with the scopes.
        assert_eq!(store.detail(&child.id).unwrap().unwrap().usage_events, 1);
        assert_eq!(store.detail(&child.id).unwrap().unwrap().total_tokens, 350);
        assert_eq!(store.detail(&parent.id).unwrap().unwrap().usage_events, 3);
        // Attribution is validated, never guessed:
        // wrong kind, unknown child, another
        // session's child / a top-level session.
        for (kind, child_id) in [
            ("turn", child.id.as_str()),
            ("subagent", "missing-child"),
            ("subagent", other.id.as_str()),
            ("subagent", parent.id.as_str()),
        ] {
            assert!(
                store
                    .record_usage_attributed(
                        &parent.id,
                        kind,
                        Some(child_id),
                        "inferway",
                        "qwen",
                        usage(1, 1),
                        None,
                    )
                    .is_err(),
                "{kind} {child_id} refused"
            );
        }
        assert_eq!(
            store.list_usage(None).unwrap().len(),
            3,
            "refusals stored nothing"
        );
        // Deleting the child alone keeps the
        // parent-owned record, attribution cleared;
        // the parent scope and library are unchanged.
        assert!(store.delete(&child.id).unwrap());
        let after = store.list_usage(None).unwrap();
        assert_eq!(after.len(), 3, "spend survives child deletion");
        assert!(after.iter().all(|r| r.child_session_id.is_none()));
        assert_eq!(
            store
                .usage_summary(Some(&parent.id), 10)
                .unwrap()
                .session
                .unwrap()
                .calls,
            3
        );
        // Deleting the parent cascades everything.
        assert!(store.delete(&parent.id).unwrap());
        assert!(store.list_usage(None).unwrap().is_empty());
    }

    #[test]
    fn worktree_session_metadata_roundtrip_and_clear() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store
            .create_worktree_session(
                "Fix parser",
                "/tmp/parser.boc-worktrees/fix",
                "/tmp/parser",
                "boc/fix",
            )
            .unwrap();
        assert_eq!(
            s.project_path.as_deref(),
            Some("/tmp/parser.boc-worktrees/fix")
        );
        let got = store.get(&s.id).unwrap().unwrap();
        assert_eq!(got.worktree_repo.as_deref(), Some("/tmp/parser"));
        assert_eq!(got.worktree_branch.as_deref(), Some("boc/fix"));
        assert_eq!(
            store.list().unwrap()[0].worktree_branch.as_deref(),
            Some("boc/fix")
        );
        // Branch is searchable.
        assert_eq!(store.search("boc/fix", 10).unwrap().len(), 1);
        // Retargeting clears the binding; clear_worktree retargets.
        assert!(store.clear_worktree(&s.id, Some("/tmp/parser")).unwrap());
        let got = store.get(&s.id).unwrap().unwrap();
        assert_eq!(got.project_path.as_deref(), Some("/tmp/parser"));
        assert!(got.worktree_repo.is_none() && got.worktree_branch.is_none());
        let s2 = store
            .create_worktree_session("x", "/wt", "/repo", "boc/x")
            .unwrap();
        store.set_project_path(&s2.id, Some("/elsewhere")).unwrap();
        let got = store.get(&s2.id).unwrap().unwrap();
        assert!(
            got.worktree_branch.is_none(),
            "manual retarget clears binding"
        );
        // Ordinary sessions carry no worktree metadata.
        let plain = store.create("plain", Some("/tmp")).unwrap();
        assert!(plain.worktree_repo.is_none());
    }

    #[test]
    fn fork_copies_transcript_todos_and_binding_but_not_usage() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store
            .create_worktree_session("Fix parser", "/wt", "/repo", "boc/fix")
            .unwrap();
        store.append_message(&s.id, &Message::user("hi")).unwrap();
        let mut assistant = Message::assistant("");
        assistant.tool_calls.push(ToolCall {
            id: "call_1".into(),
            name: "read_file".into(),
            arguments: serde_json::json!({"path": "a.txt"}),
        });
        store.append_message(&s.id, &assistant).unwrap();
        store
            .append_message(&s.id, &Message::tool("call_1", "body"))
            .unwrap();
        let todos = vec![TodoItem {
            id: "todo-1".into(),
            content: "inspect".into(),
            status: TodoStatus::InProgress,
            priority: TodoPriority::High,
        }];
        store.set_todos(&s.id, &todos).unwrap();
        store
            .record_usage(
                &s.id,
                "inferway",
                "qwen",
                Usage {
                    prompt_tokens: Some(100),
                    completion_tokens: Some(50),
                    total_tokens: Some(150),
                    ..Default::default()
                },
                Some(0.0),
            )
            .unwrap();

        let forked = store.fork(&s.id, None, None).unwrap().unwrap();
        assert_ne!(forked.id, s.id);
        assert_eq!(forked.title, "Fix parser (fork)");
        assert_eq!(forked.project_path.as_deref(), Some("/wt"));
        assert_eq!(forked.worktree_branch.as_deref(), Some("boc/fix"));
        assert_eq!(
            store.list_messages(&forked.id).unwrap(),
            store.list_messages(&s.id).unwrap()
        );
        assert_eq!(store.get_todos(&forked.id).unwrap(), todos);
        // Usage was spent once: the fork starts with none, so the
        // all-sessions total does not double-count.
        assert!(store.list_usage(Some(&forked.id)).unwrap().is_empty());
        assert_eq!(store.list_usage(None).unwrap().len(), 1);

        // Independent from here on: appending to / deleting the
        // original does not touch the fork, and vice versa.
        store
            .append_message(&forked.id, &Message::user("branch direction"))
            .unwrap();
        assert_eq!(store.message_count(&s.id).unwrap(), 3);
        assert_eq!(store.message_count(&forked.id).unwrap(), 4);
        assert!(store.delete(&s.id).unwrap());
        assert_eq!(store.message_count(&forked.id).unwrap(), 4);
        assert_eq!(store.get_todos(&forked.id).unwrap(), todos);

        // Forking a fork numbers the title; explicit titles win.
        let again = store.fork(&forked.id, None, None).unwrap().unwrap();
        assert_eq!(again.title, "Fix parser (fork 2)");
        let third = store.fork(&again.id, None, None).unwrap().unwrap();
        assert_eq!(third.title, "Fix parser (fork 3)");
        let named = store
            .fork(&forked.id, Some("  Try the other fix  "), None)
            .unwrap()
            .unwrap();
        assert_eq!(named.title, "Try the other fix");
        assert!(store.fork(&forked.id, Some("   "), None).is_err());
        assert!(store.fork("missing", None, None).unwrap().is_none());
    }

    #[test]
    fn fork_upto_branches_from_an_earlier_point() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("chat", Some("/tmp/proj")).unwrap();
        for text in ["one", "two", "three"] {
            store.append_message(&s.id, &Message::user(text)).unwrap();
        }
        store
            .set_todos(
                &s.id,
                &[TodoItem {
                    id: "todo-1".into(),
                    content: "later work".into(),
                    status: TodoStatus::Pending,
                    priority: TodoPriority::Medium,
                }],
            )
            .unwrap();

        let forked = store.fork(&s.id, None, Some(1)).unwrap().unwrap();
        let msgs = store.list_messages(&forked.id).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].content, "one");
        // Truncated fork: no task list (its state back then is not
        // recorded); the original keeps everything.
        assert!(store.get_todos(&forked.id).unwrap().is_empty());
        assert_eq!(store.message_count(&s.id).unwrap(), 3);
        assert_eq!(store.get_todos(&s.id).unwrap().len(), 1);

        // keep == count is a full fork (todos included); keep 0 is
        // an empty branch; keep past the end errors, creating nothing.
        let full = store.fork(&s.id, None, Some(3)).unwrap().unwrap();
        assert_eq!(store.get_todos(&full.id).unwrap().len(), 1);
        let empty = store.fork(&s.id, None, Some(0)).unwrap().unwrap();
        assert_eq!(store.message_count(&empty.id).unwrap(), 0);
        let before = store.list().unwrap().len();
        assert!(store.fork(&s.id, None, Some(4)).is_err());
        assert_eq!(store.list().unwrap().len(), before);
    }

    #[test]
    fn fork_refuses_a_branch_point_that_strands_a_tool_call() {
        // Round 141: the guard lives in core, so `boc sessions
        // fork --upto` and the desktop shell cannot create a
        // fork whose history the provider would reject (round
        // 73 checked only `boc chat --fork --upto`).
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("chat", None).unwrap();
        store
            .append_message(&s.id, &Message::user("run it"))
            .unwrap();
        let mut assistant = Message::assistant("");
        assistant.tool_calls.push(ToolCall {
            id: "call_1".into(),
            name: "bash".into(),
            arguments: serde_json::json!({ "command": "ls" }),
        });
        store.append_message(&s.id, &assistant).unwrap();
        store
            .append_message(&s.id, &Message::tool("call_1", "ok"))
            .unwrap();
        store
            .append_message(&s.id, &Message::assistant("done"))
            .unwrap();

        // Keeping the call (message 2) without its result
        // refuses, names counts that work, creates nothing.
        let before = store.list().unwrap().len();
        let err = store.fork(&s.id, None, Some(2)).unwrap_err().to_string();
        assert!(err.contains("cannot fork at message 2"), "{err}");
        assert!(err.contains("message 2 carries a tool call"), "{err}");
        assert!(err.contains("keep 1 or fewer"), "{err}");
        assert_eq!(store.list().unwrap().len(), before);
        // Branching before the call, or including its result,
        // both work.
        let before_call = store.fork(&s.id, None, Some(1)).unwrap().unwrap();
        assert_eq!(store.message_count(&before_call.id).unwrap(), 1);
        let with_result = store.fork(&s.id, None, Some(3)).unwrap().unwrap();
        assert_eq!(store.message_count(&with_result.id).unwrap(), 3);

        // A result whose call is not in the kept history (only
        // possible in a hand-edited store) refuses too.
        let odd = store.create("odd", None).unwrap();
        store.append_message(&odd.id, &Message::user("hi")).unwrap();
        store
            .append_message(&odd.id, &Message::tool("call_x", "orphan"))
            .unwrap();
        store
            .append_message(&odd.id, &Message::assistant("after"))
            .unwrap();
        let err = store.fork(&odd.id, None, Some(2)).unwrap_err().to_string();
        assert!(err.contains("tool result whose call"), "{err}");

        // A full fork creates no new boundary: even a source
        // already stranded at its end copies verbatim.
        let stranded = store.create("stranded", None).unwrap();
        store
            .append_message(&stranded.id, &Message::user("go"))
            .unwrap();
        store.append_message(&stranded.id, &assistant).unwrap();
        let full = store.fork(&stranded.id, None, None).unwrap().unwrap();
        assert_eq!(store.message_count(&full.id).unwrap(), 2);
        let full_counted = store.fork(&stranded.id, None, Some(2)).unwrap().unwrap();
        assert_eq!(store.message_count(&full_counted.id).unwrap(), 2);
    }

    #[test]
    fn resolve_id_accepts_unique_prefixes_only() {
        let store = SessionStore::open_in_memory().unwrap();
        let a = store.create("a", None).unwrap();
        let b = store.create("b", None).unwrap();
        assert_eq!(store.resolve_id(&a.id).unwrap().as_deref(), Some(&*a.id));
        assert_eq!(
            store.resolve_id(&a.id[..8]).unwrap().as_deref(),
            Some(&*a.id)
        );
        assert_eq!(
            store
                .resolve_id(&b.id[..8].to_uppercase())
                .unwrap()
                .as_deref(),
            Some(&*b.id)
        );
        assert!(store.resolve_id("zzzzzzzz").unwrap().is_none());
        assert!(store.resolve_id("ab").is_err(), "too short");
        assert!(store.resolve_id("  ").is_err(), "empty");
        // Ambiguity: two hand-made ids sharing a prefix.
        {
            let conn = store.lock();
            for id in ["aaaa1111-x", "aaaa2222-x"] {
                conn.execute(
                    "INSERT INTO sessions (id, title, created_at, updated_at) \
                     VALUES (?1, 'hand', 1, 1)",
                    params![id],
                )
                .unwrap();
            }
        }
        let err = store.resolve_id("aaaa").unwrap_err().to_string();
        assert!(err.contains("ambiguous"), "{err}");
        assert_eq!(
            store.resolve_id("aaaa1").unwrap().as_deref(),
            Some("aaaa1111-x")
        );
    }

    #[test]
    fn old_database_without_worktree_columns_migrates() {
        // Build a pre-worktree schema by hand, then open via the store.
        let dir = std::env::temp_dir().join(format!("boc-sess-migrate-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("sessions.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT NOT NULL,
                    project_path TEXT, created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL);
                 INSERT INTO sessions VALUES ('old-1', 'Old session', '/tmp/old', 1, 2);",
            )
            .unwrap();
        }
        let store = SessionStore::open(&db).unwrap();
        let old = store.get("old-1").unwrap().unwrap();
        assert_eq!(old.title, "Old session");
        assert!(old.worktree_repo.is_none() && old.worktree_branch.is_none());
        assert!(!old.is_pinned() && !old.is_archived());
        // And new worktree sessions can be created in the migrated DB.
        let s = store
            .create_worktree_session("new", "/wt", "/repo", "boc/new")
            .unwrap();
        assert_eq!(
            store
                .get(&s.id)
                .unwrap()
                .unwrap()
                .worktree_branch
                .as_deref(),
            Some("boc/new")
        );
        // Reopening is idempotent.
        drop(store);
        let store = SessionStore::open(&db).unwrap();
        assert_eq!(store.list().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pre_275_usage_table_migrates_unattributed() {
        // Round 275: a database whose usage_events
        // has kind (round 272) but no
        // child_session_id gains the column in place;
        // its subagent row stays parent-only.
        let dir = std::env::temp_dir().join(format!("boc-usage-migrate-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("sessions.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT NOT NULL,
                    project_path TEXT, created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL);
                 INSERT INTO sessions VALUES ('parent-1', 'Parent', NULL, 1, 2);
                 CREATE TABLE usage_events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    session_id TEXT NOT NULL, kind TEXT, preset TEXT NOT NULL,
                    model TEXT NOT NULL, prompt_tokens INTEGER,
                    completion_tokens INTEGER, total_tokens INTEGER,
                    cost_usd REAL, created_at INTEGER NOT NULL);
                 INSERT INTO usage_events
                    (session_id, kind, preset, model, prompt_tokens,
                     completion_tokens, total_tokens, cost_usd, created_at)
                 VALUES ('parent-1', 'subagent', 'inferway', 'qwen',
                         300, 50, 350, 0.0, 3);",
            )
            .unwrap();
        }
        let store = SessionStore::open(&db).unwrap();
        let listed = store.list_usage(Some("parent-1")).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].kind, "subagent");
        assert_eq!(listed[0].child_session_id, None, "not guessed");
        // New attributed records work in the migrated DB.
        let child = store
            .create_child_session("parent-1", "@explore: x", None, "explore")
            .unwrap();
        store
            .record_usage_attributed(
                "parent-1",
                "subagent",
                Some(&child.id),
                "inferway",
                "qwen",
                Usage {
                    prompt_tokens: Some(10),
                    completion_tokens: Some(5),
                    total_tokens: Some(15),
                    ..Default::default()
                },
                Some(0.0),
            )
            .unwrap();
        assert_eq!(store.list_usage(Some(&child.id)).unwrap().len(), 1);
        assert_eq!(store.list_usage(None).unwrap().len(), 2);
        // Reopening is idempotent.
        drop(store);
        let store = SessionStore::open(&db).unwrap();
        assert_eq!(store.list_usage(None).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn usage_split_records_and_pre_287_rows_read_unreported() {
        // Round 287: the split round-trips through
        // record/list/detail; a pre-287 table gains
        // the columns and its rows read not-reported.
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("split", None).unwrap();
        store
            .record_usage(
                &s.id,
                "inferway",
                "qwen",
                Usage {
                    prompt_tokens: Some(1000),
                    completion_tokens: Some(200),
                    total_tokens: Some(1200),
                    cached_tokens: Some(640),
                    cache_write_tokens: Some(100),
                    reasoning_tokens: Some(150),
                },
                Some(0.0),
            )
            .unwrap();
        store
            .record_usage(
                &s.id,
                "inferway",
                "qwen",
                Usage {
                    prompt_tokens: Some(500),
                    completion_tokens: Some(50),
                    total_tokens: Some(550),
                    ..Default::default()
                },
                Some(0.0),
            )
            .unwrap();
        let listed = store.list_usage(Some(&s.id)).unwrap();
        assert_eq!(listed[0].cached_tokens, Some(640));
        assert_eq!(listed[0].cache_write_tokens, Some(100));
        assert_eq!(listed[0].reasoning_tokens, Some(150));
        assert_eq!(listed[1].cached_tokens, None);
        let detail = store.detail(&s.id).unwrap().unwrap();
        assert_eq!(detail.cached_tokens, 640);
        assert_eq!(detail.cache_write_tokens, 100);
        assert_eq!(detail.reasoning_tokens, 150);
        assert_eq!(detail.cache_read_reported_calls, 1);
        assert_eq!(detail.reasoning_reported_calls, 1);
        // Pre-287 schema: no split columns at all.
        let dir = std::env::temp_dir().join(format!("boc-split-migrate-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("sessions.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT NOT NULL,
                    project_path TEXT, created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL);
                 INSERT INTO sessions VALUES ('old-1', 'Old', NULL, 1, 2);
                 CREATE TABLE usage_events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    session_id TEXT NOT NULL, kind TEXT, child_session_id TEXT,
                    preset TEXT NOT NULL, model TEXT NOT NULL,
                    prompt_tokens INTEGER, completion_tokens INTEGER,
                    total_tokens INTEGER, cost_usd REAL,
                    created_at INTEGER NOT NULL);
                 INSERT INTO usage_events
                    (session_id, kind, preset, model, prompt_tokens,
                     completion_tokens, total_tokens, cost_usd, created_at)
                 VALUES ('old-1', 'turn', 'inferway', 'qwen',
                         300, 50, 350, 0.0, 3);",
            )
            .unwrap();
        }
        let store = SessionStore::open(&db).unwrap();
        let listed = store.list_usage(Some("old-1")).unwrap();
        assert_eq!(listed[0].cached_tokens, None, "not reconstructed");
        assert_eq!(listed[0].reasoning_tokens, None);
        let detail = store.detail("old-1").unwrap().unwrap();
        assert_eq!(detail.cache_read_reported_calls, 0);
        drop(store);
        let store = SessionStore::open(&db).unwrap();
        assert_eq!(store.list_usage(None).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pin_and_archive_order_invariant_and_no_updated_bump() {
        let store = SessionStore::open_in_memory().unwrap();
        let a = store.create("alpha", None).unwrap();
        let b = store.create("beta", None).unwrap();
        let c = store.create("gamma", None).unwrap();
        // Deterministic recency: alpha newest, then beta, then gamma.
        {
            let conn = store.lock();
            for (id, updated) in [(&a.id, 300), (&b.id, 200), (&c.id, 100)] {
                conn.execute(
                    "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
                    params![id, updated],
                )
                .unwrap();
            }
        }
        let titles = |store: &SessionStore| {
            store
                .list()
                .unwrap()
                .iter()
                .map(|s| s.title.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(titles(&store), ["alpha", "beta", "gamma"]);

        // Pinning the oldest puts it first without faking activity.
        assert!(store.set_pinned(&c.id, true).unwrap());
        let pinned = store.get(&c.id).unwrap().unwrap();
        assert!(pinned.is_pinned() && !pinned.is_archived());
        assert_eq!(pinned.updated_at, 100, "pin must not bump updated_at");
        assert_eq!(titles(&store), ["gamma", "alpha", "beta"]);

        // Archiving the pinned session clears the pin and lists last.
        assert!(store.set_archived(&c.id, true).unwrap());
        let archived = store.get(&c.id).unwrap().unwrap();
        assert!(archived.is_archived() && !archived.is_pinned());
        assert_eq!(archived.updated_at, 100, "archive must not bump updated_at");
        assert_eq!(titles(&store), ["alpha", "beta", "gamma"]);

        // Pinning an archived session unarchives it.
        assert!(store.set_pinned(&c.id, true).unwrap());
        let back = store.get(&c.id).unwrap().unwrap();
        assert!(back.is_pinned() && !back.is_archived());

        // Unpin / unarchive round-trip; missing ids are plain false.
        assert!(store.set_pinned(&c.id, false).unwrap());
        assert!(!store.get(&c.id).unwrap().unwrap().is_pinned());
        assert!(store.set_archived(&b.id, true).unwrap());
        assert!(store.set_archived(&b.id, false).unwrap());
        assert!(!store.get(&b.id).unwrap().unwrap().is_archived());
        assert!(!store.set_pinned("nope", true).unwrap());
        assert!(!store.set_archived("nope", true).unwrap());

        // Exact-timestamp restore (import) enforces the invariant.
        assert!(store.set_organization(&a.id, Some(42), None).unwrap());
        assert_eq!(store.get(&a.id).unwrap().unwrap().pinned_at, Some(42));
        assert!(store.set_organization(&a.id, Some(1), Some(2)).is_err());
        assert!(store.set_organization(&a.id, Some(-1), None).is_err());
        assert_eq!(
            store.get(&a.id).unwrap().unwrap().pinned_at,
            Some(42),
            "a refused organisation change writes nothing"
        );
    }

    #[test]
    fn fork_does_not_inherit_pin_or_archive_and_search_flags_archived() {
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("needle session", None).unwrap();
        store
            .append_message(&s.id, &Message::user("find the needle"))
            .unwrap();
        assert!(store.set_archived(&s.id, true).unwrap());

        // Archived sessions are still searchable, flagged as such.
        let hits = store.search("needle", 10).unwrap();
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|h| h.archived && !h.pinned));

        // Forking an archived session gives a visible, active fork.
        let forked = store.fork(&s.id, None, None).unwrap().unwrap();
        assert!(!forked.is_archived() && !forked.is_pinned());
        assert!(store.get(&s.id).unwrap().unwrap().is_archived());
    }

    #[test]
    fn archived_at_creation_and_archived_fork_are_atomic() {
        // Round 362: `--archived` creation stamps archived_at
        // at the creation moment in the same insert; the
        // session is stored, searchable and listed archived,
        // never pinned. A plain create stays active.
        let store = SessionStore::open_in_memory().unwrap();
        let plain = store.create("plain", Some("/tmp/proj")).unwrap();
        assert!(!plain.is_archived() && plain.archived_at.is_none());
        let made = store
            .create_archived("scripted needle", Some("/tmp/proj"))
            .unwrap();
        assert!(made.is_archived() && !made.is_pinned());
        assert_eq!(made.archived_at, Some(made.created_at));
        let stored = store.get(&made.id).unwrap().unwrap();
        assert_eq!(stored.archived_at, made.archived_at);
        store
            .append_message(&made.id, &Message::user("needle body"))
            .unwrap();
        let hits = store.search("needle", 10).unwrap();
        assert!(hits.iter().any(|h| h.session_id == made.id && h.archived));
        // Worktree form keeps its binding and is archived.
        let wt = store
            .create_worktree_session_archived("wt", "/tmp/wt", "/tmp/repo", "feat")
            .unwrap();
        assert!(wt.is_archived());
        assert_eq!(wt.worktree_branch.as_deref(), Some("feat"));
        assert_eq!(
            store.get(&wt.id).unwrap().unwrap().archived_at,
            wt.archived_at
        );
        // An explicitly archived fork copies the transcript,
        // stamps the fork moment, and leaves an active source
        // active; the default fork stays active (above).
        let branch = store
            .fork_with_archived(&plain.id, None, None, true)
            .unwrap()
            .unwrap();
        assert!(branch.is_archived() && !branch.is_pinned());
        assert_eq!(branch.archived_at, Some(branch.created_at));
        assert!(!store.get(&plain.id).unwrap().unwrap().is_archived());
        assert_eq!(
            store.get(&branch.id).unwrap().unwrap().archived_at,
            branch.archived_at
        );
        // Unarchiving is the explicit way back.
        assert!(store.set_archived(&made.id, false).unwrap());
        assert!(!store.get(&made.id).unwrap().unwrap().is_archived());
    }

    #[test]
    fn stale_candidates_are_active_unpinned_and_inactive() {
        let store = SessionStore::open_in_memory().unwrap();
        let stale = store.create("stale", None).unwrap();
        let staler = store.create("staler", None).unwrap();
        let recent = store.create("recently touched", None).unwrap();
        let pinned = store.create("pinned and stale", None).unwrap();
        let archived = store.create("already archived", None).unwrap();
        for s in [&stale, &staler, &recent, &pinned, &archived] {
            store
                .append_message(&s.id, &Message::user("hello"))
                .unwrap();
        }
        assert!(store.set_pinned(&pinned.id, true).unwrap());
        assert!(store.set_archived(&archived.id, true).unwrap());
        {
            let conn = store.lock();
            for (id, updated) in [
                (&stale.id, 4_000),
                (&staler.id, 1_000),
                (&recent.id, 9_000),
                (&pinned.id, 1_000),
                (&archived.id, 1_000),
            ] {
                conn.execute(
                    "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
                    params![id, updated],
                )
                .unwrap();
            }
        }

        // Longest-inactive first; pinned, archived and recently
        // touched sessions are never candidates. Preview is
        // read-only and a negative cutoff is refused.
        let candidates = store.stale_candidates(5_000).unwrap();
        let titles: Vec<_> = candidates
            .iter()
            .map(|c| c.session.title.as_str())
            .collect();
        assert_eq!(titles, ["staler", "stale"]);
        assert_eq!(candidates[0].message_count, 1);
        assert!(!candidates[0].has_todos);
        assert!(store.stale_candidates(-1).is_err());
        assert!(store.archive_stale_before(-1, false, 9_000).is_err());
        // The archive stamp may not predate the cutoff: that would
        // make a just-archived session prune-eligible at once.
        assert!(store.archive_stale_before(5_000, false, 4_999).is_err());
        assert!(store
            .list()
            .unwrap()
            .iter()
            .filter(|s| s.title == "stale" || s.title == "staler")
            .all(|s| !s.is_archived()));
    }

    #[test]
    fn archive_stale_archives_without_deleting_or_bumping_activity() {
        let store = SessionStore::open_in_memory().unwrap();
        let stale = store.create("stale needle", None).unwrap();
        let recent = store.create("recent", None).unwrap();
        for s in [&stale, &recent] {
            store
                .append_message(&s.id, &Message::user("find the needle"))
                .unwrap();
        }
        store
            .set_todos(
                &stale.id,
                &[TodoItem {
                    id: "t1".into(),
                    content: "leftover".into(),
                    status: TodoStatus::Pending,
                    priority: TodoPriority::Low,
                }],
            )
            .unwrap();
        store
            .record_usage(
                &stale.id,
                "preset",
                "model",
                Usage {
                    prompt_tokens: Some(10),
                    completion_tokens: Some(5),
                    total_tokens: Some(15),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        {
            let conn = store.lock();
            conn.execute(
                "UPDATE sessions SET updated_at = 1000 WHERE id = ?1",
                params![stale.id],
            )
            .unwrap();
            conn.execute(
                "UPDATE sessions SET updated_at = 9000 WHERE id = ?1",
                params![recent.id],
            )
            .unwrap();
        }

        let outcome = store.archive_stale_before(5_000, false, 9_500).unwrap();
        assert_eq!(outcome.archived.len(), 1);
        assert_eq!(outcome.archived[0].session.id, stale.id);
        assert_eq!(outcome.archived_messages(), 1);
        assert!(outcome.archived[0].has_todos);
        assert!(outcome.skipped_worktree.is_empty());

        // Archived at the stamp, activity untouched, and nothing
        // deleted: transcript, task list, usage and search all keep
        // the session (search flags it archived).
        let after = store.get(&stale.id).unwrap().unwrap();
        assert_eq!(after.archived_at, Some(9_500));
        assert_eq!(after.updated_at, 1_000);
        assert_eq!(store.list_messages(&stale.id).unwrap().len(), 1);
        assert_eq!(store.get_todos(&stale.id).unwrap().len(), 1);
        assert_eq!(store.list_usage(Some(&stale.id)).unwrap().len(), 1);
        let hits = store.search("needle", 10).unwrap();
        assert!(hits.iter().any(|h| h.session_id == stale.id && h.archived));
        assert!(!store.get(&recent.id).unwrap().unwrap().is_archived());

        // The prune clock starts at archiving, not at last
        // activity: not prune-eligible at the stale cutoff.
        assert!(store.prune_candidates(5_000).unwrap().is_empty());
        // Archiving again at the same cutoff is a no-op, and
        // unarchiving brings the session straight back.
        assert!(store
            .archive_stale_before(5_000, false, 9_600)
            .unwrap()
            .archived
            .is_empty());
        assert!(store.set_archived(&stale.id, false).unwrap());
        assert!(!store.get(&stale.id).unwrap().unwrap().is_archived());
    }

    #[test]
    fn archive_stale_skips_worktree_bound_unless_included() {
        let store = SessionStore::open_in_memory().unwrap();
        let wt = store
            .create_worktree_session("worktree chat", "/wt/chat", "/repo", "boc/chat")
            .unwrap();
        let plain = store.create("plain stale", None).unwrap();
        for s in [&wt, &plain] {
            store.append_message(&s.id, &Message::user("hi")).unwrap();
        }
        {
            let conn = store.lock();
            conn.execute("UPDATE sessions SET updated_at = 1000", [])
                .unwrap();
        }

        // Default: the worktree-bound session is reported, not
        // archived (hiding the session that tracks a checkout is a
        // deliberate choice).
        let outcome = store.archive_stale_before(5_000, false, 9_000).unwrap();
        assert_eq!(outcome.archived.len(), 1);
        assert_eq!(outcome.archived[0].session.id, plain.id);
        assert_eq!(outcome.skipped_worktree.len(), 1);
        assert_eq!(outcome.skipped_worktree[0].session.id, wt.id);
        assert!(!store.get(&wt.id).unwrap().unwrap().is_archived());

        // Explicit opt-in archives it; the worktree binding (and
        // the checkout on disk, which core never touches) stays.
        let outcome = store.archive_stale_before(5_000, true, 9_100).unwrap();
        assert_eq!(outcome.archived.len(), 1);
        assert!(outcome.skipped_worktree.is_empty());
        let after = store.get(&wt.id).unwrap().unwrap();
        assert!(after.is_archived());
        assert_eq!(after.worktree_branch.as_deref(), Some("boc/chat"));
        assert_eq!(after.project_path.as_deref(), Some("/wt/chat"));
    }

    #[test]
    fn prune_candidates_age_from_archived_at_not_updated_at() {
        let store = SessionStore::open_in_memory().unwrap();
        let old = store.create("archived long ago", None).unwrap();
        let recent = store.create("archived yesterday", None).unwrap();
        let active = store.create("still active", None).unwrap();
        let pinned = store.create("pinned", None).unwrap();
        for s in [&old, &recent] {
            store
                .append_message(&s.id, &Message::user("hello"))
                .unwrap();
        }
        // `recent` has an ancient updated_at but was only just
        // archived; `old` was archived long ago. Age follows the
        // archive time, so only `old` is a candidate at the cutoff.
        assert!(store.set_organization(&old.id, None, Some(1_000)).unwrap());
        assert!(store
            .set_organization(&recent.id, None, Some(9_000))
            .unwrap());
        assert!(store.set_pinned(&pinned.id, true).unwrap());
        {
            let conn = store.lock();
            conn.execute(
                "UPDATE sessions SET updated_at = 1 WHERE id = ?1",
                params![recent.id],
            )
            .unwrap();
            // Defence in depth: even a corrupt both-set row (the
            // invariant says impossible) is never a candidate.
            conn.execute(
                "UPDATE sessions SET pinned_at = 5, archived_at = 5 WHERE id = ?1",
                params![active.id],
            )
            .unwrap();
        }

        let candidates = store.prune_candidates(5_000).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].session.id, old.id);
        assert_eq!(candidates[0].message_count, 1);
        assert_eq!(candidates[0].usage_events, 0);
        assert!(!candidates[0].has_todos);
        // Preview is read-only, and a negative cutoff is refused.
        assert_eq!(store.list().unwrap().len(), 4);
        assert!(store.prune_candidates(-1).is_err());
        assert!(store.prune_archived_before(-1, false).is_err());
        assert_eq!(store.list().unwrap().len(), 4);
    }

    #[test]
    fn prune_deletes_only_old_archived_and_cascades() {
        let store = SessionStore::open_in_memory().unwrap();
        let old = store.create("old archived", None).unwrap();
        let older = store.create("older archived", None).unwrap();
        let recent = store.create("recently archived", None).unwrap();
        let active = store.create("active", None).unwrap();
        for s in [&old, &older, &recent, &active] {
            store
                .append_message(&s.id, &Message::user("keep?"))
                .unwrap();
        }
        store
            .set_todos(
                &old.id,
                &[TodoItem {
                    id: "t1".into(),
                    content: "leftover".into(),
                    status: TodoStatus::Pending,
                    priority: TodoPriority::Low,
                }],
            )
            .unwrap();
        store
            .record_usage(
                &old.id,
                "preset",
                "model",
                Usage {
                    prompt_tokens: Some(10),
                    completion_tokens: Some(5),
                    total_tokens: Some(15),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert!(store.set_organization(&old.id, None, Some(2_000)).unwrap());
        assert!(store
            .set_organization(&older.id, None, Some(1_000))
            .unwrap());
        assert!(store
            .set_organization(&recent.id, None, Some(9_000))
            .unwrap());

        let outcome = store.prune_archived_before(5_000, false).unwrap();
        // Oldest-archived first; counts describe what cascaded away.
        let titles: Vec<_> = outcome
            .pruned
            .iter()
            .map(|c| c.session.title.as_str())
            .collect();
        assert_eq!(titles, ["older archived", "old archived"]);
        assert_eq!(outcome.pruned_messages(), 2);
        assert!(outcome.skipped_worktree.is_empty());
        let old_candidate = &outcome.pruned[1];
        assert_eq!(old_candidate.usage_events, 1);
        assert!(old_candidate.has_todos);

        assert!(store.get(&old.id).unwrap().is_none());
        assert!(store.get(&older.id).unwrap().is_none());
        assert!(store.list_messages(&old.id).unwrap().is_empty());
        assert!(store.get_todos(&old.id).unwrap().is_empty());
        assert!(store.list_usage(Some(&old.id)).unwrap().is_empty());
        // Recently archived and active sessions are untouched.
        assert!(store.get(&recent.id).unwrap().is_some());
        assert!(store.get(&active.id).unwrap().is_some());
        // Pruning again at the same cutoff is a no-op.
        assert!(store
            .prune_archived_before(5_000, false)
            .unwrap()
            .pruned
            .is_empty());
    }

    #[test]
    fn prune_skips_worktree_bound_unless_included() {
        let store = SessionStore::open_in_memory().unwrap();
        let wt = store
            .create_worktree_session("worktree chat", "/wt/chat", "/repo", "boc/chat")
            .unwrap();
        let plain = store.create("plain archived", None).unwrap();
        store
            .append_message(&wt.id, &Message::user("in a worktree"))
            .unwrap();
        assert!(store.set_organization(&wt.id, None, Some(1_000)).unwrap());
        assert!(store
            .set_organization(&plain.id, None, Some(1_000))
            .unwrap());

        // Default: the worktree-bound session is reported, not deleted
        // (its checkout/branch tracking must not be orphaned silently).
        let outcome = store.prune_archived_before(5_000, false).unwrap();
        assert_eq!(outcome.pruned.len(), 1);
        assert_eq!(outcome.pruned[0].session.id, plain.id);
        assert_eq!(outcome.skipped_worktree.len(), 1);
        assert_eq!(outcome.skipped_worktree[0].session.id, wt.id);
        assert!(store.get(&wt.id).unwrap().is_some());

        // Explicit opt-in deletes the session row (core never touches
        // the checkout or branch on disk).
        let outcome = store.prune_archived_before(5_000, true).unwrap();
        assert_eq!(outcome.pruned.len(), 1);
        assert!(outcome.skipped_worktree.is_empty());
        assert!(store.get(&wt.id).unwrap().is_none());
    }

    #[test]
    fn library_stats_empty_library_is_all_zeroes() {
        let store = SessionStore::open_in_memory().unwrap();
        let stats = store.library_stats(1_000_000).unwrap();
        assert_eq!(stats.total, 0);
        assert_eq!(stats.active, 0);
        assert_eq!(stats.messages, 0);
        assert_eq!(stats.message_payload_bytes, 0);
        assert_eq!(stats.oldest_created_at, None);
        assert_eq!(stats.newest_updated_at, None);
        assert_eq!(stats.stale.len(), 3);
        assert!(stats.stale.iter().all(|b| b.sessions == 0));
        assert!(stats.archived_age.iter().all(|b| b.sessions == 0));
        assert!(stats.largest.is_empty());
        assert!(store.library_stats(-1).is_err());
    }

    #[test]
    fn library_stats_counts_buckets_and_largest() {
        const DAY: i64 = 86_400_000;
        let now = 400 * DAY;
        let store = SessionStore::open_in_memory().unwrap();
        let recent = store.create("recent work", None).unwrap();
        let stale = store.create("stale plain", None).unwrap();
        let stale_wt = store
            .create_worktree_session("stale worktree", "/wt/x", "/repo", "boc/x")
            .unwrap();
        let pinned = store.create("pinned old", None).unwrap();
        let archived = store.create("archived a while", None).unwrap();
        let archived_old = store.create("archived long ago", None).unwrap();
        let empty = store.create("empty session", None).unwrap();

        // The worktree session is the largest by stored payload;
        // the recent one carries a multi-byte character so byte
        // length (not char count) is what gets summed.
        let big = "x".repeat(500);
        let mut expected_bytes = 0i64;
        for (session, texts) in [
            (&recent, vec!["héllo", "again"]),
            (&stale, vec!["old"]),
            (&stale_wt, vec![big.as_str(), "more", "still more"]),
            (&pinned, vec!["keep"]),
            (&archived, vec!["done"]),
            (&archived_old, vec!["done ages ago"]),
        ] {
            for text in texts {
                let message = Message::user(text);
                expected_bytes += serde_json::to_string(&message).unwrap().len() as i64;
                store.append_message(&session.id, &message).unwrap();
            }
        }
        store
            .set_todos(
                &recent.id,
                &[TodoItem {
                    id: "t1".into(),
                    content: "leftover".into(),
                    status: TodoStatus::Pending,
                    priority: TodoPriority::Low,
                }],
            )
            .unwrap();
        store
            .record_usage(
                &recent.id,
                "preset",
                "model",
                Usage {
                    prompt_tokens: Some(10),
                    completion_tokens: Some(5),
                    total_tokens: Some(15),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        {
            let conn = store.lock();
            // (created, updated, pinned_at, archived_at), days ago.
            for (session, created, updated, pinned_at, archived_at) in [
                (&recent, 10, 2, None, None),
                (&stale, 100, 40, None, None),
                (&stale_wt, 300, 200, None, None),
                (&pinned, 300, 200, Some(now - 200 * DAY), None),
                // Archived 40 days ago after going quiet 300 days
                // ago: prune age is the archive clock, and it is
                // not a stale candidate however inactive it is.
                (&archived, 320, 300, None, Some(now - 40 * DAY)),
                (&archived_old, 390, 380, None, Some(now - 200 * DAY)),
                (&empty, 1, 1, None, None),
            ] {
                conn.execute(
                    "UPDATE sessions SET created_at = ?2, updated_at = ?3, \
                     pinned_at = ?4, archived_at = ?5 WHERE id = ?1",
                    params![
                        session.id,
                        now - created * DAY,
                        now - updated * DAY,
                        pinned_at,
                        archived_at
                    ],
                )
                .unwrap();
            }
        }

        let before = store.list().unwrap();
        let stats = store.library_stats(now).unwrap();
        assert_eq!(stats.total, 7);
        assert_eq!(stats.active, 5);
        assert_eq!(stats.pinned, 1);
        assert_eq!(stats.archived, 2);
        assert_eq!(stats.worktree_bound, 1);
        assert_eq!(stats.messages, 9);
        assert_eq!(stats.message_payload_bytes, expected_bytes);
        assert_eq!(stats.usage_events, 1);
        assert_eq!(stats.sessions_with_todos, 1);
        assert_eq!(stats.empty_sessions, 1);
        assert_eq!(stats.oldest_created_at, Some(now - 390 * DAY));
        assert_eq!(stats.newest_updated_at, Some(now - DAY));

        // Stale buckets are the archive-stale candidate shape:
        // pinned and already-archived sessions never count, and
        // the worktree-bound share is reported separately
        // because the bulk operation skips it by default.
        let stale_shape: Vec<_> = stats
            .stale
            .iter()
            .map(|b| (b.days, b.sessions, b.messages, b.worktree_bound))
            .collect();
        assert_eq!(stale_shape, [(30, 2, 4, 1), (90, 1, 3, 1), (180, 1, 3, 1)]);
        // Archived buckets age from archived_at, not updated_at.
        let archived_shape: Vec<_> = stats
            .archived_age
            .iter()
            .map(|b| (b.days, b.sessions, b.messages, b.worktree_bound))
            .collect();
        assert_eq!(
            archived_shape,
            [(30, 2, 2, 0), (90, 1, 1, 0), (180, 1, 1, 0)]
        );

        // Largest first by stored payload; the empty session is
        // not listed.
        assert_eq!(stats.largest.len(), 5);
        assert_eq!(stats.largest[0].session.id, stale_wt.id);
        assert_eq!(stats.largest[0].message_count, 3);
        assert!(stats.largest.iter().all(|s| s.session.id != empty.id));
        assert!(stats
            .largest
            .windows(2)
            .all(|w| w[0].payload_bytes >= w[1].payload_bytes));

        // Read-only: nothing moved.
        assert_eq!(store.list().unwrap(), before);
    }

    #[test]
    fn library_stats_bucket_boundaries_and_corrupt_row() {
        const DAY: i64 = 86_400_000;
        let now = 400 * DAY;
        let store = SessionStore::open_in_memory().unwrap();
        let exactly = store.create("exactly thirty", None).unwrap();
        let just_under = store.create("just under", None).unwrap();
        let future = store.create("from the future", None).unwrap();
        let corrupt = store.create("both pinned and archived", None).unwrap();
        for s in [&exactly, &just_under, &future, &corrupt] {
            store.append_message(&s.id, &Message::user("hi")).unwrap();
        }
        {
            let conn = store.lock();
            for (session, updated, pinned_at, archived_at) in [
                (&exactly, now - 30 * DAY, None, None),
                (&just_under, now - 30 * DAY + 1, None, None),
                (&future, now + DAY, None, None),
                // A row the invariant forbids (hand-edited DB):
                // counted in the raw totals, in neither bucket —
                // the same defence in depth as the bulk previews.
                (
                    &corrupt,
                    now - 300 * DAY,
                    Some(now - 300 * DAY),
                    Some(now - 300 * DAY),
                ),
            ] {
                conn.execute(
                    "UPDATE sessions SET updated_at = ?2, pinned_at = ?3, \
                     archived_at = ?4 WHERE id = ?1",
                    params![session.id, updated, pinned_at, archived_at],
                )
                .unwrap();
            }
        }
        let stats = store.library_stats(now).unwrap();
        assert_eq!(stats.total, 4);
        assert_eq!(stats.pinned, 1);
        assert_eq!(stats.archived, 1);
        assert_eq!(stats.stale[0].sessions, 1, "exactly 30 days counts");
        assert_eq!(stats.archived_age[0].sessions, 0);
        // Equal payloads order deterministically by title.
        let titles: Vec<_> = stats
            .largest
            .iter()
            .map(|s| s.session.title.as_str())
            .collect();
        assert_eq!(
            titles,
            [
                "both pinned and archived",
                "exactly thirty",
                "from the future",
                "just under"
            ]
        );
    }

    #[test]
    fn database_size_reports_free_pages_and_changes_nothing() {
        let path = temp_db();
        let store = SessionStore::open(&path).unwrap();
        let keep = store.create("keep me", None).unwrap();
        store
            .append_message(&keep.id, &Message::user("small"))
            .unwrap();
        let big = store.create("big and doomed", None).unwrap();
        for _ in 0..40 {
            store
                .append_message(&big.id, &Message::user("x".repeat(8192)))
                .unwrap();
        }
        assert!(store.delete(&big.id).unwrap());

        // Deleting freed pages inside the file; it did not
        // shrink the file. The preview says exactly that.
        let size = store.database_size().unwrap();
        assert!(size.page_size > 0);
        assert_eq!(size.database_bytes, size.page_size * size.page_count);
        assert!(size.freelist_count > 0, "deleted pages are free, not gone");
        assert_eq!(size.reclaimable_bytes, size.page_size * size.freelist_count);
        assert!(size.file_bytes.unwrap() > 0);
        // Read-only: a second look sees the identical shape.
        assert_eq!(store.database_size().unwrap(), size);
        assert_eq!(store.list().unwrap().len(), 1);
        drop(store);
        cleanup(&path);
    }

    #[test]
    fn compact_reclaims_space_and_preserves_everything_live() {
        let path = temp_db();
        let store = SessionStore::open(&path).unwrap();
        let keep = store.create("keep me", Some("/tmp/proj")).unwrap();
        store
            .append_message(&keep.id, &Message::user("findable needle"))
            .unwrap();
        store
            .set_todos(
                &keep.id,
                &[TodoItem {
                    id: "t1".into(),
                    content: "still here".into(),
                    status: TodoStatus::Pending,
                    priority: TodoPriority::Low,
                }],
            )
            .unwrap();
        store
            .record_usage(
                &keep.id,
                "preset",
                "model",
                Usage {
                    prompt_tokens: Some(10),
                    completion_tokens: Some(5),
                    total_tokens: Some(15),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        // A deleted session whose bytes must not survive the
        // rebuild: prune/delete alone leaves them in free pages.
        let marker = "BOC-DELETED-MARKER-7f3a9c";
        let doomed = store.create("doomed", None).unwrap();
        for _ in 0..40 {
            store
                .append_message(&doomed.id, &Message::user(marker.repeat(200)))
                .unwrap();
        }
        assert!(store.delete(&doomed.id).unwrap());
        let sessions_before = store.list().unwrap();

        let outcome = store.compact().unwrap();
        assert!(outcome.integrity_ok);
        assert_eq!(outcome.sessions, 1);
        assert_eq!(outcome.messages, 1);
        assert_eq!(outcome.after.freelist_count, 0);
        assert!(
            outcome.after.database_bytes < outcome.before.database_bytes,
            "compact must hand pages back: {:?} -> {:?}",
            outcome.before,
            outcome.after
        );
        assert_eq!(
            outcome.reclaimed_bytes(),
            outcome.before.database_bytes - outcome.after.database_bytes
        );
        assert!(outcome.after.file_bytes.unwrap() <= outcome.before.file_bytes.unwrap());

        // Everything live is exactly as it was.
        assert_eq!(store.list().unwrap(), sessions_before);
        assert_eq!(store.list_messages(&keep.id).unwrap().len(), 1);
        assert_eq!(store.get_todos(&keep.id).unwrap().len(), 1);
        assert_eq!(store.list_usage(Some(&keep.id)).unwrap().len(), 1);
        assert_eq!(store.search("needle", 10).unwrap().len(), 1);
        assert!(store.search(marker, 10).unwrap().is_empty());

        // The deleted marker is gone from the rebuilt file and
        // its WAL (backups/other copies are a different matter,
        // and the CLI says so).
        for suffix in ["", "-wal"] {
            let file = format!("{}{suffix}", path.display());
            if let Ok(bytes) = std::fs::read(&file) {
                assert!(
                    !bytes.windows(marker.len()).any(|w| w == marker.as_bytes()),
                    "deleted content survived compact in {file}"
                );
            }
        }
        drop(store);
        cleanup(&path);
    }

    #[test]
    fn compact_empty_and_in_memory_stores() {
        let store = SessionStore::open_in_memory().unwrap();
        let size = store.database_size().unwrap();
        assert_eq!(size.file_bytes, None);
        assert_eq!(size.wal_bytes, None);
        let outcome = store.compact().unwrap();
        assert!(outcome.integrity_ok);
        assert_eq!((outcome.sessions, outcome.messages), (0, 0));
        assert_eq!(outcome.after.freelist_count, 0);
        // Idempotent: compacting a compact database is a no-op
        // that still verifies.
        let again = store.compact().unwrap();
        assert!(again.integrity_ok);
        assert_eq!(again.reclaimed_bytes(), 0);
    }

    #[test]
    fn child_sessions_navigate_from_parent_and_stay_out_of_top_level() {
        // Round 246: children are real sessions under
        // a parent, excluded from list/stats (search
        // includes them labelled since round 274)
        // session counts and bulk candidates, deleted
        // with the parent, forkable to top-level.
        let store = SessionStore::open_in_memory().unwrap();
        let parent = store.create("parent", Some("/tmp/proj")).unwrap();
        store
            .append_message(&parent.id, &Message::user("delegate please"))
            .unwrap();
        let first = store
            .create_child_session(
                &parent.id,
                "@explore: find parser",
                Some("/tmp/proj"),
                "explore",
            )
            .unwrap();
        let second = store
            .create_child_session(&parent.id, "@scout: check docs", Some("/tmp/proj"), "scout")
            .unwrap();
        store
            .append_message(&first.id, &Message::user("unique-child-marker"))
            .unwrap();
        store
            .append_message(&first.id, &Message::assistant("found it"))
            .unwrap();
        assert!(first.is_child());
        assert_eq!(first.agent_name.as_deref(), Some("explore"));
        // Top-level surfaces exclude children.
        assert_eq!(store.list().unwrap().len(), 1);
        assert_eq!(store.list_with_message_counts().unwrap().len(), 1);
        assert_eq!(store.list_all().unwrap().len(), 3);
        // Round 274: search finds the child, labelled;
        // the top-level list above still excludes it.
        let child_hits = store.search("unique-child-marker", 10).unwrap();
        assert_eq!(child_hits.len(), 1);
        assert!(child_hits[0].is_child());
        assert_eq!(child_hits[0].session_id, first.id);
        assert_eq!(
            child_hits[0].parent_session_id.as_deref(),
            Some(parent.id.as_str())
        );
        assert_eq!(child_hits[0].parent_title.as_deref(), Some("parent"));
        assert_eq!(child_hits[0].agent_name.as_deref(), Some("explore"));
        let stats = store.library_stats(now_ms()).unwrap();
        assert_eq!(stats.total, 1);
        assert_eq!(stats.child_sessions, 2);
        assert_eq!(stats.messages, 3, "message totals include children");
        assert_eq!(store.detail(&parent.id).unwrap().unwrap().child_sessions, 2);
        // Sibling order is run order, with counts.
        let children = store.list_children(&parent.id).unwrap();
        assert_eq!(
            children
                .iter()
                .map(|c| c.session.id.as_str())
                .collect::<Vec<_>>(),
            [first.id.as_str(), second.id.as_str()]
        );
        assert_eq!(children[0].message_count, 2);
        assert!(store.list_children(&first.id).unwrap().is_empty());
        // Depth exactly one; unknown parent refused.
        assert!(store
            .create_child_session(&first.id, "grandchild", None, "task")
            .is_err());
        assert!(store
            .create_child_session("nope", "orphan", None, "task")
            .is_err());
        // Bulk candidates never name a child, even archived-old.
        store.set_archived(&second.id, true).unwrap();
        let far_future = now_ms() + 400 * 86_400_000;
        assert!(store
            .stale_candidates(far_future)
            .unwrap()
            .iter()
            .all(|c| !c.session.is_child()));
        assert!(store
            .prune_candidates(far_future)
            .unwrap()
            .iter()
            .all(|c| !c.session.is_child()));
        // Forking a child makes a continuable top-level copy.
        let forked = store.fork(&first.id, None, None).unwrap().unwrap();
        assert!(!forked.is_child());
        assert_eq!(store.list().unwrap().len(), 2);
        // Deleting the parent deletes its children, not the fork.
        assert!(store.delete(&parent.id).unwrap());
        assert!(store.get(&first.id).unwrap().is_none());
        assert!(store.get(&second.id).unwrap().is_none());
        assert!(store.get(&forked.id).unwrap().is_some());
    }

    #[test]
    fn search_finds_child_content_labelled_without_combining_parent() {
        // Round 274: child content is searchable, every
        // hit is labelled with its parent/agent, terms
        // never combine across parent and child, the
        // parent title is not child title text, stored
        // system messages stay excluded, and the
        // top-level list still excludes the child.
        let store = SessionStore::open_in_memory().unwrap();
        let parent = store.create("Parser parent", None).unwrap();
        store
            .append_message(&parent.id, &Message::user("parentonlyterm here"))
            .unwrap();
        let child = store
            .create_child_session(&parent.id, "@explore: hunt", None, "explore")
            .unwrap();
        store
            .append_message(&child.id, &Message::system("childsystemsecret"))
            .unwrap();
        store
            .append_message(&child.id, &Message::user("find childonlyterm"))
            .unwrap();
        store
            .append_message(&child.id, &Message::assistant("childonlyterm found"))
            .unwrap();
        assert_eq!(store.list().unwrap().len(), 1, "list stays top-level");
        let hits = store.search("childonlyterm", 10).unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|h| h.is_child()
            && h.session_id == child.id
            && h.parent_session_id.as_deref() == Some(parent.id.as_str())
            && h.parent_title.as_deref() == Some("Parser parent")
            && h.agent_name.as_deref() == Some("explore")));
        // AND is within one session: parent term + child
        // term matches neither session.
        assert!(store
            .search("parentonlyterm childonlyterm", 10)
            .unwrap()
            .is_empty());
        // Parent title alone hits the parent, not the child.
        let title_hits = store.search("Parser parent", 10).unwrap();
        assert!(title_hits.iter().all(|h| !h.is_child()));
        // Agent name is child title text.
        let agent_hits = store.search("explore", 10).unwrap();
        assert!(agent_hits
            .iter()
            .any(|h| h.is_child() && h.message_index.is_none()));
        // Stored system content is never searched.
        assert!(store.search("childsystemsecret", 10).unwrap().is_empty());
        // Archived child still found, flagged both ways.
        store.set_archived(&child.id, true).unwrap();
        let hits = store.search("childonlyterm", 10).unwrap();
        assert!(hits.iter().all(|h| h.archived && h.is_child()));
        // Older hit payloads without the child fields
        // read as top-level.
        let legacy: SessionSearchHit = serde_json::from_value(serde_json::json!({
            "session_id": "x", "title": "t", "project_path": null,
            "updated_at": 0, "message_index": null, "role": null,
            "snippet": "s", "match_count": 1
        }))
        .unwrap();
        assert!(!legacy.is_child());
        assert_eq!(legacy.parent_title, None);
    }

    #[test]
    fn session_summary_roundtrip_replace_and_cascade() {
        // Round 270.
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("T", None).unwrap();
        assert!(store.session_summary(&s.id).unwrap().is_none());
        let stored = store
            .set_session_summary(&s.id, "## Goal\nFix it", Some("inferway/qwen/s"), 4)
            .unwrap();
        assert_eq!(stored.message_count, 4);
        let read = store.session_summary(&s.id).unwrap().unwrap();
        assert_eq!(read.summary, "## Goal\nFix it");
        assert_eq!(read.model.as_deref(), Some("inferway/qwen/s"));
        // Replace keeps one row; empty refuses; missing session refuses.
        store.set_session_summary(&s.id, "newer", None, 9).unwrap();
        assert_eq!(
            store.session_summary(&s.id).unwrap().unwrap().summary,
            "newer"
        );
        assert!(store.set_session_summary(&s.id, "  ", None, 9).is_err());
        assert!(store.set_session_summary("missing", "x", None, 0).is_err());
        // Summarizing does not bump activity.
        assert_eq!(store.get(&s.id).unwrap().unwrap().updated_at, s.updated_at);
        // Deleting the session cascades the summary away.
        store.delete(&s.id).unwrap();
        assert!(store.session_summary(&s.id).unwrap().is_none());
    }
}
