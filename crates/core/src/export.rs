//! Session export / import: the transcript as Markdown (human) or
//! JSON (machine, round-trippable), plus a validating importer for
//! the JSON form so an export is also a backup you can restore.
//!
//! This rendering used to live only in the Tauri shell, where the
//! dev VM cannot compile it — so its tests never actually ran here
//! and the CLI had no export at all. It lives in core now: the
//! shell's native save dialog and `boc sessions export` render
//! byte-identical files, and every line is unit-tested headlessly.
//!
//! Import honesty/safety rules (an export file may come from
//! someone else):
//! - Only this app's own JSON envelope (`format` + `version: 1`)
//!   imports; a Markdown export is for reading, not restoring, and
//!   says so instead of failing with a JSON parse error.
//! - Sizes are capped before anything is stored (file, message
//!   count, per-message content, tool calls); image attachments go
//!   through the same magic-byte validation as a live attach.
//! - System messages are **dropped** (and counted): a stored system
//!   message in a shared file must not become silent instructions
//!   for the next turn. Compaction summaries are user-role, so a
//!   compacted session still restores its summary.
//! - The project/worktree binding is dropped unless the caller
//!   explicitly keeps it — a file must not quietly point the next
//!   turn's tools at a folder of its choosing.
//! - The imported session gets a fresh id and an `(imported)` title
//!   suffix; recorded token usage is not in the export and is never
//!   fabricated on import.
//! - Round 271: the stored session summary (the hidden
//!   `summary` agent's explicit job) travels too — a section
//!   in Markdown, a `summary` object in JSON, restored on
//!   import/backup-restore and copied by a full fork (never
//!   a truncated one: it would describe messages the branch
//!   does not contain). On import it is untrusted text like
//!   everything else in the file: capped at the stored
//!   summary limit, re-sanitized, counts/timestamps
//!   validated, and it is display-only — never fed to a
//!   model as instructions. Older exports without it
//!   import exactly as before.
//! - Round 359: `--sanitize` export redacts transcript/file
//!   data (title, project/worktree paths, message/reasoning/
//!   tool-result text, tool arguments, image data and names,
//!   task contents, summary text) keeping only structure:
//!   roles, tool names, counts, char lengths, timestamps.
//!   A sanitized JSON export is marked `"sanitized": true`
//!   and import refuses it — it is for sharing a shape, not
//!   restoring a session.
//! - Duplicate skipping is opt-in (`--skip-duplicates`): an import
//!   whose title (ignoring `(imported)` suffixes), messages and
//!   task list exactly match a stored session is skipped instead
//!   of copied again, so re-restoring a backup is idempotent.
//!   Empty sessions are never treated as duplicates — two blank
//!   sessions are indistinguishable, and guessing would lose one.
//! - The same exact-match rule powers the read-only duplicate
//!   finder (`find_duplicate_groups`, `boc sessions dedupe`):
//!   groups of copies already in the library, a suggested keeper
//!   per group, and warnings for metadata a copy carries that
//!   the keeper does not. The finder itself is read-only; the
//!   opt-in follow-up (`archive_duplicate_copies`) archives
//!   redundant copies — reversible, nothing deleted — and
//!   skips pinned, worktree-bound and already-archived copies.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use anyhow::Result;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::sessions::{Session, SessionStore, SessionSummary};
use crate::todos::{normalize_todos, render_todos, TodoItem};
use crate::types::{valid_message_id, validate_image_attachments, Message, Role};

/// Envelope marker written by [`render_session_json`].
pub const EXPORT_FORMAT: &str = "better-opencode-session";
/// Envelope version written and accepted by this build.
pub const EXPORT_VERSION: u64 = 1;
/// Largest import file accepted (bytes). A transcript with several
/// 10 MiB image messages is legitimate; unbounded is not.
pub const MAX_IMPORT_BYTES: usize = 64 * 1024 * 1024;
/// Most messages one import may carry.
pub const MAX_IMPORT_MESSAGES: usize = 10_000;
/// Per-message content cap (chars) on import.
pub const MAX_IMPORT_CONTENT_CHARS: usize = 4 * 1024 * 1024;
/// Tool calls per message cap on import.
pub const MAX_IMPORT_TOOL_CALLS: usize = 64;

/// Which rendering an export uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Json,
}

impl ExportFormat {
    /// `"markdown"` (also `"md"`, empty, or absent) or `"json"`.
    pub fn parse(format: Option<&str>) -> std::result::Result<Self, String> {
        match format.map(|f| f.trim().to_ascii_lowercase()).as_deref() {
            None | Some("") | Some("markdown") | Some("md") => Ok(ExportFormat::Markdown),
            Some("json") => Ok(ExportFormat::Json),
            Some(other) => Err(format!(
                "Unknown export format: {other} (use \"markdown\" or \"json\")"
            )),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ExportFormat::Markdown => "markdown",
            ExportFormat::Json => "json",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            ExportFormat::Markdown => "md",
            ExportFormat::Json => "json",
        }
    }

    /// Save-dialog filter label.
    pub fn filter_name(&self) -> &'static str {
        match self {
            ExportFormat::Markdown => "Markdown",
            ExportFormat::Json => "JSON",
        }
    }
}

/// Append `.<extension>` unless the path already ends with it
/// (case-insensitive), so a save dialog never writes Markdown into
/// a `.txt` name silently.
pub fn ensure_extension(path: PathBuf, extension: &str) -> PathBuf {
    let has = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(extension));
    if has {
        path
    } else {
        let mut name = path.into_os_string();
        name.push(".");
        name.push(extension);
        PathBuf::from(name)
    }
}

/// Suggested export file name: slugified title (unicode
/// alphanumerics, `-`/`_`; everything else becomes `-`, runs
/// collapsed, capped at 60 chars) plus a short session-id suffix so
/// same-titled sessions do not collide. Never a path: no separators
/// survive.
pub fn export_file_name(title: &str, session_id: &str, extension: &str) -> String {
    let mut slug = String::new();
    for ch in title.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            slug.push(ch);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.chars().count() >= 60 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "session" } else { slug };
    let short_id: String = session_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    if short_id.is_empty() {
        format!("{slug}.{extension}")
    } else {
        format!("{slug}-{short_id}.{extension}")
    }
}

fn format_timestamp_ms(ms: i64) -> String {
    crate::time::format_datetime_utc(ms).unwrap_or_else(|| ms.to_string())
}

/// Markdown fence longer than any backtick run in `content`, so tool
/// output containing ``` cannot break out of its block.
fn fence_for(content: &str) -> String {
    let mut longest = 0usize;
    let mut run = 0usize;
    for ch in content.chars() {
        if ch == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

/// Human-readable transcript: metadata header, then one section per
/// message; tool calls as fenced JSON arguments, tool results fenced
/// verbatim. Message content is reproduced exactly as stored.
pub fn render_session_markdown(
    session: &Session,
    messages: &[Message],
    todos: &[TodoItem],
    summary: Option<&SessionSummary>,
    exported_at: &str,
) -> String {
    render_session_markdown_inner(session, messages, todos, summary, exported_at, false)
}

fn render_session_markdown_inner(
    session: &Session,
    messages: &[Message],
    todos: &[TodoItem],
    summary: Option<&SessionSummary>,
    exported_at: &str,
    sanitized: bool,
) -> String {
    let title: String = session
        .title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut out = format!("# {}\n\n", title.trim());
    out.push_str(&format!("- Session: {}\n", session.id));
    out.push_str(&format!(
        "- Created: {}\n",
        format_timestamp_ms(session.created_at)
    ));
    out.push_str(&format!(
        "- Updated: {}\n",
        format_timestamp_ms(session.updated_at)
    ));
    out.push_str(&format!("- Exported: {exported_at}\n"));
    if sanitized {
        out.push_str("- Sanitized: yes (transcript and file data redacted)\n");
    }
    if let Some(project) = session.project_path.as_deref().filter(|p| !p.is_empty()) {
        out.push_str(&format!("- Project: {project}\n"));
    }
    if let (Some(repo), Some(branch)) = (&session.worktree_repo, &session.worktree_branch) {
        out.push_str(&format!("- Worktree: {branch} (repo {repo})\n"));
    }
    if session.is_pinned() {
        out.push_str("- Pinned: yes\n");
    }
    if session.is_archived() {
        out.push_str("- Archived: yes\n");
    }
    if let Some(parent) = &session.parent_session_id {
        out.push_str(&format!("- Parent session: {parent}\n"));
    }
    if let Some(agent) = &session.agent_name {
        out.push_str(&format!("- Subagent: @{agent}\n"));
    }
    out.push_str(&format!("- Messages: {}\n", messages.len()));
    if let Some(summary) = summary {
        // Round 271: the stored session summary, with
        // its provenance; stale is named, never hidden.
        let stale = summary.message_count != messages.len() as i64;
        out.push_str("\n## Session summary\n\n");
        out.push_str(&format!(
            "_Generated {} by {} covering {} message(s){}._\n\n",
            format_timestamp_ms(summary.updated_at),
            summary
                .model
                .as_deref()
                .map(|m| m
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect::<String>())
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| "an unrecorded model".to_string()),
            summary.message_count,
            if stale {
                " — stale: the session changed since"
            } else {
                ""
            },
        ));
        out.push_str(&summary.summary);
        out.push('\n');
    }
    if !todos.is_empty() {
        out.push_str(&format!("\n## Task list\n\n{}\n", render_todos(todos)));
    }
    if messages.is_empty() {
        out.push_str("\n_(no messages)_\n");
        return out;
    }
    for message in messages {
        let heading = match message.role {
            Role::System => "System".to_string(),
            Role::User => "User".to_string(),
            Role::Assistant => "Assistant".to_string(),
            Role::Tool => match message.tool_call_id.as_deref() {
                Some(id) => format!("Tool result ({id})"),
                None => "Tool result".to_string(),
            },
        };
        out.push_str(&format!("\n---\n\n## {heading}\n"));
        for image in &message.images {
            // Placeholder only: base64 in a Markdown export would
            // be megabytes of noise (JSON export keeps the data).
            out.push_str(&format!("\n_[image attached: {}]_\n", image.label()));
        }
        if let Some(reasoning) = message
            .reasoning
            .as_deref()
            .filter(|r| !r.trim().is_empty())
        {
            // Round 87: thinking travels with the export, folded
            // away like in the app. Fenced, so reasoning that
            // contains markup cannot break out of the details
            // block or pose as transcript structure.
            let fence = fence_for(reasoning);
            out.push_str(&format!(
                "\n<details><summary>Thinking</summary>\n\n{fence}\n{reasoning}\n{fence}\n\n</details>\n"
            ));
        }
        if !message.content.is_empty() {
            if message.role == Role::Tool {
                let fence = fence_for(&message.content);
                out.push_str(&format!("\n{fence}\n{}\n{fence}\n", message.content));
            } else {
                out.push_str(&format!("\n{}\n", message.content));
            }
        }
        for call in &message.tool_calls {
            let args = serde_json::to_string_pretty(&call.arguments)
                .unwrap_or_else(|_| call.arguments.to_string());
            let fence = fence_for(&args);
            out.push_str(&format!(
                "\n### Tool call: {} ({})\n\n{fence}json\n{args}\n{fence}\n",
                call.name, call.id
            ));
        }
    }
    out
}

/// Machine-readable transcript. `messages` use core's own serde shape
/// (same as `list_messages`), so the file round-trips through core
/// types — and through [`parse_session_export`] / [`import_session`];
/// timestamps are given both as RFC 3339 UTC and epoch ms.
pub fn render_session_json(
    session: &Session,
    messages: &[Message],
    todos: &[TodoItem],
    summary: Option<&SessionSummary>,
    exported_at: &str,
) -> std::result::Result<String, String> {
    render_session_json_inner(session, messages, todos, summary, exported_at, false)
}

fn render_session_json_inner(
    session: &Session,
    messages: &[Message],
    todos: &[TodoItem],
    summary: Option<&SessionSummary>,
    exported_at: &str,
    sanitized: bool,
) -> std::result::Result<String, String> {
    let mut value = json!({
        "format": EXPORT_FORMAT,
        "version": EXPORT_VERSION,
        "exported_at": exported_at,
        "session": {
            "id": session.id,
            "title": session.title,
            "project_path": session.project_path,
            "worktree_repo": session.worktree_repo,
            "worktree_branch": session.worktree_branch,
            "created_at": format_timestamp_ms(session.created_at),
            "updated_at": format_timestamp_ms(session.updated_at),
            "created_at_ms": session.created_at,
            "updated_at_ms": session.updated_at,
            "pinned_at_ms": session.pinned_at,
            "archived_at_ms": session.archived_at,
            "parent_session_id": session.parent_session_id,
            "agent_name": session.agent_name,
        },
        "messages": messages,
        "todos": todos,
        // Round 271: null when none was generated;
        // older exports simply lack the field.
        "summary": summary.map(|summary| json!({
            "summary": summary.summary,
            "model": summary.model,
            "message_count": summary.message_count,
            "updated_at": format_timestamp_ms(summary.updated_at),
            "updated_at_ms": summary.updated_at,
            "stale": summary.message_count != messages.len() as i64,
        })),
    });
    if sanitized {
        value["sanitized"] = json!(true);
    }
    serde_json::to_string_pretty(&value)
        .map(|text| format!("{text}\n"))
        .map_err(|e| format!("could not render session as JSON: {e}"))
}

fn redacted_chars(text: &str) -> String {
    format!("[redacted: {} chars]", text.chars().count())
}

/// Round 359: redact transcript/file data for a shareable
/// export, keeping structure only (roles, tool names,
/// tool-call ids, timestamps, counts, char lengths, todo
/// status/priority, summary model; round 382 message IDs
/// are dropped — they correlate with custom-tool logs).
/// Title, project/worktree paths and branch,
/// parent/agent labels, message/reasoning/tool-result text,
/// tool arguments, image data/names, task contents and the
/// summary text never survive.
fn sanitize_export_parts(
    session: &Session,
    messages: &[Message],
    todos: &[TodoItem],
    summary: Option<&SessionSummary>,
) -> (Session, Vec<Message>, Vec<TodoItem>, Option<SessionSummary>) {
    let mut session = session.clone();
    session.title = "[redacted title]".to_string();
    session.project_path = None;
    session.worktree_repo = None;
    session.worktree_branch = None;
    session.parent_session_id = None;
    if session.agent_name.is_some() {
        session.agent_name = Some("[redacted agent]".to_string());
    }
    let messages = messages
        .iter()
        .map(|message| {
            let mut message = message.clone();
            // Round 382: message IDs correlate with
            // custom-tool context logs; a sanitized
            // export carries none.
            message.id = None;
            let images = message.images.len();
            message.images.clear();
            message.content = if images > 0 {
                format!(
                    "[redacted: {} chars; {} image(s) omitted]",
                    message.content.chars().count(),
                    images
                )
            } else if message.content.is_empty() {
                String::new()
            } else {
                redacted_chars(&message.content)
            };
            if let Some(reasoning) = &message.reasoning {
                message.reasoning = Some(redacted_chars(reasoning));
            }
            for call in &mut message.tool_calls {
                call.arguments = json!({ "redacted": true });
            }
            message
        })
        .collect();
    let todos = todos
        .iter()
        .map(|todo| {
            let mut todo = todo.clone();
            todo.content = redacted_chars(&todo.content);
            todo
        })
        .collect();
    let summary = summary.map(|summary| {
        let mut summary = summary.clone();
        summary.summary = redacted_chars(&summary.summary);
        summary
    });
    (session, messages, todos, summary)
}

/// Render one stored session in `format`. `Ok(None)` when the
/// session does not exist. Returns the session, the rendered text,
/// and the message count (for caller summaries).
pub fn export_from_store(
    store: &SessionStore,
    session_id: &str,
    format: ExportFormat,
    exported_at: &str,
) -> Result<Option<(Session, String, usize)>> {
    export_from_store_with_options(store, session_id, format, exported_at, false)
}

/// [`export_from_store`] with round-359 `--sanitize`: when
/// `sanitize` is true the rendered text (and the returned
/// session, so callers cannot echo its title) is redacted.
pub fn export_from_store_with_options(
    store: &SessionStore,
    session_id: &str,
    format: ExportFormat,
    exported_at: &str,
    sanitize: bool,
) -> Result<Option<(Session, String, usize)>> {
    let Some(session) = store.get(session_id)? else {
        return Ok(None);
    };
    let messages = store.list_messages(session_id)?;
    let todos = store.get_todos(session_id)?;
    let summary = store.session_summary(session_id)?;
    let count = messages.len();
    let (session, messages, todos, summary) = if sanitize {
        sanitize_export_parts(&session, &messages, &todos, summary.as_ref())
    } else {
        (session, messages, todos, summary)
    };
    let text = match format {
        ExportFormat::Json => render_session_json_inner(
            &session,
            &messages,
            &todos,
            summary.as_ref(),
            exported_at,
            sanitize,
        )
        .map_err(anyhow::Error::msg)?,
        ExportFormat::Markdown => render_session_markdown_inner(
            &session,
            &messages,
            &todos,
            summary.as_ref(),
            exported_at,
            sanitize,
        ),
    };
    Ok(Some((session, text, count)))
}

/// A validated import, ready to store. System messages have already
/// been dropped (see module docs); `dropped_system_messages` says
/// how many, so the caller can report it instead of hiding it.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedSession {
    pub title: String,
    pub project_path: Option<String>,
    pub worktree_repo: Option<String>,
    pub worktree_branch: Option<String>,
    /// Pin/archive organisation carried by the export, restored
    /// as-is so a backup restore keeps the library's shape.
    /// Absent in older exports = active, unpinned.
    pub pinned_at: Option<i64>,
    pub archived_at: Option<i64>,
    /// Round 246: id this session had in the source
    /// library (backup restore maps parent links
    /// through it); `None` in older exports.
    pub source_id: Option<String>,
    /// Round 246: source-library parent id when this
    /// was a subagent child session. A single import
    /// drops the link (top-level, agent label kept);
    /// a backup restore relinks when the parent is
    /// in the same backup.
    pub parent_source_id: Option<String>,
    /// Round 246: subagent name label, when present.
    pub agent_name: Option<String>,
    pub messages: Vec<Message>,
    pub todos: Vec<TodoItem>,
    /// Round 271: stored session summary carried by
    /// the export, validated/sanitized on parse;
    /// `None` in older exports.
    pub summary: Option<SessionSummary>,
    pub dropped_system_messages: usize,
}

#[derive(Debug, Deserialize)]
struct ExportEnvelope {
    format: Option<String>,
    version: Option<u64>,
    #[serde(default)]
    sanitized: Option<serde_json::Value>,
    session: Option<ExportedSessionMeta>,
    #[serde(default)]
    messages: Vec<Message>,
    #[serde(default)]
    todos: Vec<TodoItem>,
    #[serde(default)]
    summary: Option<ExportedSummary>,
}

/// Round 271: the export's `summary` object.
/// Every field is optional at the serde layer so
/// a malformed one is refused by name below
/// instead of a bare parse error.
#[derive(Debug, Deserialize)]
struct ExportedSummary {
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    message_count: Option<i64>,
    #[serde(default)]
    updated_at_ms: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct ExportedSessionMeta {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    project_path: Option<String>,
    #[serde(default)]
    worktree_repo: Option<String>,
    #[serde(default)]
    worktree_branch: Option<String>,
    #[serde(default)]
    pinned_at_ms: Option<i64>,
    #[serde(default)]
    archived_at_ms: Option<i64>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    parent_session_id: Option<String>,
    #[serde(default)]
    agent_name: Option<String>,
}

fn clean_meta(value: Option<String>) -> Option<String> {
    value
        .map(|v| {
            v.chars()
                .filter(|c| !c.is_control())
                .take(1024)
                .collect::<String>()
                .trim()
                .to_string()
        })
        .filter(|v| !v.is_empty())
}

/// Parse and validate a JSON session export. Nothing is stored
/// here; see [`import_session`]. Every rejection names the problem
/// (wrong format, newer version, cap exceeded, bad image) rather
/// than a bare parse error where that can be helped.
pub fn parse_session_export(text: &str) -> std::result::Result<ImportedSession, String> {
    if text.len() > MAX_IMPORT_BYTES {
        return Err(format!(
            "import file is {} bytes; the limit is {MAX_IMPORT_BYTES} bytes (64 MiB)",
            text.len()
        ));
    }
    let trimmed = text.trim_start();
    if !trimmed.starts_with('{') {
        return Err(
            "not a session export: expected the JSON form (`boc sessions export <id> \
             --format json`); a Markdown export is for reading and cannot be imported"
                .to_string(),
        );
    }
    let envelope: ExportEnvelope = serde_json::from_str(text)
        .map_err(|e| format!("could not parse session export JSON: {e}"))?;
    match envelope.format.as_deref() {
        Some(EXPORT_FORMAT) => {}
        Some(other) => {
            return Err(format!(
                "not a Better OpenCode session export (format {other:?}, \
                 expected {EXPORT_FORMAT:?})"
            ))
        }
        None => {
            return Err(format!(
                "not a Better OpenCode session export (no \"format\" field, \
                 expected {EXPORT_FORMAT:?})"
            ))
        }
    }
    match envelope.version {
        Some(EXPORT_VERSION) => {}
        Some(v) => {
            return Err(format!(
                "session export version {v} is not supported by this build \
                 (it reads version {EXPORT_VERSION})"
            ))
        }
        None => return Err("session export has no \"version\" field".to_string()),
    }
    if matches!(&envelope.sanitized, Some(v) if *v != serde_json::Value::Bool(false)) {
        return Err(
            "sanitized session export cannot be imported (transcript data was redacted); \
             export without --sanitize for a restorable backup"
                .to_string(),
        );
    }
    if envelope.messages.len() > MAX_IMPORT_MESSAGES {
        return Err(format!(
            "session export has {} messages; the import limit is {MAX_IMPORT_MESSAGES}",
            envelope.messages.len()
        ));
    }
    let meta = envelope.session.unwrap_or(ExportedSessionMeta {
        title: None,
        project_path: None,
        worktree_repo: None,
        worktree_branch: None,
        pinned_at_ms: None,
        archived_at_ms: None,
        id: None,
        parent_session_id: None,
        agent_name: None,
    });
    // Pin/archive state is untrusted input like everything else
    // in the file: never both (the store invariant), never a
    // negative timestamp.
    if meta.pinned_at_ms.is_some() && meta.archived_at_ms.is_some() {
        return Err("session export is both pinned and archived; refusing to import".to_string());
    }
    if meta.pinned_at_ms.is_some_and(|t| t < 0) || meta.archived_at_ms.is_some_and(|t| t < 0) {
        return Err(
            "session export has a negative pin/archive timestamp; refusing to import".to_string(),
        );
    }
    let title = clean_meta(meta.title)
        .map(|t| t.chars().take(500).collect::<String>())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "Imported session".to_string());
    let mut messages = Vec::with_capacity(envelope.messages.len());
    let mut dropped_system_messages = 0usize;
    let mut seen_message_ids: HashSet<String> = HashSet::new();
    for (index, message) in envelope.messages.into_iter().enumerate() {
        if message.role == Role::System {
            dropped_system_messages += 1;
            continue;
        }
        if message.content.chars().count() > MAX_IMPORT_CONTENT_CHARS {
            return Err(format!(
                "message {} is over {MAX_IMPORT_CONTENT_CHARS} chars; refusing to import",
                index + 1
            ));
        }
        // Round 87: reasoning is stored text like content, so
        // the same per-message cap applies; and it only ever
        // belongs to an assistant message — a user/tool row
        // carrying one is normalised away, never rendered as
        // the model's thinking.
        let mut message = message;
        if message.role != Role::Assistant {
            message.reasoning = None;
        }
        // Round 382: a message ID is untrusted
        // metadata on import. Only a valid,
        // first-seen assistant ID survives;
        // malformed, duplicate or non-assistant
        // IDs normalise away (the loop assigns a
        // fresh one to the next assistant step),
        // never echoed or stored as-is.
        let keep_id = message.role == Role::Assistant
            && message.id.as_deref().is_some_and(valid_message_id)
            && seen_message_ids.insert(message.id.clone().expect("valid id present"));
        if !keep_id {
            message.id = None;
        }
        if message
            .reasoning
            .as_deref()
            .is_some_and(|r| r.chars().count() > MAX_IMPORT_CONTENT_CHARS)
        {
            return Err(format!(
                "message {} reasoning is over {MAX_IMPORT_CONTENT_CHARS} chars; refusing to import",
                index + 1
            ));
        }
        if message.tool_calls.len() > MAX_IMPORT_TOOL_CALLS {
            return Err(format!(
                "message {} has {} tool calls; the import limit is {MAX_IMPORT_TOOL_CALLS}",
                index + 1,
                message.tool_calls.len()
            ));
        }
        validate_image_attachments(&message.images)
            .map_err(|e| format!("message {}: {e}", index + 1))?;
        messages.push(message);
    }
    // Round 271: the summary is untrusted text —
    // a legit export carries at most the stored
    // cap, so anything larger, empty, or with
    // missing/negative provenance is refused by
    // name rather than silently truncated/dropped.
    let summary = match envelope.summary {
        None => None,
        Some(raw) => {
            let text = raw.summary.unwrap_or_default();
            if text.chars().count() > crate::small_model::MAX_SESSION_SUMMARY_CHARS {
                return Err(format!(
                    "session summary is over {} chars; refusing to import",
                    crate::small_model::MAX_SESSION_SUMMARY_CHARS
                ));
            }
            let Some(text) = crate::small_model::sanitize_session_summary(&text) else {
                return Err(
                    "session export carries an empty session summary; refusing to import"
                        .to_string(),
                );
            };
            let (Some(message_count), Some(updated_at)) = (raw.message_count, raw.updated_at_ms)
            else {
                return Err(
                    "session summary is missing message_count/updated_at_ms;                      refusing to import"
                        .to_string(),
                );
            };
            if message_count < 0 || message_count > MAX_IMPORT_MESSAGES as i64 {
                return Err(
                    "session summary message_count is out of range; refusing to import".to_string(),
                );
            }
            if updated_at < 0 {
                return Err(
                    "session summary has a negative timestamp; refusing to import".to_string(),
                );
            }
            Some(SessionSummary {
                summary: text,
                model: clean_meta(raw.model),
                message_count,
                updated_at,
            })
        }
    };
    let todos = if envelope.todos.is_empty() {
        Vec::new()
    } else {
        normalize_todos(envelope.todos)
            .map_err(|e| format!("invalid task list in session export: {e}"))?
    };
    Ok(ImportedSession {
        title,
        project_path: clean_meta(meta.project_path),
        worktree_repo: clean_meta(meta.worktree_repo),
        worktree_branch: clean_meta(meta.worktree_branch),
        pinned_at: meta.pinned_at_ms,
        archived_at: meta.archived_at_ms,
        source_id: clean_meta(meta.id),
        parent_source_id: clean_meta(meta.parent_session_id),
        agent_name: clean_meta(meta.agent_name).filter(|a| a.chars().count() <= 64),
        messages,
        todos,
        summary,
        dropped_system_messages,
    })
}

/// What an import stored, for caller summaries.
#[derive(Debug, Clone)]
pub struct ImportOutcome {
    pub session: Session,
    pub message_count: usize,
    pub dropped_system_messages: usize,
    /// The project path the file carried but the caller did not
    /// keep (so the UI/CLI can say it was dropped, and how to keep
    /// it). `None` when kept, when the file had none, or when a
    /// `--directory` binding names that same folder.
    pub dropped_project_path: Option<String>,
    /// Round 363: the directory the caller explicitly bound the
    /// imported session to (`session import --directory`), as
    /// stored. `None` for the drop/keep bindings, so existing
    /// reports are unchanged.
    pub bound_directory: Option<String>,
    /// Round 271: a stored session summary was
    /// restored with the session.
    pub has_summary: bool,
}

/// A stored session an import exactly duplicates (see
/// [`find_duplicate_session`]), for caller summaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateMatch {
    pub session_id: String,
    pub title: String,
    pub message_count: usize,
}

/// What an import attempt did: stored a new session, or skipped
/// because an exact duplicate is already in the library.
#[derive(Debug, Clone)]
pub enum ImportAttempt {
    Imported(Box<ImportOutcome>),
    SkippedDuplicate(DuplicateMatch),
}

/// Title with trailing `(imported)` suffixes removed, so an
/// original, its first import and a re-import of that import all
/// compare equal. Only the exact suffix this module adds counts.
fn duplicate_title_key(title: &str) -> &str {
    let mut key = title.trim_end();
    while let Some(stripped) = key.strip_suffix("(imported)") {
        key = stripped.trim_end();
    }
    key
}

/// Summaries count as the same when text, model
/// and covered-message count match; the
/// generation timestamp is bookkeeping (a
/// regenerated identical summary is the same
/// summary). Round 271.
fn same_summary(a: Option<&SessionSummary>, b: Option<&SessionSummary>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.summary == b.summary && a.model == b.model && a.message_count == b.message_count
        }
        _ => false,
    }
}

/// Find a stored session that `imported` exactly duplicates:
/// same title ignoring `(imported)` suffixes, same messages
/// (stored system messages ignored, matching what import drops),
/// same task list (content/status/priority; todo ids are
/// bookkeeping, not content) and same session summary
/// (round 271 — an import carrying a summary the stored
/// copy lacks is not an exact duplicate, so skipping can
/// never lose it). Id, timestamps, pin/archive state
/// and project/worktree binding are deliberately ignored — the
/// same transcript restored unbound, or pinned after restoring,
/// is still the same transcript. An import with no messages and
/// no task list never matches: blank sessions cannot be told
/// apart, so they always import.
pub fn find_duplicate_session(
    store: &SessionStore,
    imported: &ImportedSession,
) -> Result<Option<DuplicateMatch>> {
    if imported.messages.is_empty() && imported.todos.is_empty() && imported.summary.is_none() {
        return Ok(None);
    }
    let wanted_title = duplicate_title_key(&imported.title);
    // Round 246: a child import duplicates against
    // child sessions too (they are out of `list()`),
    // so a second backup restore can skip it.
    let candidates = if imported.parent_source_id.is_some() {
        store.list_all()?
    } else {
        store.list()?
    };
    for session in candidates {
        if duplicate_title_key(&session.title) != wanted_title {
            continue;
        }
        let stored: Vec<Message> = store
            .list_messages(&session.id)?
            .into_iter()
            .filter(|m| m.role != Role::System)
            .collect();
        if stored != imported.messages {
            continue;
        }
        let todos = store.get_todos(&session.id)?;
        if !same_todos(&todos, &imported.todos) {
            continue;
        }
        let stored_summary = store.session_summary(&session.id)?;
        if !same_summary(stored_summary.as_ref(), imported.summary.as_ref()) {
            continue;
        }
        return Ok(Some(DuplicateMatch {
            session_id: session.id,
            title: session.title,
            message_count: stored.len(),
        }));
    }
    Ok(None)
}

/// Task lists count as the same when content, status and
/// priority match item for item; todo ids are bookkeeping a
/// restore may reassign, not content.
fn same_todos(a: &[TodoItem], b: &[TodoItem]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.content == y.content && x.status == y.status && x.priority == y.priority
        })
}

/// One member of a [`DuplicateGroup`], with the metadata the
/// exact-match rule deliberately ignores — because that metadata
/// is exactly what deleting this copy would lose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroupMember {
    pub session: Session,
    /// Non-system messages (the transcript that was matched).
    pub message_count: usize,
    /// Stored system messages, ignored by the match (import
    /// drops them) but reported: a copy carrying some the
    /// keeper lacks is not a byte-identical row.
    pub system_message_count: usize,
    pub todo_count: usize,
    /// Recorded usage events; deleting the session cascades
    /// them away, and a restore never fabricates them back.
    pub usage_events: usize,
    /// Round 286: recorded tool outcomes owned by
    /// this copy; same cascade/restore shape as
    /// usage, so the delete step guards them too.
    pub tool_events: usize,
    /// Round 271: stored session summary, when
    /// this copy has one — metadata a keeper
    /// without it does not duplicate.
    pub summary: Option<SessionSummary>,
    /// Stored message-payload bytes (see
    /// [`SessionStore::message_payload_bytes`]).
    pub payload_bytes: i64,
    /// True for the one suggested keeper (first member).
    pub suggested_keeper: bool,
    /// Why this member is the suggested keeper; empty for the
    /// other copies. A suggestion, never an action.
    pub keeper_reasons: Vec<String>,
}

/// Two or more stored sessions that exactly duplicate each
/// other under the [`find_duplicate_session`] rule: same title
/// ignoring `(imported)` suffixes, same non-system messages,
/// same task list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroup {
    /// Title with `(imported)` suffixes removed.
    pub title: String,
    pub message_count: usize,
    pub todo_count: usize,
    /// Suggested keeper first, then oldest copy first.
    pub members: Vec<DuplicateGroupMember>,
    /// What a non-keeper copy carries that the keeper does not
    /// (a pin, a project/worktree binding, usage history,
    /// system messages, a different archive state) — review
    /// these before deleting anything by hand.
    pub warnings: Vec<String>,
}

impl DuplicateGroup {
    /// Copies beyond the suggested keeper.
    pub fn redundant_sessions(&self) -> usize {
        self.members.len().saturating_sub(1)
    }

    /// Stored message-payload bytes held by the redundant
    /// copies. Payload, not database file size: deleting them
    /// frees pages inside the file, and only a later
    /// `boc sessions compact` hands those back.
    pub fn redundant_payload_bytes(&self) -> i64 {
        self.members
            .iter()
            .filter(|m| !m.suggested_keeper)
            .map(|m| m.payload_bytes)
            .sum()
    }
}

/// What [`find_duplicate_groups`] found across the whole
/// library. A report only: finding duplicates deletes,
/// archives and changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupeReport {
    pub total_sessions: usize,
    /// Sessions with no non-system messages and no task list.
    /// Never grouped — blanks cannot be told apart, so guessing
    /// one away would lose it (same rule as import skipping).
    pub blank_sessions: usize,
    /// Largest redundant payload first.
    pub groups: Vec<DuplicateGroup>,
}

impl DedupeReport {
    pub fn duplicate_sessions(&self) -> usize {
        self.groups.iter().map(|g| g.members.len()).sum()
    }

    pub fn redundant_sessions(&self) -> usize {
        self.groups.iter().map(|g| g.redundant_sessions()).sum()
    }

    pub fn redundant_payload_bytes(&self) -> i64 {
        self.groups
            .iter()
            .map(|g| g.redundant_payload_bytes())
            .sum()
    }
}

/// Rank for the suggested keeper: irreplaceable metadata first
/// (worktree/project binding, usage history, system messages —
/// none of which a restore recreates), then organisation
/// (pinned, active — easy to reapply by hand, so they rank
/// below data), then the original-looking title, then the
/// oldest copy. Compared lexicographically; larger wins,
/// except `created_at`, where smaller (older) wins.
fn keeper_rank(
    m: &DuplicateGroupMember,
) -> (bool, bool, usize, usize, usize, bool, bool, bool, bool) {
    (
        m.session.is_worktree_bound(),
        m.session.project_path.is_some(),
        m.usage_events,
        m.tool_events,
        m.system_message_count,
        m.summary.is_some(),
        m.session.is_pinned(),
        !m.session.is_archived(),
        duplicate_title_key(&m.session.title) == m.session.title.trim_end(),
    )
}

fn keeper_reasons(keeper: &DuplicateGroupMember, members: &[DuplicateGroupMember]) -> Vec<String> {
    let mut reasons = Vec::new();
    if keeper.session.is_worktree_bound() {
        reasons.push("worktree-bound".to_string());
    }
    if keeper.session.project_path.is_some() {
        reasons.push("project-bound".to_string());
    }
    if keeper.usage_events > 0 {
        reasons.push(format!("{} usage record(s)", keeper.usage_events));
    }
    if keeper.tool_events > 0 {
        reasons.push(format!("{} tool outcome(s)", keeper.tool_events));
    }
    if keeper.system_message_count > 0 {
        reasons.push(format!("{} system message(s)", keeper.system_message_count));
    }
    if keeper.summary.is_some()
        && members
            .iter()
            .any(|m| !same_summary(m.summary.as_ref(), keeper.summary.as_ref()))
    {
        reasons.push("session summary".to_string());
    }
    if keeper.session.is_pinned() {
        reasons.push("pinned".to_string());
    } else if !keeper.session.is_archived() {
        reasons.push("active (not archived)".to_string());
    }
    if duplicate_title_key(&keeper.session.title) == keeper.session.title.trim_end()
        && members
            .iter()
            .any(|m| duplicate_title_key(&m.session.title) != m.session.title.trim_end())
    {
        reasons.push("original title (no (imported) suffix)".to_string());
    }
    if members
        .iter()
        .all(|m| keeper.session.created_at <= m.session.created_at)
    {
        reasons.push("oldest copy".to_string());
    }
    if reasons.is_empty() {
        reasons.push("first copy by creation order".to_string());
    }
    reasons
}

fn group_warnings(members: &[DuplicateGroupMember]) -> Vec<String> {
    let keeper = &members[0];
    let mut warnings = Vec::new();
    for copy in &members[1..] {
        let short = &copy.session.id[..8.min(copy.session.id.len())];
        if copy.session.is_pinned() && !keeper.session.is_pinned() {
            warnings.push(format!(
                "copy {short} is pinned but the suggested keeper is not — \
                 re-pin the keeper first if that pin matters"
            ));
        }
        if copy.session.is_archived() != keeper.session.is_archived() {
            warnings.push(format!(
                "copy {short} is {} while the suggested keeper is {} — \
                 the archive state would change",
                if copy.session.is_archived() {
                    "archived"
                } else {
                    "active"
                },
                if keeper.session.is_archived() {
                    "archived"
                } else {
                    "active"
                },
            ));
        }
        if copy.session.project_path.is_some()
            && copy.session.project_path != keeper.session.project_path
        {
            warnings.push(format!(
                "copy {short} carries project binding {:?} that the \
                 suggested keeper does not — deleting it loses that binding",
                copy.session.project_path.as_deref().unwrap_or("")
            ));
        }
        if copy.session.is_worktree_bound()
            && (copy.session.worktree_repo != keeper.session.worktree_repo
                || copy.session.worktree_branch != keeper.session.worktree_branch)
        {
            warnings.push(format!(
                "copy {short} is bound to worktree branch {:?} that the \
                 suggested keeper is not — deleting the session row \
                 would lose that binding (the checkout itself stays)",
                copy.session.worktree_branch.as_deref().unwrap_or("")
            ));
        }
        if copy.usage_events > 0 {
            warnings.push(format!(
                "copy {short} has {} usage record(s) — deleting it \
                 loses that recorded usage/cost history",
                copy.usage_events
            ));
        }
        if copy.tool_events > 0 {
            warnings.push(format!(
                "copy {short} has {} tool outcome(s) — deleting it \
                 loses that recorded tool history",
                copy.tool_events
            ));
        }
        if !same_summary(copy.summary.as_ref(), keeper.summary.as_ref()) && copy.summary.is_some() {
            warnings.push(format!(
                "copy {short} carries a session summary the suggested \
                 keeper does not duplicate — deleting it loses that summary"
            ));
        }
        if copy.system_message_count > keeper.system_message_count {
            warnings.push(format!(
                "copy {short} has {} system message(s) the suggested \
                 keeper lacks — they are ignored by the match, not \
                 identical rows",
                copy.system_message_count
            ));
        }
    }
    warnings
}

/// Find exact-duplicate groups already in the library — the
/// copies a pre-`--skip-duplicates` double restore left behind.
/// Same match rule as [`find_duplicate_session`], applied
/// stored-session to stored-session; near-duplicates (a fork
/// that continued, one edited message, a different task list)
/// never group, and blank sessions never group. Read-only:
/// this is the dry-run finder behind `boc sessions dedupe`,
/// and it deletes, archives and changes nothing. Each group
/// suggests a keeper (see [`keeper_rank`]) and warns about
/// metadata a redundant copy carries that the keeper does not.
pub fn find_duplicate_groups(store: &SessionStore) -> Result<DedupeReport> {
    struct Candidate {
        session: Session,
        messages: Vec<Message>,
        system_message_count: usize,
        todos: Vec<TodoItem>,
    }
    let sessions = store.list()?;
    let total_sessions = sessions.len();
    let mut blank_sessions = 0usize;
    // Bucket by the cheap exact keys first, then compare full
    // transcripts only inside a bucket: a library scan stays
    // linear in practice instead of comparing every pair.
    let mut buckets: Vec<Vec<Candidate>> = Vec::new();
    for session in sessions {
        let all = store.list_messages(&session.id)?;
        let system_message_count = all.iter().filter(|m| m.role == Role::System).count();
        let messages: Vec<Message> = all.into_iter().filter(|m| m.role != Role::System).collect();
        let todos = store.get_todos(&session.id)?;
        // Round 271: a summary-only session is
        // distinguishable, so it can group.
        if messages.is_empty() && todos.is_empty() && store.session_summary(&session.id)?.is_none()
        {
            blank_sessions += 1;
            continue;
        }
        let candidate = Candidate {
            session,
            messages,
            system_message_count,
            todos,
        };
        match buckets.iter_mut().find(|bucket| {
            let first = &bucket[0];
            duplicate_title_key(&first.session.title)
                == duplicate_title_key(&candidate.session.title)
                && first.messages.len() == candidate.messages.len()
                && first.todos.len() == candidate.todos.len()
        }) {
            Some(bucket) => bucket.push(candidate),
            None => buckets.push(vec![candidate]),
        }
    }

    let mut groups = Vec::new();
    for bucket in buckets {
        if bucket.len() < 2 {
            continue;
        }
        // Split the bucket into exact-match clusters.
        let mut clusters: Vec<Vec<Candidate>> = Vec::new();
        for candidate in bucket {
            match clusters.iter_mut().find(|cluster| {
                cluster[0].messages == candidate.messages
                    && same_todos(&cluster[0].todos, &candidate.todos)
            }) {
                Some(cluster) => cluster.push(candidate),
                None => clusters.push(vec![candidate]),
            }
        }
        for cluster in clusters {
            if cluster.len() < 2 {
                continue;
            }
            let title = duplicate_title_key(&cluster[0].session.title).to_string();
            let message_count = cluster[0].messages.len();
            let todo_count = cluster[0].todos.len();
            let mut members = Vec::new();
            for candidate in cluster {
                members.push(DuplicateGroupMember {
                    usage_events: store.list_usage(Some(&candidate.session.id))?.len(),
                    tool_events: store.tool_outcome_count(&candidate.session.id)?,
                    summary: store.session_summary(&candidate.session.id)?,
                    payload_bytes: store.message_payload_bytes(&candidate.session.id)?,
                    message_count: candidate.messages.len(),
                    system_message_count: candidate.system_message_count,
                    todo_count: candidate.todos.len(),
                    session: candidate.session,
                    suggested_keeper: false,
                    keeper_reasons: Vec::new(),
                });
            }
            // Keeper first; the rest oldest first. The rank
            // comparison is total (created_at, then id break
            // ties), so the suggestion is deterministic.
            members.sort_by(|a, b| {
                keeper_rank(b)
                    .cmp(&keeper_rank(a))
                    .then(a.session.created_at.cmp(&b.session.created_at))
                    .then(a.session.id.cmp(&b.session.id))
            });
            let keeper = members.remove(0);
            let mut rest = members;
            rest.sort_by(|a, b| {
                a.session
                    .created_at
                    .cmp(&b.session.created_at)
                    .then(a.session.id.cmp(&b.session.id))
            });
            let mut members = vec![keeper];
            members.extend(rest);
            members[0].suggested_keeper = true;
            members[0].keeper_reasons = keeper_reasons(&members[0].clone(), &members);
            let warnings = group_warnings(&members);
            groups.push(DuplicateGroup {
                title,
                message_count,
                todo_count,
                members,
                warnings,
            });
        }
    }
    groups.sort_by(|a, b| {
        b.redundant_payload_bytes()
            .cmp(&a.redundant_payload_bytes())
            .then(a.title.cmp(&b.title))
            .then(a.members[0].session.id.cmp(&b.members[0].session.id))
    });
    Ok(DedupeReport {
        total_sessions,
        blank_sessions,
        groups,
    })
}

/// One redundant copy [`plan_duplicate_archive`] would archive,
/// with the keeper that stays visible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateArchiveCandidate {
    pub group_title: String,
    pub keeper_id: String,
    pub keeper_title: String,
    pub member: DuplicateGroupMember,
}

/// One redundant copy the archive plan leaves alone, and why.
/// Skipping is deliberate: archiving a pinned copy would clear
/// its pin, hiding a worktree-bound copy should be a manual
/// choice (the other bulk operations skip those too), an
/// already-archived copy needs nothing, and archiving the last
/// active copy while the suggested keeper is archived would
/// hide every copy of the transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateArchiveSkip {
    pub group_title: String,
    pub keeper_id: String,
    pub keeper_title: String,
    pub member: DuplicateGroupMember,
    pub reason: String,
}

/// Preview of archiving redundant duplicate copies: the finder
/// report it came from, what would be archived, and what is
/// skipped with reasons. Planning changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateArchivePlan {
    pub report: DedupeReport,
    pub would_archive: Vec<DuplicateArchiveCandidate>,
    pub skipped: Vec<DuplicateArchiveSkip>,
}

/// What [`archive_duplicate_copies`] did. `archived` is the
/// plan's would-archive list, now archived at the given stamp;
/// keepers were not touched and nothing was deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateArchiveOutcome {
    pub report: DedupeReport,
    pub archived: Vec<DuplicateArchiveCandidate>,
    pub skipped: Vec<DuplicateArchiveSkip>,
}

fn duplicate_archive_skip_reason(
    keeper: &DuplicateGroupMember,
    copy: &DuplicateGroupMember,
) -> Option<String> {
    if copy.session.is_archived() {
        Some("already archived — nothing to do".to_string())
    } else if copy.session.is_pinned() {
        Some(
            "pinned — archiving would clear the pin; unpin it (or pin \
             the keeper) first if that pin no longer matters"
                .to_string(),
        )
    } else if copy.session.is_worktree_bound() {
        Some(
            "worktree-bound — skipped like the other bulk operations; \
             archive it by hand if hiding its checkout tracking is intended"
                .to_string(),
        )
    } else if keeper.session.is_archived() {
        Some(
            "the suggested keeper is archived — archiving this active \
             copy would hide every copy; unarchive the keeper first"
                .to_string(),
        )
    } else {
        None
    }
}

/// Plan archiving the redundant copies [`find_duplicate_groups`]
/// finds, leaving each suggested keeper exactly as it is.
/// Archiving is the reversible middle step between finding
/// duplicates and deleting anything: transcripts, task lists,
/// usage, system messages and project bindings all stay with
/// the archived copy (so the finder's metadata warnings are
/// not losses here), search still finds it flagged
/// `[archived]`, and `set_archived(id, false)` brings it back.
/// The prune clock starts at the eventual archive stamp, so an
/// archived duplicate is not immediately prune-eligible.
/// Read-only.
pub fn plan_duplicate_archive(store: &SessionStore) -> Result<DuplicateArchivePlan> {
    let report = find_duplicate_groups(store)?;
    let mut would_archive = Vec::new();
    let mut skipped = Vec::new();
    for group in &report.groups {
        let keeper = &group.members[0];
        for copy in &group.members[1..] {
            match duplicate_archive_skip_reason(keeper, copy) {
                Some(reason) => skipped.push(DuplicateArchiveSkip {
                    group_title: group.title.clone(),
                    keeper_id: keeper.session.id.clone(),
                    keeper_title: keeper.session.title.clone(),
                    member: copy.clone(),
                    reason,
                }),
                None => would_archive.push(DuplicateArchiveCandidate {
                    group_title: group.title.clone(),
                    keeper_id: keeper.session.id.clone(),
                    keeper_title: keeper.session.title.clone(),
                    member: copy.clone(),
                }),
            }
        }
    }
    Ok(DuplicateArchivePlan {
        report,
        would_archive,
        skipped,
    })
}

/// Archive the redundant copies a fresh
/// [`plan_duplicate_archive`] selects, stamping
/// `archived_at_ms`. The plan is recomputed here (not taken
/// from an earlier preview) and the writes are one transaction
/// re-checking each copy is still active, unpinned and not
/// worktree-bound, so a copy changed after a preview aborts
/// the operation with nothing archived. Keepers are never
/// touched — not archived, not unarchived, not re-pinned — and
/// nothing is deleted. Idempotent: a second run finds the
/// copies already archived and archives nothing.
pub fn archive_duplicate_copies(
    store: &SessionStore,
    archived_at_ms: i64,
) -> Result<DuplicateArchiveOutcome> {
    if archived_at_ms < 0 {
        anyhow::bail!("archive time must not be negative");
    }
    let plan = plan_duplicate_archive(store)?;
    let ids: Vec<String> = plan
        .would_archive
        .iter()
        .map(|c| c.member.session.id.clone())
        .collect();
    store.archive_sessions(&ids, archived_at_ms)?;
    Ok(DuplicateArchiveOutcome {
        report: plan.report,
        archived: plan.would_archive,
        skipped: plan.skipped,
    })
}

/// One redundant copy [`plan_duplicate_delete`] would delete,
/// with the keeper whose transcript/task list stay behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateDeleteCandidate {
    pub group_title: String,
    pub keeper_id: String,
    pub keeper_title: String,
    pub member: DuplicateGroupMember,
}

/// One redundant copy the delete plan leaves alone, and why.
/// Deletion is deliberately the *second* step: only copies
/// already archived (the reversible round-35 step, or by hand)
/// are eligible, and a copy carrying anything the keeper does
/// not duplicate — usage history, extra system messages, a
/// different project binding, a worktree binding — is skipped
/// rather than silently losing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateDeleteSkip {
    pub group_title: String,
    pub keeper_id: String,
    pub keeper_title: String,
    pub member: DuplicateGroupMember,
    pub reason: String,
}

/// Preview of deleting archived redundant copies: the finder
/// report it came from, what would be deleted, and what is
/// skipped with reasons. Planning changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateDeletePlan {
    pub report: DedupeReport,
    pub would_delete: Vec<DuplicateDeleteCandidate>,
    pub skipped: Vec<DuplicateDeleteSkip>,
}

impl DuplicateDeletePlan {
    /// Stored message-payload bytes the would-delete copies
    /// hold. Payload, not database file size: deleting frees
    /// pages inside the file, and only a later
    /// `boc sessions compact` hands those back.
    pub fn would_delete_payload_bytes(&self) -> i64 {
        self.would_delete
            .iter()
            .map(|c| c.member.payload_bytes)
            .sum()
    }
}

/// What [`delete_archived_duplicate_copies`] did. `deleted` is
/// the plan's would-delete list, now gone; keepers were not
/// touched and their transcript/task list remain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateDeleteOutcome {
    pub report: DedupeReport,
    pub deleted: Vec<DuplicateDeleteCandidate>,
    pub skipped: Vec<DuplicateDeleteSkip>,
}

fn duplicate_delete_skip_reason(
    keeper: &DuplicateGroupMember,
    copy: &DuplicateGroupMember,
) -> Option<String> {
    if copy.session.is_pinned() {
        Some(
            "pinned — only already-archived copies can be deleted here; \
             unpin and archive it first (the reversible step) if the pin \
             no longer matters"
                .to_string(),
        )
    } else if !copy.session.is_archived() {
        Some(
            "not archived — deletion is the second step; archive it first \
             (`boc sessions dedupe --archive-copies --yes`, reversible) \
             and review, then delete"
                .to_string(),
        )
    } else if copy.session.is_worktree_bound() {
        Some(
            "worktree-bound — skipped like the other bulk operations; \
             deleting the row would lose its checkout/branch tracking \
             (the checkout itself would stay)"
                .to_string(),
        )
    } else if copy.usage_events > 0 {
        Some(format!(
            "carries {} usage record(s) — deleting it would lose recorded \
             usage/cost history the keeper does not duplicate; delete it \
             by hand only if that history no longer matters",
            copy.usage_events
        ))
    } else if copy.tool_events > 0 {
        Some(format!(
            "carries {} tool outcome(s) — deleting it would lose recorded \
             tool history the keeper does not duplicate; delete it \
             by hand only if that history no longer matters",
            copy.tool_events
        ))
    } else if copy.summary.is_some()
        && !same_summary(copy.summary.as_ref(), keeper.summary.as_ref())
    {
        Some(
            "carries a session summary the keeper does not duplicate — \
             deleting it would lose that summary; delete it by hand only \
             if that summary no longer matters"
                .to_string(),
        )
    } else if copy.system_message_count > keeper.system_message_count {
        Some(format!(
            "carries {} system message(s) the keeper lacks — they are \
             ignored by the exact match, not identical rows; deleting it \
             would lose them",
            copy.system_message_count
        ))
    } else if copy.session.project_path.is_some()
        && copy.session.project_path != keeper.session.project_path
    {
        Some(format!(
            "carries project binding {:?} the keeper does not — deleting \
             it would lose that binding",
            copy.session.project_path.as_deref().unwrap_or("")
        ))
    } else {
        None
    }
}

/// Plan deleting the redundant copies [`find_duplicate_groups`]
/// finds that are *already archived* and carry nothing the
/// suggested keeper does not duplicate. The keeper may itself
/// be active or archived — either way its transcript and task
/// list stay, so no copy of the conversation is lost. Active
/// and pinned copies are never eligible here: archiving first
/// is the deliberate, reversible step that separates "hide the
/// copy" from "delete the copy", and unlike a blanket
/// `prune --older-than 0` this touches only exact duplicates,
/// never unrelated archived sessions. Read-only.
pub fn plan_duplicate_delete(store: &SessionStore) -> Result<DuplicateDeletePlan> {
    let report = find_duplicate_groups(store)?;
    let mut would_delete = Vec::new();
    let mut skipped = Vec::new();
    for group in &report.groups {
        let keeper = &group.members[0];
        for copy in &group.members[1..] {
            match duplicate_delete_skip_reason(keeper, copy) {
                Some(reason) => skipped.push(DuplicateDeleteSkip {
                    group_title: group.title.clone(),
                    keeper_id: keeper.session.id.clone(),
                    keeper_title: keeper.session.title.clone(),
                    member: copy.clone(),
                    reason,
                }),
                None => would_delete.push(DuplicateDeleteCandidate {
                    group_title: group.title.clone(),
                    keeper_id: keeper.session.id.clone(),
                    keeper_title: keeper.session.title.clone(),
                    member: copy.clone(),
                }),
            }
        }
    }
    Ok(DuplicateDeletePlan {
        report,
        would_delete,
        skipped,
    })
}

/// Delete the archived redundant copies a fresh
/// [`plan_duplicate_delete`] selects. The plan is recomputed
/// here (not taken from an earlier preview) and the deletes
/// are one transaction re-checking each copy is still
/// archived, unpinned and not worktree-bound, so a copy
/// changed after a preview aborts the operation with nothing
/// deleted. Keepers are never touched. This is permanent for
/// the deleted rows (messages/task list cascade; eligible
/// copies carry no usage records by construction) — back up
/// first. Freed pages stay inside the database file until
/// `compact`; backups and other copies are untouched.
/// Idempotent: a second run finds the copies gone and deletes
/// nothing.
pub fn delete_archived_duplicate_copies(store: &SessionStore) -> Result<DuplicateDeleteOutcome> {
    let plan = plan_duplicate_delete(store)?;
    let ids: Vec<String> = plan
        .would_delete
        .iter()
        .map(|c| c.member.session.id.clone())
        .collect();
    store.delete_archived_sessions(&ids)?;
    Ok(DuplicateDeleteOutcome {
        report: plan.report,
        deleted: plan.would_delete,
        skipped: plan.skipped,
    })
}

/// Round 363: what an import does with the project binding
/// (OpenCode `session import [--directory <dir>]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportBinding {
    /// Start unbound; the file's binding is reported dropped.
    Drop,
    /// Keep the file's project/worktree binding as exported.
    Keep,
    /// Bind to this directory instead of whatever the file
    /// carried (any worktree binding goes with it — the session
    /// is a plain project session in that folder). The caller
    /// resolves and validates the directory first; core stores
    /// the string it is given.
    Directory(String),
}

/// Store a validated import as a brand-new session (fresh id,
/// `(imported)` title suffix unless already present). The
/// project/worktree binding is kept only when `keep_project` is
/// true; otherwise the session starts unbound. On any storage
/// error the half-created session is deleted again, so a failed
/// import leaves nothing behind.
pub fn import_session(
    store: &SessionStore,
    imported: ImportedSession,
    keep_project: bool,
) -> Result<ImportOutcome> {
    import_session_with_binding(
        store,
        imported,
        if keep_project {
            ImportBinding::Keep
        } else {
            ImportBinding::Drop
        },
    )
}

/// [`import_session`] with an explicit [`ImportBinding`] —
/// including binding the new session to a caller-chosen
/// directory instead of the export's own folder.
pub fn import_session_with_binding(
    store: &SessionStore,
    imported: ImportedSession,
    binding: ImportBinding,
) -> Result<ImportOutcome> {
    let title = if imported.title.ends_with("(imported)") {
        imported.title.clone()
    } else {
        format!("{} (imported)", imported.title)
    };
    let (session, dropped_project_path, bound_directory) = match &binding {
        ImportBinding::Keep => {
            let session = match (
                imported.project_path.as_deref(),
                imported.worktree_repo.as_deref(),
                imported.worktree_branch.as_deref(),
            ) {
                (Some(path), Some(repo), Some(branch)) => {
                    store.create_worktree_session(&title, path, repo, branch)?
                }
                _ => store.create(&title, imported.project_path.as_deref())?,
            };
            (session, None, None)
        }
        ImportBinding::Drop => (
            store.create(&title, None)?,
            imported.project_path.clone(),
            None,
        ),
        ImportBinding::Directory(directory) => {
            let session = store.create(&title, Some(directory))?;
            // The export's own binding is replaced, not kept —
            // report it dropped unless it already named this
            // folder. A worktree binding never carries over.
            let dropped = imported
                .project_path
                .clone()
                .filter(|path| path != directory);
            (session, dropped, Some(directory.clone()))
        }
    };
    let stored = (|| -> Result<()> {
        store.replace_messages(&session.id, &imported.messages)?;
        if !imported.todos.is_empty() {
            store.set_todos(&session.id, &imported.todos)?;
        }
        // Organisation last: replace_messages bumps updated_at,
        // and restoring pin/archive must not.
        store.set_organization(&session.id, imported.pinned_at, imported.archived_at)?;
        // Round 271: restore the summary with its
        // original provenance/timestamp.
        if let Some(summary) = &imported.summary {
            store.restore_session_summary(&session.id, summary)?;
        }
        // Round 246: keep the subagent label; the
        // parent link itself is restore-only (above).
        if imported.agent_name.is_some() {
            store.set_child_link(&session.id, None, imported.agent_name.as_deref())?;
        }
        Ok(())
    })();
    if let Err(e) = stored {
        let _ = store.delete(&session.id);
        return Err(e);
    }
    // Re-read so timestamps reflect the stored transcript.
    let session = store.get(&session.id)?.unwrap_or(session);
    Ok(ImportOutcome {
        has_summary: imported.summary.is_some(),
        message_count: imported.messages.len(),
        dropped_system_messages: imported.dropped_system_messages,
        dropped_project_path,
        bound_directory,
        session,
    })
}

/// [`import_session`], optionally skipping an exact duplicate
/// already in the library (see [`find_duplicate_session`] for
/// what counts). Skipping stores nothing and deletes nothing.
pub fn import_session_with_options(
    store: &SessionStore,
    imported: ImportedSession,
    keep_project: bool,
    skip_duplicates: bool,
) -> Result<ImportAttempt> {
    import_session_with_binding_options(
        store,
        imported,
        if keep_project {
            ImportBinding::Keep
        } else {
            ImportBinding::Drop
        },
        skip_duplicates,
    )
}

/// [`import_session_with_options`] with an explicit
/// [`ImportBinding`]. Duplicate detection is unchanged: it
/// compares title/messages/tasks/summary, never the binding,
/// so `--skip-duplicates` can skip an import whose directory
/// would have differed — the caller says nothing was stored.
pub fn import_session_with_binding_options(
    store: &SessionStore,
    imported: ImportedSession,
    binding: ImportBinding,
    skip_duplicates: bool,
) -> Result<ImportAttempt> {
    if skip_duplicates {
        if let Some(existing) = find_duplicate_session(store, &imported)? {
            return Ok(ImportAttempt::SkippedDuplicate(existing));
        }
    }
    Ok(ImportAttempt::Imported(Box::new(
        import_session_with_binding(store, imported, binding)?,
    )))
}

/// Envelope marker in a whole-library backup `manifest.json`.
pub const BACKUP_FORMAT: &str = "better-opencode-session-backup";
/// Backup manifest version written and accepted by this build.
pub const BACKUP_VERSION: u64 = 1;
/// Manifest file name inside a backup directory.
pub const BACKUP_MANIFEST: &str = "manifest.json";
/// Most sessions one backup/restore may carry.
pub const MAX_BACKUP_SESSIONS: usize = 10_000;
/// Largest backup manifest accepted on restore (bytes).
pub const MAX_BACKUP_MANIFEST_BYTES: usize = 16 * 1024 * 1024;

/// One session file in a whole-library backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupEntry {
    pub session_id: String,
    pub title: String,
    pub file: String,
    pub message_count: usize,
    /// Round 271: the file carries a stored
    /// session summary.
    pub has_summary: bool,
    pub bytes: usize,
    /// Lowercase hex SHA-256 of the session file's exact bytes,
    /// recorded in the manifest so later corruption or tampering
    /// is detected before a restore imports anything.
    pub sha256: String,
}

/// One session file checked by [`verify_backup`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedBackupEntry {
    pub file: String,
    pub title: String,
    /// Messages a restore would import (system messages excluded).
    pub message_count: usize,
    /// System messages a restore would drop (counted, never kept).
    pub dropped_system_messages: usize,
    pub todo_count: usize,
    /// Round 271: a restore would restore a
    /// stored session summary from this file.
    pub has_summary: bool,
    pub bytes: usize,
    pub sha256: String,
    /// True when the manifest carried a checksum and it matched.
    /// False for a pre-checksum (round-26) backup: still valid,
    /// just without tamper/corruption detection for that file.
    pub checksum_verified: bool,
    /// True when the file carries a project/worktree binding a
    /// restore would drop unless `--keep-project` is passed.
    pub has_project_binding: bool,
}

/// What [`verify_backup`] found. Verification imports nothing and
/// writes nothing; warnings are things a restore would tolerate
/// (unlisted extra files, missing checksums, a manifest title
/// that differs from the file's) but the owner should see.
#[derive(Debug, Clone)]
pub struct VerifyBackupOutcome {
    pub dir: PathBuf,
    pub entries: Vec<VerifiedBackupEntry>,
    pub total_messages: usize,
    pub dropped_system_messages: usize,
    pub total_bytes: usize,
    pub checksums_verified: usize,
    pub checksums_missing: usize,
    /// Round 271: files carrying a session summary.
    pub summaries: usize,
    pub warnings: Vec<String>,
}

/// What a whole-library backup wrote.
#[derive(Debug, Clone)]
pub struct BackupOutcome {
    pub dir: PathBuf,
    pub manifest_path: PathBuf,
    pub entries: Vec<BackupEntry>,
    pub total_messages: usize,
    pub total_bytes: usize,
}

/// What a whole-library restore imported.
#[derive(Debug, Clone)]
pub struct RestoreOutcome {
    pub imported: Vec<ImportOutcome>,
    /// Sessions skipped as exact duplicates (only non-empty when
    /// duplicate skipping was requested).
    pub skipped_duplicates: Vec<DuplicateMatch>,
    pub total_messages: usize,
    pub dropped_system_messages: usize,
    /// Round 271: summaries restored with their sessions.
    pub summaries_restored: usize,
}

#[derive(Debug, Deserialize)]
struct BackupManifest {
    format: Option<String>,
    version: Option<u64>,
    #[serde(default)]
    sessions: Vec<BackupManifestEntry>,
}

#[derive(Debug, Deserialize)]
struct BackupManifestEntry {
    file: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    messages: Option<usize>,
    #[serde(default)]
    bytes: Option<usize>,
    #[serde(default)]
    sha256: Option<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn refuse_symlink_or_non_file(path: &Path, what: &str) -> Result<()> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| anyhow::anyhow!("could not stat {what} {}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        anyhow::bail!(
            "{what} {} is a symlink; refusing to follow it",
            path.display()
        );
    }
    if !meta.is_file() {
        anyhow::bail!("{what} {} is not a regular file", path.display());
    }
    Ok(())
}

/// Back up **every** session in `store` into `dir`: one restorable
/// JSON export per session (same envelope as a single export) plus
/// a `manifest.json` index written last, so a backup interrupted
/// mid-write has no manifest and restore refuses it instead of
/// silently restoring a subset.
///
/// Safety: existing target files are refused unless `force`, and
/// that check runs for every target before anything is written, so
/// a refusal leaves the folder untouched. Symlink targets are
/// refused even with `force` (never write through a link). File
/// names come from [`export_file_name`] and are de-duplicated, so
/// same-titled sessions never overwrite each other. Recorded token
/// usage is not part of an export and is not in the backup.
pub fn backup_sessions(
    store: &SessionStore,
    dir: &Path,
    exported_at: &str,
    force: bool,
) -> Result<BackupOutcome> {
    if let Ok(meta) = std::fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() {
            anyhow::bail!(
                "backup folder {} is a symlink; refusing to write through it",
                dir.display()
            );
        }
        if !meta.is_dir() {
            anyhow::bail!("backup target {} exists and is not a folder", dir.display());
        }
    }
    // Round 246: children included — backup is whole-library.
    let sessions = store.list_all()?;
    if sessions.len() > MAX_BACKUP_SESSIONS {
        anyhow::bail!(
            "{} sessions is over the backup limit of {MAX_BACKUP_SESSIONS}",
            sessions.len()
        );
    }
    // Plan every file name first (de-duplicated, manifest reserved).
    let mut used: HashSet<String> = HashSet::from([BACKUP_MANIFEST.to_string()]);
    let mut planned: Vec<(Session, String)> = Vec::with_capacity(sessions.len());
    for session in sessions {
        let base = export_file_name(&session.title, &session.id, "json");
        let stem = base.strip_suffix(".json").unwrap_or(&base).to_string();
        let mut name = base;
        let mut n = 2usize;
        while !used.insert(name.clone()) {
            name = format!("{stem}-{n}.json");
            n += 1;
        }
        planned.push((session, name));
    }
    // Preflight: no target may be a symlink/directory, and without
    // force none may exist — checked for all before writing any.
    let manifest_path = dir.join(BACKUP_MANIFEST);
    for target in planned
        .iter()
        .map(|(_, name)| dir.join(name))
        .chain(std::iter::once(manifest_path.clone()))
    {
        if let Ok(meta) = std::fs::symlink_metadata(&target) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                anyhow::bail!(
                    "backup target {} is not a regular file; refusing to overwrite it",
                    target.display()
                );
            }
            if !force {
                anyhow::bail!(
                    "{} already exists — pass --force to overwrite the backup in {}",
                    target.display(),
                    dir.display()
                );
            }
        }
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| anyhow::anyhow!("could not create backup folder {}: {e}", dir.display()))?;
    let mut entries = Vec::with_capacity(planned.len());
    let mut total_messages = 0usize;
    let mut total_bytes = 0usize;
    for (session, name) in &planned {
        let (_, text, count) =
            export_from_store(store, &session.id, ExportFormat::Json, exported_at)?
                .ok_or_else(|| anyhow::anyhow!("session {} vanished during backup", session.id))?;
        let path = dir.join(name);
        std::fs::write(&path, &text)
            .map_err(|e| anyhow::anyhow!("could not write backup file {}: {e}", path.display()))?;
        total_messages += count;
        total_bytes += text.len();
        entries.push(BackupEntry {
            session_id: session.id.clone(),
            title: session.title.clone(),
            file: name.clone(),
            message_count: count,
            has_summary: store.session_summary(&session.id)?.is_some(),
            bytes: text.len(),
            sha256: sha256_hex(text.as_bytes()),
        });
    }
    let manifest = json!({
        "format": BACKUP_FORMAT,
        "version": BACKUP_VERSION,
        "exported_at": exported_at,
        "sessions": entries.iter().map(|e| json!({
            "id": e.session_id,
            "title": e.title,
            "file": e.file,
            "messages": e.message_count,
            "summary": e.has_summary,
            "bytes": e.bytes,
            "sha256": e.sha256,
        })).collect::<Vec<_>>(),
    });
    let manifest_text = format!(
        "{}\n",
        serde_json::to_string_pretty(&manifest)
            .map_err(|e| anyhow::anyhow!("could not render backup manifest: {e}"))?
    );
    std::fs::write(&manifest_path, &manifest_text).map_err(|e| {
        anyhow::anyhow!(
            "could not write backup manifest {}: {e}",
            manifest_path.display()
        )
    })?;
    total_bytes += manifest_text.len();
    Ok(BackupOutcome {
        dir: dir.to_path_buf(),
        manifest_path,
        entries,
        total_messages,
        total_bytes,
    })
}

fn valid_backup_file_name(name: &str) -> bool {
    // A manifest is untrusted input: entries must be plain file
    // names inside the backup folder — no separators (either kind),
    // no parent/current components, no control chars, `.json` only,
    // and never the manifest itself.
    if name.is_empty()
        || name == BACKUP_MANIFEST
        || !name.to_ascii_lowercase().ends_with(".json")
        || name
            .chars()
            .any(|c| c.is_control() || c == '/' || c == '\\')
    {
        return false;
    }
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

/// One backup file after full validation: the manifest entry,
/// the parsed session, and the file's exact size/checksum.
struct LoadedBackupEntry {
    manifest: BackupManifestEntry,
    session: ImportedSession,
    bytes: usize,
    sha256: String,
    checksum_verified: bool,
}

/// Read and validate a whole backup folder — manifest shape,
/// safe unique file names, no symlinks, size caps, every file
/// parsed with the single-import rules, and, when the manifest
/// records them, byte count / message count / SHA-256 checksum
/// matched against the file on disk. A checksum mismatch means
/// the file changed after backup (corruption or tampering) and
/// the whole backup is refused; a pre-checksum backup without
/// one still loads, flagged `checksum_verified: false`.
/// Shared by restore and verify so the two can never disagree
/// about what a valid backup is. Writes nothing.
fn load_backup(dir: &Path) -> Result<Vec<LoadedBackupEntry>> {
    let manifest_path = dir.join(BACKUP_MANIFEST);
    refuse_symlink_or_non_file(&manifest_path, "backup manifest").map_err(|e| {
        anyhow::anyhow!(
            "{e} (a backup folder holds {BACKUP_MANIFEST} plus one JSON file per session; \
             make one with `boc sessions backup --out <folder>`)"
        )
    })?;
    let manifest_len = std::fs::metadata(&manifest_path)
        .map(|m| m.len())
        .unwrap_or(0);
    if manifest_len > MAX_BACKUP_MANIFEST_BYTES as u64 {
        anyhow::bail!(
            "backup manifest is {manifest_len} bytes; the limit is {MAX_BACKUP_MANIFEST_BYTES} bytes"
        );
    }
    let manifest_text = std::fs::read_to_string(&manifest_path).map_err(|e| {
        anyhow::anyhow!(
            "could not read backup manifest {}: {e}",
            manifest_path.display()
        )
    })?;
    let manifest: BackupManifest = serde_json::from_str(&manifest_text).map_err(|e| {
        anyhow::anyhow!(
            "could not parse backup manifest {}: {e}",
            manifest_path.display()
        )
    })?;
    match manifest.format.as_deref() {
        Some(BACKUP_FORMAT) => {}
        Some(other) => anyhow::bail!(
            "not a Better OpenCode session backup (format {other:?}, expected {BACKUP_FORMAT:?})"
        ),
        None => anyhow::bail!(
            "not a Better OpenCode session backup (no \"format\" field, expected {BACKUP_FORMAT:?})"
        ),
    }
    match manifest.version {
        Some(BACKUP_VERSION) => {}
        Some(v) => anyhow::bail!(
            "session backup version {v} is not supported by this build (it reads version {BACKUP_VERSION})"
        ),
        None => anyhow::bail!("session backup manifest has no \"version\" field"),
    }
    if manifest.sessions.len() > MAX_BACKUP_SESSIONS {
        anyhow::bail!(
            "backup holds {} sessions; the restore limit is {MAX_BACKUP_SESSIONS}",
            manifest.sessions.len()
        );
    }
    // Validate everything before storing anything: manifest shape
    // (safe, unique file names) first, then every file's contents.
    let mut seen: HashSet<String> = HashSet::new();
    for entry in &manifest.sessions {
        if !valid_backup_file_name(&entry.file) {
            anyhow::bail!(
                "backup manifest names an unsafe file {:?}; refusing the whole backup",
                entry.file
            );
        }
        if !seen.insert(entry.file.clone()) {
            anyhow::bail!(
                "backup manifest lists {:?} twice; refusing the whole backup",
                entry.file
            );
        }
    }
    let mut loaded = Vec::with_capacity(manifest.sessions.len());
    for entry in manifest.sessions {
        let path = dir.join(&entry.file);
        refuse_symlink_or_non_file(&path, "backup session file")?;
        let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if len > MAX_IMPORT_BYTES as u64 {
            anyhow::bail!(
                "backup file {} is {len} bytes; the limit is {MAX_IMPORT_BYTES} bytes (64 MiB)",
                entry.file
            );
        }
        let raw = std::fs::read(&path)
            .map_err(|e| anyhow::anyhow!("could not read backup file {}: {e}", entry.file))?;
        if let Some(recorded) = entry.bytes {
            if recorded != raw.len() {
                anyhow::bail!(
                    "backup file {} is {} bytes but the manifest recorded {recorded}; \
                     the file changed after backup — refusing the whole backup \
                     (re-backup, or fix the manifest if you edited the file on purpose)",
                    entry.file,
                    raw.len()
                );
            }
        }
        let sha256 = sha256_hex(&raw);
        let checksum_verified = match &entry.sha256 {
            Some(recorded) => {
                if !recorded.eq_ignore_ascii_case(&sha256) {
                    anyhow::bail!(
                        "backup file {} fails its SHA-256 checksum (manifest {recorded}, \
                         file {sha256}); it was corrupted or changed after backup — \
                         refusing the whole backup",
                        entry.file
                    );
                }
                true
            }
            None => false,
        };
        let text = String::from_utf8(raw)
            .map_err(|_| anyhow::anyhow!("backup file {} is not valid UTF-8 text", entry.file))?;
        let session = parse_session_export(&text)
            .map_err(|e| anyhow::anyhow!("backup file {}: {e}", entry.file))?;
        if let Some(recorded) = entry.messages {
            // The manifest count includes system messages, which
            // parsing drops and counts separately.
            let actual = session.messages.len() + session.dropped_system_messages;
            if recorded != actual {
                anyhow::bail!(
                    "backup file {} holds {actual} message(s) but the manifest recorded \
                     {recorded}; the file changed after backup — refusing the whole backup",
                    entry.file
                );
            }
        }
        loaded.push(LoadedBackupEntry {
            bytes: text.len(),
            manifest: entry,
            session,
            sha256,
            checksum_verified,
        });
    }
    Ok(loaded)
}

/// Verify a whole-library backup **without importing anything**:
/// the exact validation a restore would run (manifest, safe
/// names, no symlinks, caps, every file parsed, recorded
/// sizes/counts/checksums matched), plus warnings a restore
/// would silently tolerate — files in the folder the manifest
/// does not list (a restore ignores them; they may be a stray
/// copy or a session the manifest lost), entries with no
/// checksum to check (pre-checksum backups), and manifest titles
/// that differ from the file's. Read-only: creates, writes and
/// imports nothing, so it is safe to run against the only copy.
pub fn verify_backup(dir: &Path) -> Result<VerifyBackupOutcome> {
    let loaded = load_backup(dir)?;
    let mut warnings = Vec::new();
    let listed: HashSet<&str> = loaded.iter().map(|e| e.manifest.file.as_str()).collect();
    if let Ok(read) = std::fs::read_dir(dir) {
        let mut extra: Vec<String> = read
            .flatten()
            .filter_map(|item| item.file_name().into_string().ok())
            .filter(|name| name != BACKUP_MANIFEST && !listed.contains(name.as_str()))
            .collect();
        extra.sort();
        for name in extra {
            warnings.push(format!(
                "{name} is in the backup folder but not listed in the manifest; \
                 a restore would ignore it"
            ));
        }
    }
    let mut entries = Vec::with_capacity(loaded.len());
    for entry in &loaded {
        if let Some(title) = &entry.manifest.title {
            if *title != entry.session.title {
                warnings.push(format!(
                    "{}: manifest title {title:?} differs from the file's title {:?}",
                    entry.manifest.file, entry.session.title
                ));
            }
        }
        entries.push(VerifiedBackupEntry {
            file: entry.manifest.file.clone(),
            title: entry.session.title.clone(),
            message_count: entry.session.messages.len(),
            dropped_system_messages: entry.session.dropped_system_messages,
            todo_count: entry.session.todos.len(),
            has_summary: entry.session.summary.is_some(),
            bytes: entry.bytes,
            sha256: entry.sha256.clone(),
            checksum_verified: entry.checksum_verified,
            has_project_binding: entry.session.project_path.is_some()
                || entry.session.worktree_repo.is_some()
                || entry.session.worktree_branch.is_some(),
        });
    }
    let checksums_verified = entries.iter().filter(|e| e.checksum_verified).count();
    Ok(VerifyBackupOutcome {
        dir: dir.to_path_buf(),
        total_messages: entries.iter().map(|e| e.message_count).sum(),
        dropped_system_messages: entries.iter().map(|e| e.dropped_system_messages).sum(),
        total_bytes: entries.iter().map(|e| e.bytes).sum(),
        checksums_missing: entries.len() - checksums_verified,
        summaries: entries.iter().filter(|e| e.has_summary).count(),
        checksums_verified,
        entries,
        warnings,
    })
}

/// Restore a whole-library backup made by [`backup_sessions`].
/// **Every** file named in the manifest is read and validated
/// (same rules as a single import: system messages dropped,
/// project binding dropped unless `keep_project`, images
/// re-validated, size caps, recorded checksums matched) before
/// anything is stored, so a corrupt or hostile backup imports
/// nothing at all rather than half a library. If storing then
/// fails midway, the sessions already imported by this restore
/// are deleted again. Restoring the same backup twice imports
/// duplicates — each restore makes fresh sessions, exactly like
/// a single import; the caller says so, and
/// [`restore_sessions_with_options`] can skip exact duplicates
/// instead. Symlinked
/// manifest/session files are refused.
pub fn restore_sessions(
    store: &SessionStore,
    dir: &Path,
    keep_project: bool,
) -> Result<RestoreOutcome> {
    restore_sessions_with_options(store, dir, keep_project, false)
}

/// [`restore_sessions`], optionally skipping sessions that
/// exactly duplicate one already in the library — including one
/// imported earlier in this same restore, so a backup holding
/// two identical copies collapses to one when skipping is on.
/// That collapse is exactly what the opt-in asks for; without
/// it, every file imports, duplicates and all.
pub fn restore_sessions_with_options(
    store: &SessionStore,
    dir: &Path,
    keep_project: bool,
    skip_duplicates: bool,
) -> Result<RestoreOutcome> {
    let mut parsed: Vec<ImportedSession> =
        load_backup(dir)?.into_iter().map(|e| e.session).collect();
    // Round 246: parents before children so child
    // links can be restored through the source-id map.
    parsed.sort_by_key(|s| s.parent_source_id.is_some());
    let mut imported: Vec<ImportOutcome> = Vec::with_capacity(parsed.len());
    let mut skipped_duplicates: Vec<DuplicateMatch> = Vec::new();
    let mut id_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for session in parsed {
        let source_id = session.source_id.clone();
        let parent_source_id = session.parent_source_id.clone();
        let agent_name = session.agent_name.clone();
        match import_session_with_options(store, session, keep_project, skip_duplicates) {
            Ok(ImportAttempt::Imported(mut outcome)) => {
                if let Some(source_id) = &source_id {
                    id_map.insert(source_id.clone(), outcome.session.id.clone());
                }
                // Relink under the restored parent when
                // it came from the same backup; an
                // unmapped parent leaves the child
                // top-level with its agent label.
                if let Some(parent_new) = parent_source_id.as_ref().and_then(|p| id_map.get(p)) {
                    if store
                        .set_child_link(
                            &outcome.session.id,
                            Some(parent_new),
                            agent_name.as_deref(),
                        )
                        .is_ok()
                    {
                        if let Ok(Some(refreshed)) = store.get(&outcome.session.id) {
                            outcome.session = refreshed;
                        }
                    }
                }
                imported.push(*outcome);
            }
            Ok(ImportAttempt::SkippedDuplicate(existing)) => {
                if let Some(source_id) = &source_id {
                    id_map.insert(source_id.clone(), existing.session_id.clone());
                }
                skipped_duplicates.push(existing);
            }
            Err(e) => {
                // Roll this restore back: delete what it imported.
                // Skipped duplicates were already there; they stay.
                let done = imported.len();
                for outcome in &imported {
                    let _ = store.delete(&outcome.session.id);
                }
                anyhow::bail!(
                    "restore failed after {done} session(s) ({e}); those were deleted again, \
                     so nothing from this backup was kept"
                );
            }
        }
    }
    Ok(RestoreOutcome {
        summaries_restored: imported.iter().filter(|o| o.has_summary).count(),
        total_messages: imported.iter().map(|o| o.message_count).sum(),
        dropped_system_messages: imported.iter().map(|o| o.dropped_system_messages).sum(),
        imported,
        skipped_duplicates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::todos::{TodoPriority, TodoStatus};
    use crate::types::{image_attachment_from_bytes, ToolCall};
    use serde_json::Value;

    fn sample_session() -> Session {
        Session {
            id: "12345678-1234-1234-1234-123456789abc".to_string(),
            title: "Fix parser / tests!".to_string(),
            project_path: Some("/tmp/proj".to_string()),
            worktree_repo: None,
            worktree_branch: None,
            created_at: 1_700_000_000_000,
            updated_at: 1_700_000_060_000,
            pinned_at: None,
            archived_at: None,
            parent_session_id: None,
            agent_name: None,
        }
    }

    fn sample_todos() -> Vec<TodoItem> {
        vec![TodoItem {
            id: "todo-1".into(),
            content: "fix the parser".into(),
            status: TodoStatus::InProgress,
            priority: TodoPriority::High,
        }]
    }

    #[test]
    fn export_file_name_slugifies_and_never_escapes() {
        assert_eq!(
            export_file_name("Fix parser / tests!", "12345678-1234", "md"),
            "Fix-parser-tests-12345678.md"
        );
        assert_eq!(export_file_name("", "", "json"), "session.json");
        assert_eq!(
            export_file_name("../../etc/passwd", "abcd", "md"),
            "etc-passwd-abcd.md"
        );
        assert_eq!(
            ensure_extension(PathBuf::from("/tmp/chat"), "md"),
            PathBuf::from("/tmp/chat.md")
        );
        assert_eq!(
            ensure_extension(PathBuf::from("/tmp/chat.MD"), "md"),
            PathBuf::from("/tmp/chat.MD")
        );
        assert_eq!(
            ensure_extension(PathBuf::from("/tmp/chat.txt"), "md"),
            PathBuf::from("/tmp/chat.txt.md")
        );
        assert_eq!(ExportFormat::parse(None).unwrap(), ExportFormat::Markdown);
        assert_eq!(
            ExportFormat::parse(Some("MD")).unwrap(),
            ExportFormat::Markdown
        );
        assert_eq!(
            ExportFormat::parse(Some("json")).unwrap(),
            ExportFormat::Json
        );
        assert!(ExportFormat::parse(Some("pdf")).is_err());
    }

    #[test]
    fn export_markdown_renders_roles_tool_calls_and_fences() {
        let mut assistant = Message::assistant("running it");
        assistant.tool_calls.push(ToolCall {
            id: "call_1".to_string(),
            name: "bash".to_string(),
            arguments: json!({"command": "echo ```hi```"}),
        });
        let messages = vec![
            Message::user("please run ```this```"),
            assistant,
            Message::tool("call_1", "output with ``` fence"),
            Message::assistant("done"),
        ];
        let md = render_session_markdown(
            &sample_session(),
            &messages,
            &[],
            None,
            "2026-12-17T00:00:00Z",
        );
        assert!(md.starts_with("# Fix parser / tests!\n"), "{md}");
        assert!(md.contains("- Project: /tmp/proj"), "{md}");
        assert!(md.contains("## User\n\nplease run ```this```"), "{md}");
        assert!(md.contains("### Tool call: bash (call_1)"), "{md}");
        assert!(md.contains("## Tool result (call_1)"), "{md}");
        // Tool output fence is longer than the ``` inside it.
        assert!(md.contains("````\noutput with ``` fence\n````"), "{md}");
        let empty =
            render_session_markdown(&sample_session(), &[], &[], None, "2026-12-17T00:00:00Z");
        assert!(empty.contains("_(no messages)_"), "{empty}");
    }

    #[test]
    fn export_carries_thinking_folded_and_import_keeps_only_assistant() {
        // Round 87: Markdown folds reasoning into a fenced
        // <details> block (markup inside cannot break out),
        // JSON round-trips it, and an import strips reasoning
        // off non-assistant rows instead of rendering it as
        // the model's thinking.
        let mut user = Message::user("hi");
        user.reasoning = Some("not the model".to_string());
        let messages = vec![
            user,
            Message::assistant_with_reasoning(
                "answer",
                Some("weighing </details> ``` options".to_string()),
            ),
        ];
        let md = render_session_markdown(
            &sample_session(),
            &messages,
            &[],
            None,
            "2026-12-17T00:00:00Z",
        );
        assert!(md.contains("<details><summary>Thinking</summary>"), "{md}");
        assert!(md.contains("weighing </details> ``` options"), "{md}");
        assert!(md.contains("````\nweighing"), "{md}");
        let json = render_session_json(
            &sample_session(),
            &messages,
            &[],
            None,
            "2026-12-17T00:00:00Z",
        )
        .unwrap();
        let imported = parse_session_export(&json).unwrap();
        assert_eq!(imported.messages[0].reasoning, None);
        assert_eq!(
            imported.messages[1].reasoning.as_deref(),
            Some("weighing </details> ``` options")
        );
    }

    #[test]
    fn export_includes_task_list() {
        let todos = sample_todos();
        let md = render_session_markdown(
            &sample_session(),
            &[Message::user("hi")],
            &todos,
            None,
            "2026-12-17T00:00:00Z",
        );
        assert!(md.contains("## Task list"), "{md}");
        assert!(md.contains("fix the parser"), "{md}");
        let json = render_session_json(
            &sample_session(),
            &[Message::user("hi")],
            &todos,
            None,
            "2026-12-17T00:00:00Z",
        )
        .unwrap();
        let value: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["todos"][0]["content"], "fix the parser");
        assert_eq!(value["todos"][0]["status"], "in_progress");
    }

    #[test]
    fn sanitized_export_redacts_transcript_and_refuses_import() {
        // Round 359: --sanitize keeps structure only.
        let store = SessionStore::open_in_memory().unwrap();
        let original = store
            .create("Secret title xyz", Some("/home/secret/project"))
            .unwrap();
        let image = image_attachment_from_bytes(
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 7, 7],
            Some("secret-shot.png"),
        )
        .unwrap();
        let mut assistant =
            Message::assistant_with_reasoning("secret answer", Some("secret thinking".into()));
        // Round 382: message IDs redact too.
        assistant.id = Some("msg_sanitize-secret-id".into());
        assistant.tool_calls.push(ToolCall {
            id: "call_9".into(),
            name: "bash".into(),
            arguments: json!({"command": "cat secret-file"}),
        });
        store
            .replace_messages(
                &original.id,
                &[
                    Message::user_with_images("secret prompt", vec![image]),
                    assistant,
                    Message::tool("call_9", "secret output"),
                ],
            )
            .unwrap();
        store
            .set_todos(
                &original.id,
                &[TodoItem {
                    id: "t1".into(),
                    content: "secret task".into(),
                    status: TodoStatus::Pending,
                    priority: TodoPriority::High,
                }],
            )
            .unwrap();
        for format in [ExportFormat::Markdown, ExportFormat::Json] {
            let (session, text, count) = export_from_store_with_options(
                &store,
                &original.id,
                format,
                "2026-12-19T00:00:00Z",
                true,
            )
            .unwrap()
            .unwrap();
            assert_eq!(count, 3);
            assert_eq!(session.title, "[redacted title]");
            for secret in [
                "Secret title xyz",
                "/home/secret/project",
                "secret prompt",
                "secret answer",
                "secret thinking",
                "secret-file",
                "secret output",
                "secret task",
                "secret-shot.png",
                "msg_sanitize-secret-id",
            ] {
                assert!(!text.contains(secret), "{format:?} leaked {secret}: {text}");
            }
            assert!(text.contains("[redacted:"), "{text}");
            assert!(text.contains("bash"), "tool name kept: {text}");
            if format == ExportFormat::Json {
                let value: Value = serde_json::from_str(&text).unwrap();
                assert_eq!(value["sanitized"], true);
                assert_eq!(value["session"]["project_path"], Value::Null);
                assert_eq!(
                    value["messages"][1]["tool_calls"][0]["arguments"],
                    json!({"redacted": true})
                );
                assert!(value["messages"][0].get("images").is_none());
                let err = parse_session_export(&text).unwrap_err();
                assert!(err.contains("sanitized"), "{err}");
                // A forged non-bool marker refuses too; false imports.
                let forged = text.replace("\"sanitized\": true", "\"sanitized\": \"yes\"");
                assert!(parse_session_export(&forged).is_err());
            } else {
                assert!(text.contains("- Sanitized: yes"), "{text}");
                assert!(text.contains("1 image(s) omitted"), "{text}");
            }
        }
        // Unsanitized export is unchanged in shape: no marker,
        // importable, title intact.
        let (_, text, _) = export_from_store(&store, &original.id, ExportFormat::Json, "t")
            .unwrap()
            .unwrap();
        assert!(!text.contains("\"sanitized\""), "{text}");
        assert!(parse_session_export(&text).is_ok());
        // Summary text redacts, model/count survive.
        let summary = SessionSummary {
            summary: "secret summary".into(),
            model: Some("acme/model".into()),
            message_count: 3,
            updated_at: 1_700_000_000_000,
        };
        let (_, _, _, clean) = sanitize_export_parts(&sample_session(), &[], &[], Some(&summary));
        let clean = clean.unwrap();
        assert_eq!(clean.summary, "[redacted: 14 chars]");
        assert_eq!(clean.model.as_deref(), Some("acme/model"));
    }

    #[test]
    fn import_keeps_only_valid_first_assistant_message_ids() {
        // Round 382: message IDs are untrusted
        // metadata on import — valid first-seen
        // assistant IDs round-trip (a restored
        // session keeps its identity), malformed,
        // duplicate and non-assistant IDs drop.
        let mut user = Message::user("hi");
        user.id = Some("msg_user".into());
        let mut first = Message::assistant("one");
        first.id = Some("msg_first".into());
        let mut duplicate = Message::assistant("two");
        duplicate.id = Some("msg_first".into());
        let mut malformed = Message::assistant("three");
        malformed.id = Some("bad id\nINJECTED".into());
        let mut tool = Message::tool("call_1", "out");
        tool.id = Some("msg_tool".into());
        let messages = vec![user, first, duplicate, malformed, tool];
        let json = render_session_json(
            &sample_session(),
            &messages,
            &[],
            None,
            "2026-12-19T00:00:00Z",
        )
        .unwrap();
        let imported = parse_session_export(&json).unwrap();
        let ids: Vec<Option<&str>> = imported.messages.iter().map(|m| m.id.as_deref()).collect();
        assert_eq!(ids, vec![None, Some("msg_first"), None, None, None]);
    }

    #[test]
    fn export_markdown_names_images_without_base64() {
        let image = image_attachment_from_bytes(
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3],
            Some("shot.png"),
        )
        .unwrap();
        let messages = vec![Message::user_with_images("look", vec![image.clone()])];
        let md = render_session_markdown(
            &sample_session(),
            &messages,
            &[],
            None,
            "2026-12-17T00:00:00Z",
        );
        assert!(
            md.contains("_[image attached: shot.png (image/png)]_"),
            "{md}"
        );
        assert!(
            !md.contains(&image.data_base64),
            "base64 must not leak into Markdown export"
        );
    }

    #[test]
    fn export_json_round_trips_through_core_types() {
        let messages = vec![Message::user("hi"), Message::assistant("hello")];
        let text = render_session_json(
            &sample_session(),
            &messages,
            &[],
            None,
            "2026-12-17T00:00:00Z",
        )
        .unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["format"], "better-opencode-session");
        assert_eq!(value["session"]["title"], "Fix parser / tests!");
        assert_eq!(value["session"]["created_at_ms"], 1_700_000_000_000i64);
        let back: Vec<Message> = serde_json::from_value(value["messages"].clone()).unwrap();
        assert_eq!(back, messages);
    }

    #[test]
    fn import_round_trip_restores_transcript_and_todos_with_new_id() {
        let source = SessionStore::open_in_memory().unwrap();
        let original = source.create("Backup me", Some("/tmp/proj")).unwrap();
        let image = image_attachment_from_bytes(
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 9, 9],
            Some("shot.png"),
        )
        .unwrap();
        let messages = vec![
            Message::system("secret system prompt"),
            Message::user_with_images("look at this", vec![image]),
            Message::assistant("seen"),
        ];
        source.replace_messages(&original.id, &messages).unwrap();
        source.set_todos(&original.id, &sample_todos()).unwrap();

        let (_, text, count) = export_from_store(
            &source,
            &original.id,
            ExportFormat::Json,
            "2026-12-17T00:00:00Z",
        )
        .unwrap()
        .unwrap();
        assert_eq!(count, 3);

        // Restore into a different store, default (unbound) project.
        let target = SessionStore::open_in_memory().unwrap();
        let parsed = parse_session_export(&text).unwrap();
        assert_eq!(parsed.dropped_system_messages, 1);
        let outcome = import_session(&target, parsed, false).unwrap();
        assert_ne!(outcome.session.id, original.id);
        assert_eq!(outcome.session.title, "Backup me (imported)");
        assert_eq!(outcome.session.project_path, None);
        assert_eq!(outcome.dropped_project_path.as_deref(), Some("/tmp/proj"));
        assert_eq!(outcome.message_count, 2);
        assert_eq!(outcome.dropped_system_messages, 1);
        let restored = target.list_messages(&outcome.session.id).unwrap();
        assert_eq!(restored, messages[1..].to_vec());
        assert_eq!(target.get_todos(&outcome.session.id).unwrap().len(), 1);
        // No usage is fabricated for the restored session.
        assert_eq!(
            target
                .usage_summary(Some(&outcome.session.id), 10)
                .unwrap()
                .all
                .calls,
            0
        );

        // --keep-project preserves the binding.
        let parsed = parse_session_export(&text).unwrap();
        let kept = import_session(&target, parsed, true).unwrap();
        assert_eq!(kept.session.project_path.as_deref(), Some("/tmp/proj"));
        assert_eq!(kept.dropped_project_path, None);
    }

    #[test]
    fn import_into_directory_replaces_binding_and_worktree() {
        // Round 363: `session import --directory <dir>` binds
        // the new session to the caller's folder instead of the
        // export's — a worktree binding never carries over.
        let source = SessionStore::open_in_memory().unwrap();
        let original = source
            .create_worktree_session("Branch work", "/tmp/wt", "/tmp/repo", "boc/work")
            .unwrap();
        source
            .replace_messages(
                &original.id,
                &[Message::user("hi"), Message::assistant("hello")],
            )
            .unwrap();
        let (_, text, _) = export_from_store(
            &source,
            &original.id,
            ExportFormat::Json,
            "2026-12-19T00:00:00Z",
        )
        .unwrap()
        .unwrap();

        let target = SessionStore::open_in_memory().unwrap();
        let outcome = import_session_with_binding(
            &target,
            parse_session_export(&text).unwrap(),
            ImportBinding::Directory("/tmp/elsewhere".to_string()),
        )
        .unwrap();
        assert_eq!(
            outcome.session.project_path.as_deref(),
            Some("/tmp/elsewhere")
        );
        assert_eq!(outcome.session.worktree_repo, None);
        assert_eq!(outcome.session.worktree_branch, None);
        assert_eq!(outcome.bound_directory.as_deref(), Some("/tmp/elsewhere"));
        assert_eq!(outcome.dropped_project_path.as_deref(), Some("/tmp/wt"));
        assert_eq!(outcome.message_count, 2);

        // Binding to the folder the export already named drops
        // nothing (but still sheds the worktree binding).
        let same = import_session_with_binding(
            &target,
            parse_session_export(&text).unwrap(),
            ImportBinding::Directory("/tmp/wt".to_string()),
        )
        .unwrap();
        assert_eq!(same.session.project_path.as_deref(), Some("/tmp/wt"));
        assert_eq!(same.session.worktree_repo, None);
        assert_eq!(same.dropped_project_path, None);

        // Drop/keep outcomes carry no bound directory.
        let dropped = import_session(&target, parse_session_export(&text).unwrap(), false).unwrap();
        assert_eq!(dropped.bound_directory, None);
        assert_eq!(dropped.session.project_path, None);

        // --skip-duplicates still compares content, not the
        // binding: a second import into another directory is
        // skipped and stores nothing.
        let attempt = import_session_with_binding_options(
            &target,
            parse_session_export(&text).unwrap(),
            ImportBinding::Directory("/tmp/third".to_string()),
            true,
        )
        .unwrap();
        assert!(matches!(attempt, ImportAttempt::SkippedDuplicate(_)));
        assert!(target
            .list()
            .unwrap()
            .iter()
            .all(|s| s.project_path.as_deref() != Some("/tmp/third")));
    }

    #[test]
    fn import_preserves_pin_and_archive_and_validates_them() {
        // Archived round trip through export -> parse -> import.
        let source = SessionStore::open_in_memory().unwrap();
        let original = source.create("Old work", None).unwrap();
        source
            .append_message(&original.id, &Message::user("hi"))
            .unwrap();
        source.set_archived(&original.id, true).unwrap();
        let archived_at = source.get(&original.id).unwrap().unwrap().archived_at;
        let (_, text, _) = export_from_store(
            &source,
            &original.id,
            ExportFormat::Json,
            "2026-12-17T00:00:00Z",
        )
        .unwrap()
        .unwrap();
        assert!(text.contains("\"archived_at_ms\""), "{text}");
        let target = SessionStore::open_in_memory().unwrap();
        let outcome = import_session(&target, parse_session_export(&text).unwrap(), false).unwrap();
        assert_eq!(outcome.session.archived_at, archived_at);
        assert!(!outcome.session.is_pinned());

        // Markdown export names the state too.
        let session = source.get(&original.id).unwrap().unwrap();
        let md = render_session_markdown(&session, &[], &[], None, "t");
        assert!(md.contains("- Archived: yes"), "{md}");

        // Older exports without the fields import active/unpinned.
        let legacy = json!({
            "format": EXPORT_FORMAT, "version": EXPORT_VERSION,
            "session": {"title": "legacy"}, "messages": [], "todos": []
        });
        let parsed = parse_session_export(&legacy.to_string()).unwrap();
        assert_eq!(parsed.pinned_at, None);
        assert_eq!(parsed.archived_at, None);

        // Both set, or a negative timestamp, is refused by name.
        for meta in [
            json!({"title": "x", "pinned_at_ms": 1, "archived_at_ms": 2}),
            json!({"title": "x", "pinned_at_ms": -5}),
            json!({"title": "x", "archived_at_ms": -5}),
        ] {
            let bad = json!({
                "format": EXPORT_FORMAT, "version": EXPORT_VERSION,
                "session": meta, "messages": [], "todos": []
            });
            let err = parse_session_export(&bad.to_string()).unwrap_err();
            assert!(
                err.contains("pinned and archived") || err.contains("negative"),
                "{err}"
            );
        }
    }

    #[test]
    fn import_rejects_wrong_format_version_and_markdown() {
        let md = render_session_markdown(&sample_session(), &[Message::user("hi")], &[], None, "t");
        let err = parse_session_export(&md).unwrap_err();
        assert!(err.contains("Markdown export is for reading"), "{err}");
        let err =
            parse_session_export(r#"{"format":"other","version":1,"messages":[]}"#).unwrap_err();
        assert!(
            err.contains("not a Better OpenCode session export"),
            "{err}"
        );
        let err = parse_session_export(
            r#"{"format":"better-opencode-session","version":99,"messages":[]}"#,
        )
        .unwrap_err();
        assert!(err.contains("version 99 is not supported"), "{err}");
        assert!(parse_session_export("{not json").is_err());
        assert!(parse_session_export("{}").is_err());
    }

    #[test]
    fn import_validates_images_and_caps() {
        // A renamed executable wearing an image/png label is refused,
        // same as a live attach.
        let bad = json!({
            "format": EXPORT_FORMAT, "version": EXPORT_VERSION,
            "session": {"title": "x"},
            "messages": [{
                "role": "user", "content": "hi",
                "images": [{"media_type": "image/png", "data_base64": "TVo="}]
            }],
            "todos": []
        });
        let err = parse_session_export(&bad.to_string()).unwrap_err();
        assert!(err.contains("message 1"), "{err}");

        // Message-count cap.
        let many = json!({
            "format": EXPORT_FORMAT, "version": EXPORT_VERSION,
            "session": {"title": "x"},
            "messages": (0..=MAX_IMPORT_MESSAGES)
                .map(|_| json!({"role": "user", "content": "hi"}))
                .collect::<Vec<_>>(),
            "todos": []
        });
        let err = parse_session_export(&many.to_string()).unwrap_err();
        assert!(err.contains("import limit"), "{err}");
    }
    fn backup_temp_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("boc-backup-{tag}-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn backup_restore_round_trips_whole_library() {
        let source = SessionStore::open_in_memory().unwrap();
        let a = source.create("Fix parser", Some("/tmp/proj")).unwrap();
        source
            .replace_messages(
                &a.id,
                &[
                    Message::system("secret system prompt"),
                    Message::user("why?"),
                    Message::assistant("because"),
                ],
            )
            .unwrap();
        source.set_todos(&a.id, &sample_todos()).unwrap();
        // Same title: file names must still not collide.
        let b = source.create("Fix parser", None).unwrap();
        source
            .replace_messages(&b.id, &[Message::user("second")])
            .unwrap();
        let empty = source.create("Empty one", None).unwrap();

        let dir = backup_temp_dir("roundtrip");
        let outcome = backup_sessions(&source, &dir, "2026-12-17T00:00:00Z", false).unwrap();
        assert_eq!(outcome.entries.len(), 3);
        assert_eq!(outcome.total_messages, 4);
        let files: HashSet<&str> = outcome.entries.iter().map(|e| e.file.as_str()).collect();
        assert_eq!(files.len(), 3, "same-titled sessions collided: {files:?}");
        let manifest: Value =
            serde_json::from_str(&std::fs::read_to_string(&outcome.manifest_path).unwrap())
                .unwrap();
        assert_eq!(manifest["format"], BACKUP_FORMAT);
        assert_eq!(manifest["sessions"].as_array().unwrap().len(), 3);
        for entry in &outcome.entries {
            assert!(dir.join(&entry.file).is_file());
            assert_eq!(
                std::fs::metadata(dir.join(&entry.file)).unwrap().len() as usize,
                entry.bytes
            );
        }

        let target = SessionStore::open_in_memory().unwrap();
        let restored = restore_sessions(&target, &dir, false).unwrap();
        assert_eq!(restored.imported.len(), 3);
        assert_eq!(restored.total_messages, 3, "system message must drop");
        assert_eq!(restored.dropped_system_messages, 1);
        let titles: Vec<String> = target
            .list()
            .unwrap()
            .iter()
            .map(|s| s.title.clone())
            .collect();
        assert!(
            titles.iter().all(|t| t.ends_with("(imported)")),
            "{titles:?}"
        );
        assert!(target
            .list()
            .unwrap()
            .iter()
            .all(|s| s.project_path.is_none()));
        let with_todos = restored
            .imported
            .iter()
            .find(|o| !target.get_todos(&o.session.id).unwrap().is_empty())
            .expect("task list restored");
        assert_eq!(with_todos.message_count, 2);
        assert!(restored
            .imported
            .iter()
            .any(|o| o.session.title.starts_with("Empty one") && o.message_count == 0));
        let _ = empty;
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn backup_refuses_existing_without_force_and_writes_nothing() {
        let source = SessionStore::open_in_memory().unwrap();
        let a = source.create("Keep me", None).unwrap();
        source
            .replace_messages(&a.id, &[Message::user("hi")])
            .unwrap();
        let dir = backup_temp_dir("refuse");
        backup_sessions(&source, &dir, "t", false).unwrap();
        let manifest_before = std::fs::read_to_string(dir.join(BACKUP_MANIFEST)).unwrap();
        let err = backup_sessions(&source, &dir, "t2", false).unwrap_err();
        assert!(err.to_string().contains("--force"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join(BACKUP_MANIFEST)).unwrap(),
            manifest_before,
            "a refused backup must not touch the folder"
        );
        // With force it overwrites in place.
        let again = backup_sessions(&source, &dir, "t2", true).unwrap();
        assert_eq!(again.entries.len(), 1);
        assert!(std::fs::read_to_string(dir.join(BACKUP_MANIFEST))
            .unwrap()
            .contains("\"t2\""));
        // A file (not folder) as target is refused outright.
        let file_target = dir.join("a-file");
        std::fs::write(&file_target, "x").unwrap();
        assert!(backup_sessions(&source, &file_target, "t", true).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn backup_empty_library_and_restore_of_it() {
        let source = SessionStore::open_in_memory().unwrap();
        let dir = backup_temp_dir("empty");
        let outcome = backup_sessions(&source, &dir, "t", false).unwrap();
        assert!(outcome.entries.is_empty());
        assert!(outcome.manifest_path.is_file());
        let restored = restore_sessions(&source, &dir, false).unwrap();
        assert!(restored.imported.is_empty());
        assert_eq!(restored.total_messages, 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn restore_validates_everything_before_importing_anything() {
        let source = SessionStore::open_in_memory().unwrap();
        for title in ["Good", "Also good"] {
            let s = source.create(title, None).unwrap();
            source
                .replace_messages(&s.id, &[Message::user("hi")])
                .unwrap();
        }
        let dir = backup_temp_dir("corrupt");
        let outcome = backup_sessions(&source, &dir, "t", false).unwrap();
        // Corrupt the second file: the first must not import either.
        std::fs::write(dir.join(&outcome.entries[1].file), "{not json").unwrap();
        let target = SessionStore::open_in_memory().unwrap();
        let err = restore_sessions(&target, &dir, false).unwrap_err();
        assert!(
            err.to_string().contains(&outcome.entries[1].file),
            "error must name the bad file: {err}"
        );
        assert_eq!(target.list().unwrap().len(), 0, "partial restore leaked");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn restore_rejects_traversal_duplicates_and_wrong_manifest() {
        let target = SessionStore::open_in_memory().unwrap();
        let dir = backup_temp_dir("hostile");
        std::fs::create_dir_all(&dir).unwrap();
        let write_manifest = |value: Value| {
            std::fs::write(dir.join(BACKUP_MANIFEST), value.to_string()).unwrap();
        };
        for (sessions, needle) in [
            (json!([{"file": "../outside.json"}]), "unsafe file"),
            (json!([{"file": "sub/dir.json"}]), "unsafe file"),
            (json!([{"file": "a\\b.json"}]), "unsafe file"),
            (json!([{"file": "manifest.json"}]), "unsafe file"),
            (json!([{"file": "notes.txt"}]), "unsafe file"),
            (json!([{"file": "a.json"}, {"file": "a.json"}]), "twice"),
        ] {
            write_manifest(json!({
                "format": BACKUP_FORMAT, "version": BACKUP_VERSION, "sessions": sessions
            }));
            let err = restore_sessions(&target, &dir, false).unwrap_err();
            assert!(err.to_string().contains(needle), "{err} (wanted {needle})");
        }
        write_manifest(json!({"format": "other", "version": 1, "sessions": []}));
        assert!(restore_sessions(&target, &dir, false)
            .unwrap_err()
            .to_string()
            .contains("not a Better OpenCode session backup"));
        write_manifest(json!({"format": BACKUP_FORMAT, "version": 99, "sessions": []}));
        assert!(restore_sessions(&target, &dir, false)
            .unwrap_err()
            .to_string()
            .contains("version 99"));
        // No manifest at all: says how to make a backup.
        std::fs::remove_file(dir.join(BACKUP_MANIFEST)).unwrap();
        let err = restore_sessions(&target, &dir, false).unwrap_err();
        assert!(err.to_string().contains("boc sessions backup"), "{err}");
        assert_eq!(target.list().unwrap().len(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn backup_and_restore_refuse_symlinks() {
        let source = SessionStore::open_in_memory().unwrap();
        let a = source.create("Linked", None).unwrap();
        source
            .replace_messages(&a.id, &[Message::user("hi")])
            .unwrap();
        let dir = backup_temp_dir("links");
        let outcome = backup_sessions(&source, &dir, "t", false).unwrap();
        // Restore refuses a symlinked session file.
        let real = dir.join(&outcome.entries[0].file);
        let moved = dir.join("real.json");
        std::fs::rename(&real, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &real).unwrap();
        let target = SessionStore::open_in_memory().unwrap();
        let err = restore_sessions(&target, &dir, false).unwrap_err();
        assert!(err.to_string().contains("symlink"), "{err}");
        assert_eq!(target.list().unwrap().len(), 0);
        // Backup with --force refuses to write through the link.
        let err = backup_sessions(&source, &dir, "t", true).unwrap_err();
        assert!(err.to_string().contains("not a regular file"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn verify_backup_checks_checksums_and_warns_about_extras() {
        let source = SessionStore::open_in_memory().unwrap();
        let a = source.create("Fix parser", Some("/tmp/proj")).unwrap();
        source
            .replace_messages(
                &a.id,
                &[
                    Message::system("secret system prompt"),
                    Message::user("why?"),
                ],
            )
            .unwrap();
        source.set_todos(&a.id, &sample_todos()).unwrap();
        let dir = backup_temp_dir("verify");
        let outcome = backup_sessions(&source, &dir, "t", false).unwrap();
        assert_eq!(outcome.entries[0].sha256.len(), 64);
        let manifest: Value =
            serde_json::from_str(&std::fs::read_to_string(&outcome.manifest_path).unwrap())
                .unwrap();
        assert_eq!(manifest["sessions"][0]["sha256"], outcome.entries[0].sha256);

        let before: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        let verified = verify_backup(&dir).unwrap();
        assert_eq!(verified.entries.len(), 1);
        assert_eq!(verified.total_messages, 1, "system message excluded");
        assert_eq!(verified.dropped_system_messages, 1);
        assert_eq!(verified.entries[0].todo_count, 1);
        assert!(verified.entries[0].checksum_verified);
        assert!(verified.entries[0].has_project_binding);
        assert_eq!(verified.checksums_verified, 1);
        assert_eq!(verified.checksums_missing, 0);
        assert!(verified.warnings.is_empty(), "{:?}", verified.warnings);
        // Read-only: the folder is byte-for-byte the same set.
        let after: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(before.len(), after.len());

        // An unlisted extra file warns but does not fail.
        std::fs::write(dir.join("stray-copy.json"), "{}").unwrap();
        let verified = verify_backup(&dir).unwrap();
        assert_eq!(verified.warnings.len(), 1);
        assert!(verified.warnings[0].contains("stray-copy.json"));
        assert!(verified.warnings[0].contains("ignore it"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tampered_backup_file_fails_checksum_and_restore_imports_nothing() {
        let source = SessionStore::open_in_memory().unwrap();
        let a = source.create("Keep me", None).unwrap();
        source
            .replace_messages(&a.id, &[Message::user("original words")])
            .unwrap();
        let dir = backup_temp_dir("tamper");
        let outcome = backup_sessions(&source, &dir, "t", false).unwrap();
        // Same-length edit: byte count still matches, JSON still
        // parses — only the checksum can catch this.
        let path = dir.join(&outcome.entries[0].file);
        let text = std::fs::read_to_string(&path).unwrap();
        let tampered = text.replace("original words", "modified words");
        assert_eq!(tampered.len(), text.len());
        std::fs::write(&path, tampered).unwrap();

        let err = verify_backup(&dir).unwrap_err();
        assert!(err.to_string().contains("SHA-256 checksum"), "{err}");
        let target = SessionStore::open_in_memory().unwrap();
        let err = restore_sessions(&target, &dir, false).unwrap_err();
        assert!(err.to_string().contains("SHA-256 checksum"), "{err}");
        assert_eq!(target.list().unwrap().len(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn verify_accepts_pre_checksum_backup_and_catches_manifest_mismatch() {
        // A round-26 style manifest: no sha256 field. Still valid,
        // reported as unverified rather than failed.
        let source = SessionStore::open_in_memory().unwrap();
        let a = source.create("Legacy", None).unwrap();
        source
            .replace_messages(&a.id, &[Message::user("hi")])
            .unwrap();
        let dir = backup_temp_dir("legacy");
        let outcome = backup_sessions(&source, &dir, "t", false).unwrap();
        let mut manifest: Value =
            serde_json::from_str(&std::fs::read_to_string(&outcome.manifest_path).unwrap())
                .unwrap();
        manifest["sessions"][0]
            .as_object_mut()
            .unwrap()
            .remove("sha256");
        std::fs::write(&outcome.manifest_path, manifest.to_string()).unwrap();
        let verified = verify_backup(&dir).unwrap();
        assert_eq!(verified.checksums_verified, 0);
        assert_eq!(verified.checksums_missing, 1);
        assert!(!verified.entries[0].checksum_verified);
        // And it still restores.
        let target = SessionStore::open_in_memory().unwrap();
        assert_eq!(
            restore_sessions(&target, &dir, false)
                .unwrap()
                .imported
                .len(),
            1
        );

        // A recorded size/count that no longer matches refuses.
        manifest["sessions"][0]["messages"] = json!(99);
        std::fs::write(&outcome.manifest_path, manifest.to_string()).unwrap();
        let err = verify_backup(&dir).unwrap_err();
        assert!(err.to_string().contains("manifest recorded 99"), "{err}");
        manifest["sessions"][0]["messages"] = json!(1);
        manifest["sessions"][0]["bytes"] = json!(12);
        std::fs::write(&outcome.manifest_path, manifest.to_string()).unwrap();
        let err = verify_backup(&dir).unwrap_err();
        assert!(err.to_string().contains("changed after backup"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn imported(title: &str, messages: Vec<Message>) -> ImportedSession {
        ImportedSession {
            title: title.to_string(),
            project_path: None,
            worktree_repo: None,
            worktree_branch: None,
            pinned_at: None,
            archived_at: None,
            source_id: None,
            parent_source_id: None,
            agent_name: None,
            messages,
            todos: Vec::new(),
            summary: None,
            dropped_system_messages: 0,
        }
    }

    #[test]
    fn duplicate_match_ignores_suffix_system_pin_and_project_but_not_content() {
        let store = SessionStore::open_in_memory().unwrap();
        let original = store.create("Fix parser", Some("/tmp/proj")).unwrap();
        store
            .replace_messages(
                &original.id,
                &[
                    Message::system("secret instructions"),
                    Message::user("fix it"),
                    Message::assistant("done"),
                ],
            )
            .unwrap();
        store.set_todos(&original.id, &sample_todos()).unwrap();
        store.set_pinned(&original.id, true).unwrap();

        // Same transcript as an export would carry it: no system
        // message, no project (dropped), unpinned, todo id
        // reassigned — still the same session.
        let mut candidate = imported(
            "Fix parser",
            vec![Message::user("fix it"), Message::assistant("done")],
        );
        candidate.todos = vec![TodoItem {
            id: "some-other-id".into(),
            ..sample_todos().remove(0)
        }];
        let found = find_duplicate_session(&store, &candidate)
            .unwrap()
            .expect("exact duplicate found");
        assert_eq!(found.session_id, original.id);
        assert_eq!(found.message_count, 2, "system message excluded");

        // The imported copy's suffixed title matches too.
        candidate.title = "Fix parser (imported)".to_string();
        assert!(find_duplicate_session(&store, &candidate)
            .unwrap()
            .is_some());
        candidate.title = "Fix parser (imported) (imported)".to_string();
        assert!(find_duplicate_session(&store, &candidate)
            .unwrap()
            .is_some());

        // Any real difference breaks the match.
        candidate.title = "Fix parser".to_string();
        candidate.messages[1] = Message::assistant("done differently");
        assert!(find_duplicate_session(&store, &candidate)
            .unwrap()
            .is_none());
        candidate.messages[1] = Message::assistant("done");
        candidate.todos[0].status = TodoStatus::Completed;
        assert!(find_duplicate_session(&store, &candidate)
            .unwrap()
            .is_none());
        candidate.todos = sample_todos();
        candidate.title = "Fix parsers".to_string();
        assert!(find_duplicate_session(&store, &candidate)
            .unwrap()
            .is_none());
    }

    #[test]
    fn empty_sessions_are_never_duplicates() {
        let store = SessionStore::open_in_memory().unwrap();
        store.create("New session", None).unwrap();
        let blank = imported("New session", Vec::new());
        assert!(find_duplicate_session(&store, &blank).unwrap().is_none());
        // So a blank import always stores, even when skipping.
        let attempt = import_session_with_options(&store, blank, false, true).unwrap();
        assert!(matches!(attempt, ImportAttempt::Imported(_)));
        assert_eq!(store.list().unwrap().len(), 2);
    }

    #[test]
    fn import_skip_duplicates_stores_nothing_second_time() {
        let store = SessionStore::open_in_memory().unwrap();
        let make = || imported("Chat", vec![Message::user("hello")]);
        let first = import_session_with_options(&store, make(), false, true).unwrap();
        let first_id = match first {
            ImportAttempt::Imported(o) => o.session.id,
            other => panic!("first import must store: {other:?}"),
        };
        let second = import_session_with_options(&store, make(), false, true).unwrap();
        match second {
            ImportAttempt::SkippedDuplicate(existing) => {
                assert_eq!(existing.session_id, first_id);
                assert_eq!(existing.title, "Chat (imported)");
            }
            other => panic!("second import must skip: {other:?}"),
        }
        assert_eq!(store.list().unwrap().len(), 1);
        // Without the opt-in the old behaviour is unchanged.
        let third = import_session_with_options(&store, make(), false, false).unwrap();
        assert!(matches!(third, ImportAttempt::Imported(_)));
        assert_eq!(store.list().unwrap().len(), 2);
    }

    #[test]
    fn restore_skip_duplicates_makes_second_restore_a_no_op() {
        let source = SessionStore::open_in_memory().unwrap();
        for title in ["Alpha", "Beta"] {
            let s = source.create(title, None).unwrap();
            source
                .replace_messages(&s.id, &[Message::user(format!("hi from {title}"))])
                .unwrap();
        }
        // Two identical copies inside one backup, plus a blank.
        for _ in 0..2 {
            let s = source.create("Twin", None).unwrap();
            source
                .replace_messages(&s.id, &[Message::user("same words")])
                .unwrap();
        }
        source.create("Blank", None).unwrap();
        let dir = backup_temp_dir("skip-dupes");
        backup_sessions(&source, &dir, "t", false).unwrap();

        let target = SessionStore::open_in_memory().unwrap();
        let first = restore_sessions_with_options(&target, &dir, false, true).unwrap();
        assert_eq!(first.imported.len(), 4, "twin collapsed within the restore");
        assert_eq!(first.skipped_duplicates.len(), 1);
        assert_eq!(first.skipped_duplicates[0].title, "Twin (imported)");

        // Second restore: everything with content skips; the
        // blank imports again (indistinguishable, never guessed).
        let second = restore_sessions_with_options(&target, &dir, false, true).unwrap();
        assert_eq!(second.imported.len(), 1);
        assert_eq!(second.imported[0].session.title, "Blank (imported)");
        assert_eq!(second.skipped_duplicates.len(), 4);
        assert_eq!(second.total_messages, 0);
        assert_eq!(target.list().unwrap().len(), 5);

        // Default restore still duplicates, as documented.
        let third = restore_sessions(&target, &dir, false).unwrap();
        assert_eq!(third.imported.len(), 5);
        assert!(third.skipped_duplicates.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn stored(store: &SessionStore, title: &str, messages: Vec<Message>) -> Session {
        let session = store.create(title, None).unwrap();
        store.replace_messages(&session.id, &messages).unwrap();
        store.get(&session.id).unwrap().unwrap()
    }

    #[test]
    fn dedupe_groups_exact_copies_and_ignores_near_duplicates_and_blanks() {
        let store = SessionStore::open_in_memory().unwrap();
        let transcript = || vec![Message::user("fix it"), Message::assistant("done")];
        let original = stored(
            &store,
            "Fix parser",
            [vec![Message::system("instructions")], transcript()].concat(),
        );
        store.set_todos(&original.id, &sample_todos()).unwrap();
        let copy = stored(&store, "Fix parser (imported)", transcript());
        // Same task list, reassigned todo id: still a copy.
        store
            .set_todos(
                &copy.id,
                &[TodoItem {
                    id: "reassigned".into(),
                    ..sample_todos().remove(0)
                }],
            )
            .unwrap();
        let copy2 = stored(&store, "Fix parser (imported) (imported)", transcript());
        store.set_todos(&copy2.id, &sample_todos()).unwrap();
        // Near-duplicates never group: one edited message, a
        // fork that continued, a different task list, a
        // different title.
        stored(
            &store,
            "Fix parser (imported)",
            vec![
                Message::user("fix it"),
                Message::assistant("done differently"),
            ],
        );
        let continued = stored(
            &store,
            "Fix parser",
            [transcript(), vec![Message::user("one more thing")]].concat(),
        );
        store.set_todos(&continued.id, &sample_todos()).unwrap();
        let other_todos = stored(&store, "Fix parser (imported)", transcript());
        store
            .set_todos(
                &other_todos.id,
                &[TodoItem {
                    status: TodoStatus::Completed,
                    ..sample_todos().remove(0)
                }],
            )
            .unwrap();
        stored(&store, "Fix parsers", transcript());
        // Blanks never group, even with a system message only.
        store.create("New session", None).unwrap();
        store.create("New session", None).unwrap();
        stored(&store, "System only", vec![Message::system("instructions")]);

        let before = store.list().unwrap();
        let report = find_duplicate_groups(&store).unwrap();
        assert_eq!(report.total_sessions, before.len());
        assert_eq!(report.blank_sessions, 3);
        assert_eq!(report.groups.len(), 1, "{report:?}");
        let group = &report.groups[0];
        assert_eq!(group.title, "Fix parser");
        assert_eq!(group.message_count, 2, "system message excluded");
        assert_eq!(group.todo_count, 1);
        assert_eq!(group.members.len(), 3);
        assert_eq!(report.duplicate_sessions(), 3);
        assert_eq!(report.redundant_sessions(), 2);
        // The original carries the system message, so it is the
        // suggested keeper; payload totals are the copies' own.
        assert_eq!(group.members[0].session.id, original.id);
        assert!(group.members[0].suggested_keeper);
        assert_eq!(group.members[0].system_message_count, 1);
        let expected_payload: i64 = [&copy, &copy2]
            .iter()
            .map(|s| store.message_payload_bytes(&s.id).unwrap())
            .sum();
        assert!(expected_payload > 0);
        assert_eq!(group.redundant_payload_bytes(), expected_payload);
        assert_eq!(report.redundant_payload_bytes(), expected_payload);
        // Read-only: the finder changed nothing.
        assert_eq!(store.list().unwrap(), before);
        assert_eq!(store.list_messages(&original.id).unwrap().len(), 3);
    }

    #[test]
    fn dedupe_keeper_prefers_irreplaceable_metadata_over_a_pin() {
        let store = SessionStore::open_in_memory().unwrap();
        let transcript = || vec![Message::user("ship it")];
        // The pinned, newer, unbound import vs the unpinned
        // original carrying project + usage + system metadata:
        // data a restore cannot recreate outranks a pin that
        // can be reapplied by hand.
        let pinned_copy = stored(&store, "Release (imported)", transcript());
        store.set_pinned(&pinned_copy.id, true).unwrap();
        let original = store.create("Release", Some("/tmp/proj")).unwrap();
        store
            .replace_messages(
                &original.id,
                &[Message::system("instructions"), Message::user("ship it")],
            )
            .unwrap();
        store
            .record_usage(
                &original.id,
                "inferway",
                "qwen",
                crate::provider::Usage {
                    prompt_tokens: Some(10),
                    completion_tokens: Some(5),
                    total_tokens: Some(15),
                    ..Default::default()
                },
                Some(0.0),
            )
            .unwrap();

        let report = find_duplicate_groups(&store).unwrap();
        assert_eq!(report.groups.len(), 1);
        let group = &report.groups[0];
        assert_eq!(group.members[0].session.id, original.id);
        let reasons = group.members[0].keeper_reasons.join(", ");
        assert!(reasons.contains("project-bound"), "{reasons}");
        assert!(reasons.contains("1 usage record(s)"), "{reasons}");
        assert!(reasons.contains("1 system message(s)"), "{reasons}");
        // The pin on the copy is warned about, not silently lost.
        assert!(
            group
                .warnings
                .iter()
                .any(|w| w.contains("is pinned but the suggested keeper is not")),
            "{:?}",
            group.warnings
        );
    }

    #[test]
    fn dedupe_warns_about_what_a_copy_carries_that_the_keeper_does_not() {
        let store = SessionStore::open_in_memory().unwrap();
        let transcript = || vec![Message::user("same words")];
        // Keeper by worktree binding; the plain copy still
        // carries usage, a system message, a pin and an active
        // state the archived keeper lacks. (Pinning unarchives,
        // so the archived keeper is archived after creation and
        // the copy is pinned: both warnings must fire.)
        let keeper = store
            .create_worktree_session("Work", "/tmp/wt", "/tmp/repo", "boc/work")
            .unwrap();
        store.replace_messages(&keeper.id, &transcript()).unwrap();
        store.set_archived(&keeper.id, true).unwrap();
        let copy = stored(
            &store,
            "Work (imported)",
            [vec![Message::system("extra")], transcript()].concat(),
        );
        store.set_pinned(&copy.id, true).unwrap();
        store
            .record_usage(
                &copy.id,
                "inferway",
                "qwen",
                crate::provider::Usage {
                    prompt_tokens: Some(1),
                    completion_tokens: Some(1),
                    total_tokens: Some(2),
                    ..Default::default()
                },
                None,
            )
            .unwrap();

        let report = find_duplicate_groups(&store).unwrap();
        let group = &report.groups[0];
        assert_eq!(group.members[0].session.id, keeper.id);
        let warnings = group.warnings.join("\n");
        assert!(warnings.contains("is pinned"), "{warnings}");
        assert!(
            warnings.contains("is active while the suggested keeper is archived"),
            "{warnings}"
        );
        assert!(warnings.contains("1 usage record(s)"), "{warnings}");
        assert!(warnings.contains("1 system message(s)"), "{warnings}");
        // Nothing was deleted or reorganised by finding them.
        assert_eq!(store.list().unwrap().len(), 2);
        assert!(store.get(&keeper.id).unwrap().unwrap().is_archived());
        assert!(store.get(&copy.id).unwrap().unwrap().is_pinned());
    }

    #[test]
    fn dedupe_empty_and_todo_only_libraries() {
        let store = SessionStore::open_in_memory().unwrap();
        let report = find_duplicate_groups(&store).unwrap();
        assert_eq!(report.total_sessions, 0);
        assert_eq!(report.blank_sessions, 0);
        assert!(report.groups.is_empty());
        assert_eq!(report.redundant_sessions(), 0);

        // A task list alone is content: two identical todo-only
        // sessions group; a third with no list is blank.
        for title in ["Plan", "Plan (imported)"] {
            let s = store.create(title, None).unwrap();
            store.set_todos(&s.id, &sample_todos()).unwrap();
        }
        store.create("Plan", None).unwrap();
        let report = find_duplicate_groups(&store).unwrap();
        assert_eq!(report.blank_sessions, 1);
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].message_count, 0);
        assert_eq!(report.groups[0].todo_count, 1);
        assert_eq!(report.groups[0].members.len(), 2);
        assert_eq!(report.groups[0].redundant_payload_bytes(), 0);
    }

    #[test]
    fn dedupe_archive_plan_skips_pinned_archived_worktree_and_archived_keeper() {
        let store = SessionStore::open_in_memory().unwrap();
        let t = || vec![Message::user("same")];
        // Group A: project-bound keeper (metadata outranks the
        // pinned copy), one plain copy (archivable), one pinned
        // copy and one already-archived copy (skips).
        let keeper = store.create("A", Some("/tmp/proj")).unwrap();
        store.replace_messages(&keeper.id, &t()).unwrap();
        let plain = stored(&store, "A (imported)", t());
        let pinned = stored(&store, "A (imported)", t());
        store.set_pinned(&pinned.id, true).unwrap();
        let archived = stored(&store, "A (imported)", t());
        store.set_archived(&archived.id, true).unwrap();
        // Group B: worktree keeper archived (metadata wins),
        // active plain copy — archiving it would hide all copies.
        let wt_keeper = store
            .create_worktree_session("B", "/tmp/wt", "/tmp/repo", "boc/b")
            .unwrap();
        store.replace_messages(&wt_keeper.id, &t()).unwrap();
        store.set_archived(&wt_keeper.id, true).unwrap();
        let b_copy = stored(&store, "B (imported)", t());
        // Group C: worktree keeper carrying usage (outranks the
        // worktree-bound copy, which is then skipped).
        let c_keeper = store
            .create_worktree_session("C", "/tmp/wt0", "/tmp/repo", "boc/c0")
            .unwrap();
        store
            .replace_messages(&c_keeper.id, &[Message::system("i"), Message::user("same")])
            .unwrap();
        store
            .record_usage(
                &c_keeper.id,
                "inferway",
                "qwen",
                crate::provider::Usage {
                    prompt_tokens: Some(1),
                    completion_tokens: Some(1),
                    total_tokens: Some(2),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        let wt_copy = store
            .create_worktree_session("C (imported)", "/tmp/wt2", "/tmp/repo", "boc/c")
            .unwrap();
        store.replace_messages(&wt_copy.id, &t()).unwrap();

        let before = store.list().unwrap();
        let plan = plan_duplicate_archive(&store).unwrap();
        assert_eq!(store.list().unwrap(), before, "planning is read-only");
        assert_eq!(plan.would_archive.len(), 1, "{plan:?}");
        assert_eq!(plan.would_archive[0].member.session.id, plain.id);
        assert_eq!(plan.would_archive[0].keeper_id, keeper.id);
        let reasons: Vec<(&str, &str)> = plan
            .skipped
            .iter()
            .map(|s| (s.member.session.id.as_str(), s.reason.as_str()))
            .collect();
        assert_eq!(reasons.len(), 4, "{reasons:?}");
        let reason_for = |id: &str| {
            reasons
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, r)| *r)
                .unwrap_or("")
        };
        assert!(reason_for(&pinned.id).contains("pinned"), "{reasons:?}");
        assert!(
            reason_for(&archived.id).contains("already archived"),
            "{reasons:?}"
        );
        assert!(
            reason_for(&b_copy.id).contains("keeper is archived"),
            "{reasons:?}"
        );
        assert!(
            reason_for(&wt_copy.id).contains("worktree-bound"),
            "{reasons:?}"
        );
    }

    #[test]
    fn dedupe_archive_copies_archives_only_redundant_and_is_idempotent() {
        let store = SessionStore::open_in_memory().unwrap();
        let t = || vec![Message::user("fix"), Message::assistant("done")];
        let keeper = store.create("Fix", Some("/tmp/proj")).unwrap();
        store
            .replace_messages(
                &keeper.id,
                &[
                    Message::system("i"),
                    Message::user("fix"),
                    Message::assistant("done"),
                ],
            )
            .unwrap();
        store.set_todos(&keeper.id, &sample_todos()).unwrap();
        store
            .record_usage(
                &keeper.id,
                "inferway",
                "qwen",
                crate::provider::Usage {
                    prompt_tokens: Some(9),
                    completion_tokens: Some(9),
                    total_tokens: Some(18),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        // Copy carries usage + its own project binding: archiving
        // keeps both (nothing deleted), so it is still archivable.
        let copy = store.create("Fix (imported)", Some("/tmp/other")).unwrap();
        store.replace_messages(&copy.id, &t()).unwrap();
        store.set_todos(&copy.id, &sample_todos()).unwrap();
        store
            .record_usage(
                &copy.id,
                "inferway",
                "qwen",
                crate::provider::Usage {
                    prompt_tokens: Some(3),
                    completion_tokens: Some(2),
                    total_tokens: Some(5),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        let copy_before = store.get(&copy.id).unwrap().unwrap();
        let keeper_before = store.get(&keeper.id).unwrap().unwrap();

        assert!(archive_duplicate_copies(&store, -1).is_err());
        let outcome = archive_duplicate_copies(&store, 1_700_000_000_000).unwrap();
        assert_eq!(outcome.archived.len(), 1);
        assert!(outcome.skipped.is_empty());
        let after = store.get(&copy.id).unwrap().unwrap();
        assert_eq!(after.archived_at, Some(1_700_000_000_000));
        assert_eq!(after.updated_at, copy_before.updated_at, "no fake activity");
        assert_eq!(after.project_path.as_deref(), Some("/tmp/other"));
        assert_eq!(store.list_messages(&copy.id).unwrap().len(), 2);
        assert_eq!(store.get_todos(&copy.id).unwrap().len(), 1);
        assert_eq!(store.list_usage(Some(&copy.id)).unwrap().len(), 1);
        assert_eq!(store.list().unwrap().len(), 2, "nothing deleted");
        assert_eq!(
            store.get(&keeper.id).unwrap().unwrap(),
            keeper_before,
            "keeper untouched"
        );
        // Search still finds the archived copy, flagged.
        let hits = store.search("fix", 10).unwrap();
        assert!(hits.iter().any(|h| h.session_id == copy.id && h.archived));
        // Not immediately prune-eligible: clock starts at stamp.
        assert!(store
            .prune_candidates(1_700_000_000_000 - 1)
            .unwrap()
            .is_empty());
        // Idempotent, and reversible by hand.
        let again = archive_duplicate_copies(&store, 1_700_000_100_000).unwrap();
        assert!(again.archived.is_empty());
        assert_eq!(again.skipped.len(), 1);
        assert!(again.skipped[0].reason.contains("already archived"));
        assert_eq!(
            store.get(&copy.id).unwrap().unwrap().archived_at,
            Some(1_700_000_000_000),
            "second run does not restamp"
        );
        assert!(store.set_archived(&copy.id, false).unwrap());
        assert!(!store.get(&copy.id).unwrap().unwrap().is_archived());
    }

    #[test]
    fn archive_sessions_aborts_all_on_a_changed_row() {
        let store = SessionStore::open_in_memory().unwrap();
        let a = stored(&store, "A", vec![Message::user("x")]);
        let b = stored(&store, "B", vec![Message::user("y")]);
        store.set_pinned(&b.id, true).unwrap();
        // b pinned after preview: whole batch aborts, a stays active.
        assert!(store
            .archive_sessions(&[a.id.clone(), b.id.clone()], 5_000)
            .is_err());
        assert!(!store.get(&a.id).unwrap().unwrap().is_archived());
        assert!(store.get(&b.id).unwrap().unwrap().is_pinned());
        // Duplicate and unknown ids abort too; empty is a no-op.
        assert!(store
            .archive_sessions(&[a.id.clone(), a.id.clone()], 5_000)
            .is_err());
        assert!(!store.get(&a.id).unwrap().unwrap().is_archived());
        assert!(store.archive_sessions(&["nope".into()], 5_000).is_err());
        assert_eq!(store.archive_sessions(&[], 5_000).unwrap(), 0);
        assert_eq!(
            store
                .archive_sessions(std::slice::from_ref(&a.id), 5_000)
                .unwrap(),
            1
        );
        assert_eq!(store.get(&a.id).unwrap().unwrap().archived_at, Some(5_000));
    }

    #[test]
    fn dedupe_delete_plan_only_archived_copies_without_unique_metadata() {
        let store = SessionStore::open_in_memory().unwrap();
        let t = || vec![Message::user("same")];
        // Group A: project-bound keeper; a plain archived copy
        // and a same-project archived copy are eligible, active
        // and pinned copies are not (archive is step one).
        let keeper = store.create("A", Some("/tmp/proj")).unwrap();
        store.replace_messages(&keeper.id, &t()).unwrap();
        let plain_archived = stored(&store, "A (imported)", t());
        store.set_archived(&plain_archived.id, true).unwrap();
        let same_project = store.create("A (imported)", Some("/tmp/proj")).unwrap();
        store.replace_messages(&same_project.id, &t()).unwrap();
        store.set_archived(&same_project.id, true).unwrap();
        let active = stored(&store, "A (imported)", t());
        let pinned = stored(&store, "A (imported)", t());
        store.set_pinned(&pinned.id, true).unwrap();
        // Group B: worktree keeper with usage + a system
        // message; archived copies carrying a worktree binding,
        // usage, extra system messages or a different project
        // are each skipped rather than losing that metadata.
        let b_keeper = store
            .create_worktree_session("B", "/tmp/wt0", "/tmp/repo", "boc/b0")
            .unwrap();
        store
            .replace_messages(&b_keeper.id, &[Message::system("i"), Message::user("same")])
            .unwrap();
        store
            .record_usage(
                &b_keeper.id,
                "inferway",
                "qwen",
                crate::provider::Usage {
                    prompt_tokens: Some(1),
                    completion_tokens: Some(1),
                    total_tokens: Some(2),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        let wt_copy = store
            .create_worktree_session("B (imported)", "/tmp/wt1", "/tmp/repo", "boc/b1")
            .unwrap();
        store.replace_messages(&wt_copy.id, &t()).unwrap();
        store.set_archived(&wt_copy.id, true).unwrap();
        let usage_copy = stored(&store, "B (imported)", t());
        store.set_archived(&usage_copy.id, true).unwrap();
        store
            .record_usage(
                &usage_copy.id,
                "inferway",
                "qwen",
                crate::provider::Usage {
                    prompt_tokens: Some(2),
                    completion_tokens: Some(2),
                    total_tokens: Some(4),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        let system_copy = stored(
            &store,
            "B (imported)",
            vec![
                Message::system("one"),
                Message::system("two"),
                Message::user("same"),
            ],
        );
        store.set_archived(&system_copy.id, true).unwrap();
        let project_copy = store.create("B (imported)", Some("/tmp/other")).unwrap();
        store.replace_messages(&project_copy.id, &t()).unwrap();
        store.set_archived(&project_copy.id, true).unwrap();
        // Round 286: a copy carrying only tool
        // outcomes is guarded like a usage carrier.
        let tool_copy = stored(&store, "B (imported)", t());
        store.set_archived(&tool_copy.id, true).unwrap();
        store
            .record_tool_outcome(&tool_copy.id, None, "bash", true)
            .unwrap();

        let before = store.list().unwrap();
        let plan = plan_duplicate_delete(&store).unwrap();
        assert_eq!(store.list().unwrap(), before, "planning is read-only");
        let would: Vec<&str> = plan
            .would_delete
            .iter()
            .map(|c| c.member.session.id.as_str())
            .collect();
        assert_eq!(would.len(), 2, "{plan:?}");
        assert!(would.contains(&plain_archived.id.as_str()));
        assert!(would.contains(&same_project.id.as_str()));
        assert!(plan.would_delete_payload_bytes() > 0);
        let reason_for = |id: &str| {
            plan.skipped
                .iter()
                .find(|s| s.member.session.id == id)
                .map(|s| s.reason.as_str())
                .unwrap_or("")
        };
        assert_eq!(plan.skipped.len(), 7, "{plan:?}");
        assert!(reason_for(&active.id).contains("not archived"));
        assert!(reason_for(&pinned.id).contains("pinned"));
        assert!(reason_for(&wt_copy.id).contains("worktree-bound"));
        assert!(reason_for(&usage_copy.id).contains("usage record"));
        assert!(reason_for(&system_copy.id).contains("system message"));
        assert!(reason_for(&project_copy.id).contains("project binding"));
        assert!(reason_for(&tool_copy.id).contains("tool outcome"));
    }

    #[test]
    fn dedupe_delete_archived_copies_keeps_keeper_and_is_idempotent() {
        let store = SessionStore::open_in_memory().unwrap();
        let t = || vec![Message::user("fix"), Message::assistant("done")];
        let keeper = store.create("Fix", Some("/tmp/proj")).unwrap();
        store
            .replace_messages(
                &keeper.id,
                &[
                    Message::system("i"),
                    Message::user("fix"),
                    Message::assistant("done"),
                ],
            )
            .unwrap();
        store.set_todos(&keeper.id, &sample_todos()).unwrap();
        let archived_copy = stored(&store, "Fix (imported)", t());
        store.set_todos(&archived_copy.id, &sample_todos()).unwrap();
        store.set_archived(&archived_copy.id, true).unwrap();
        // An active copy in the same group survives: it has not
        // been through the reversible archive step.
        let active_copy = stored(&store, "Fix (imported)", t());
        store.set_todos(&active_copy.id, &sample_todos()).unwrap();
        let keeper_before = store.get(&keeper.id).unwrap().unwrap();

        let outcome = delete_archived_duplicate_copies(&store).unwrap();
        assert_eq!(outcome.deleted.len(), 1);
        assert_eq!(outcome.deleted[0].member.session.id, archived_copy.id);
        assert_eq!(outcome.deleted[0].keeper_id, keeper.id);
        assert_eq!(outcome.skipped.len(), 1);
        assert!(outcome.skipped[0].reason.contains("not archived"));
        assert!(
            store.get(&archived_copy.id).unwrap().is_none(),
            "copy deleted"
        );
        assert_eq!(store.list_messages(&archived_copy.id).unwrap().len(), 0);
        assert_eq!(store.get_todos(&archived_copy.id).unwrap().len(), 0);
        assert!(
            store.get(&active_copy.id).unwrap().is_some(),
            "active copy kept"
        );
        assert_eq!(
            store.get(&keeper.id).unwrap().unwrap(),
            keeper_before,
            "keeper untouched"
        );
        assert_eq!(store.list_messages(&keeper.id).unwrap().len(), 3);
        assert_eq!(store.get_todos(&keeper.id).unwrap().len(), 1);
        // Search finds the keeper (and the active copy), never
        // the deleted one.
        let hits = store.search("fix", 10).unwrap();
        assert!(hits.iter().any(|h| h.session_id == keeper.id));
        assert!(!hits.iter().any(|h| h.session_id == archived_copy.id));
        // Idempotent: nothing left that is eligible.
        let again = delete_archived_duplicate_copies(&store).unwrap();
        assert!(again.deleted.is_empty());
        assert_eq!(store.list().unwrap().len(), 2);
    }

    #[test]
    fn delete_archived_sessions_aborts_all_on_a_changed_row() {
        let store = SessionStore::open_in_memory().unwrap();
        let a = stored(&store, "A", vec![Message::user("x")]);
        store.set_archived(&a.id, true).unwrap();
        let b = stored(&store, "B", vec![Message::user("y")]);
        // b is active (unarchived after preview): the whole
        // batch aborts and a is not deleted either.
        assert!(store
            .delete_archived_sessions(&[a.id.clone(), b.id.clone()])
            .is_err());
        assert!(store.get(&a.id).unwrap().is_some());
        assert!(store.get(&b.id).unwrap().is_some());
        // Pinned, duplicate and unknown ids abort too; empty
        // is a no-op.
        store.set_pinned(&b.id, true).unwrap();
        assert!(store
            .delete_archived_sessions(std::slice::from_ref(&b.id))
            .is_err());
        assert!(store
            .delete_archived_sessions(&[a.id.clone(), a.id.clone()])
            .is_err());
        assert!(store.get(&a.id).unwrap().is_some());
        assert!(store.delete_archived_sessions(&["nope".into()]).is_err());
        assert_eq!(store.delete_archived_sessions(&[]).unwrap(), 0);
        assert_eq!(
            store
                .delete_archived_sessions(std::slice::from_ref(&a.id))
                .unwrap(),
            1
        );
        assert!(store.get(&a.id).unwrap().is_none());
    }

    #[test]
    fn backup_includes_children_and_restore_relinks_them() {
        // Round 246: whole-library backup carries
        // child sessions; restore relinks them under
        // the restored parent; a second skip-duplicates
        // restore is a no-op for children too; a single
        // import of a child export is top-level with
        // the agent label kept.
        let store = SessionStore::open_in_memory().unwrap();
        let parent = store.create("parent", None).unwrap();
        store
            .replace_messages(&parent.id, &[Message::user("delegate")])
            .unwrap();
        let child = store
            .create_child_session(&parent.id, "@explore: find parser", None, "explore")
            .unwrap();
        store
            .replace_messages(
                &child.id,
                &[Message::user("find it"), Message::assistant("found")],
            )
            .unwrap();
        let dir = std::env::temp_dir().join(format!("boc-backup-child-{}", uuid::Uuid::new_v4()));
        let outcome = backup_sessions(&store, &dir, "2026-12-18T00:00:00Z", false).unwrap();
        assert_eq!(outcome.entries.len(), 2, "parent + child backed up");

        let target = SessionStore::open_in_memory().unwrap();
        let restored = restore_sessions(&target, &dir, false).unwrap();
        assert_eq!(restored.imported.len(), 2);
        assert_eq!(target.list().unwrap().len(), 1, "child not top-level");
        let new_parent = &target.list().unwrap()[0];
        let children = target.list_children(&new_parent.id).unwrap();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].session.agent_name.as_deref(), Some("explore"));
        assert_eq!(children[0].message_count, 2);

        let again = restore_sessions_with_options(&target, &dir, false, true).unwrap();
        assert_eq!(
            again.imported.len(),
            0,
            "second restore skips parent and child"
        );
        assert_eq!(again.skipped_duplicates.len(), 2);
        assert_eq!(target.list_all().unwrap().len(), 2);

        // Single import of the child export: top-level, labelled.
        let (_, text, _) = export_from_store(
            &store,
            &child.id,
            ExportFormat::Json,
            "2026-12-18T00:00:00Z",
        )
        .unwrap()
        .unwrap();
        assert!(text.contains("\"parent_session_id\""));
        let parsed = parse_session_export(&text).unwrap();
        assert_eq!(parsed.agent_name.as_deref(), Some("explore"));
        let single = SessionStore::open_in_memory().unwrap();
        let imported = import_session(&single, parsed, false).unwrap();
        assert!(!imported.session.is_child());
        assert_eq!(imported.session.agent_name.as_deref(), Some("explore"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn summary_travels_export_import_backup_and_fork() {
        // Round 271: stored summary in Markdown +
        // JSON (stale named), restored on import
        // with provenance/timestamp, carried by
        // backup/verify/restore, copied by a full
        // fork and not by a truncated one.
        let store = SessionStore::open_in_memory().unwrap();
        let s = store.create("Parser fix", None).unwrap();
        store
            .replace_messages(
                &s.id,
                &[Message::user("fix it"), Message::assistant("done")],
            )
            .unwrap();
        store
            .restore_session_summary(
                &s.id,
                &SessionSummary {
                    summary: "## Goal\nFix the parser.".into(),
                    model: Some("inferway/qwen/s".into()),
                    message_count: 1,
                    updated_at: 1_700_000_000_000,
                },
            )
            .unwrap();
        let (_, md, _) = export_from_store(&store, &s.id, ExportFormat::Markdown, "t")
            .unwrap()
            .unwrap();
        assert!(md.contains("## Session summary"), "{md}");
        assert!(md.contains("## Goal\nFix the parser."), "{md}");
        assert!(md.contains("inferway/qwen/s"), "{md}");
        assert!(md.contains("covering 1 message(s)"), "{md}");
        assert!(md.contains("stale"), "{md}");
        let (_, json, _) = export_from_store(&store, &s.id, ExportFormat::Json, "t")
            .unwrap()
            .unwrap();
        let value: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["summary"]["summary"], "## Goal\nFix the parser.");
        assert_eq!(value["summary"]["stale"], true);
        assert_eq!(value["summary"]["updated_at_ms"], 1_700_000_000_000i64);

        // Import restores it exactly; duplicate
        // skipping then matches (summary included).
        let target = SessionStore::open_in_memory().unwrap();
        let parsed = parse_session_export(&json).unwrap();
        assert!(parsed.summary.is_some());
        let outcome = import_session(&target, parsed, false).unwrap();
        assert!(outcome.has_summary);
        let restored = target
            .session_summary(&outcome.session.id)
            .unwrap()
            .unwrap();
        assert_eq!(restored.summary, "## Goal\nFix the parser.");
        assert_eq!(restored.updated_at, 1_700_000_000_000);
        assert_eq!(restored.message_count, 1);
        let again =
            import_session_with_options(&target, parse_session_export(&json).unwrap(), false, true)
                .unwrap();
        assert!(matches!(again, ImportAttempt::SkippedDuplicate(_)));
        // A copy without the summary is not an exact
        // duplicate of the summary-carrying import:
        // skipping must not lose the summary.
        let mut bare: Value = serde_json::from_str(&json).unwrap();
        bare["summary"] = Value::Null;
        let bare_parsed = parse_session_export(&bare.to_string()).unwrap();
        assert!(bare_parsed.summary.is_none());
        assert!(find_duplicate_session(&target, &bare_parsed)
            .unwrap()
            .is_none());

        // Backup manifest + verify + restore.
        let dir = backup_temp_dir("summary");
        let backup = backup_sessions(&store, &dir, "t", false).unwrap();
        assert!(backup.entries[0].has_summary);
        let manifest = std::fs::read_to_string(dir.join(BACKUP_MANIFEST)).unwrap();
        assert!(manifest.contains("\"summary\": true"), "{manifest}");
        let verified = verify_backup(&dir).unwrap();
        assert_eq!(verified.summaries, 1);
        assert!(verified.entries[0].has_summary);
        let fresh = SessionStore::open_in_memory().unwrap();
        let restored_all = restore_sessions(&fresh, &dir, false).unwrap();
        assert_eq!(restored_all.summaries_restored, 1);
        assert!(fresh
            .session_summary(&restored_all.imported[0].session.id)
            .unwrap()
            .is_some());
        std::fs::remove_dir_all(&dir).unwrap();

        // Full fork copies; truncated fork does not.
        let full = store.fork(&s.id, None, None).unwrap().unwrap();
        assert_eq!(
            store.session_summary(&full.id).unwrap().unwrap().summary,
            "## Goal\nFix the parser."
        );
        let truncated = store.fork(&s.id, None, Some(1)).unwrap().unwrap();
        assert!(store.session_summary(&truncated.id).unwrap().is_none());
    }

    #[test]
    fn import_refuses_hostile_summaries_and_older_exports_still_import() {
        // Round 271: untrusted summary validation.
        let base = |summary: Value| {
            serde_json::json!({
                "format": EXPORT_FORMAT, "version": EXPORT_VERSION,
                "session": {"title": "T"},
                "messages": [{"role": "user", "content": "hi"}],
                "todos": [], "summary": summary,
            })
            .to_string()
        };
        for (summary, needle) in [
            (
                serde_json::json!({"summary": "  ", "message_count": 1, "updated_at_ms": 1}),
                "empty",
            ),
            (
                serde_json::json!({"summary": "x".repeat(4001), "message_count": 1, "updated_at_ms": 1}),
                "over",
            ),
            (
                serde_json::json!({"summary": "ok", "updated_at_ms": 1}),
                "missing",
            ),
            (
                serde_json::json!({"summary": "ok", "message_count": -1, "updated_at_ms": 1}),
                "out of range",
            ),
            (
                serde_json::json!({"summary": "ok", "message_count": 1, "updated_at_ms": -5}),
                "negative",
            ),
        ] {
            let err = parse_session_export(&base(summary)).unwrap_err();
            assert!(err.contains(needle), "{err}");
        }
        // Controls are sanitized, model label cleaned.
        let parsed = parse_session_export(&base(serde_json::json!({
            "summary": "a\u{7}b", "model": "m\u{7}odel",
            "message_count": 1, "updated_at_ms": 7,
        })))
        .unwrap();
        assert_eq!(parsed.summary.as_ref().unwrap().summary, "ab");
        assert_eq!(parsed.summary.unwrap().model.as_deref(), Some("model"));
        // Older export: no summary field at all.
        let older = serde_json::json!({
            "format": EXPORT_FORMAT, "version": EXPORT_VERSION,
            "session": {"title": "T"},
            "messages": [{"role": "user", "content": "hi"}], "todos": [],
        })
        .to_string();
        assert!(parse_session_export(&older).unwrap().summary.is_none());
    }

    #[test]
    fn dedupe_keeper_prefers_summary_and_delete_skips_summary_copy() {
        // Round 271: a copy carrying a summary the
        // keeper lacks is warned about and never
        // delete-eligible.
        let store = SessionStore::open_in_memory().unwrap();
        let mk = |title: &str, summary: bool| {
            let s = store.create(title, None).unwrap();
            store
                .replace_messages(&s.id, &[Message::user("same")])
                .unwrap();
            if summary {
                store
                    .set_session_summary(&s.id, "## Goal\nSame.", None, 1)
                    .unwrap();
            }
            s
        };
        let plain = mk("Same", false);
        let with = mk("Same (imported)", true);
        let report = find_duplicate_groups(&store).unwrap();
        assert_eq!(report.groups.len(), 1);
        let group = &report.groups[0];
        assert_eq!(
            group.members[0].session.id, with.id,
            "summary copy is keeper"
        );
        assert!(group.members[0]
            .keeper_reasons
            .iter()
            .any(|r| r.contains("session summary")));
        // Archive both copies' non-keeper path:
        // deleting the plain archived copy is fine,
        // but if the summary copy were the archived
        // non-keeper it would be skipped. Force that
        // shape with a third identical summary copy
        // as keeper and archive `with`.
        let _ = plain;
        store.set_archived(&with.id, true).unwrap();
        let plan = plan_duplicate_delete(&store).unwrap();
        // Keeper is still the summary copy (rank
        // beats archive state), so nothing deletes
        // the summary away.
        assert!(plan
            .would_delete
            .iter()
            .all(|c| c.member.session.id != with.id));
    }
}
