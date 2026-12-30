//! Built-in agent tools: read/write/edit files, the multi-file
//! `apply_patch` envelope (see [`crate::patch`]), search, bash, LSP
//! diagnostics ([`crate::lsp`]), gated web fetch/search
//! ([`crate::web`]), the session task list (`todo_write`/`todo_read`,
//! see [`crate::todos`]),
//! and — registered by the shell/CLI, not built in — the read-only
//! subagent `task` tool (see [`crate::subagent`]).
//!
//! Every file path is sandboxed to the project root: `..` escapes,
//! absolute paths outside the root, and symlinks pointing outside are
//! rejected. `bash` runs with `cwd` = project root (or a sandboxed
//! in-root `workdir`, round 349) but is *not* itself
//! sandboxed — gate it (and anything else) through the approval hook.
//! `write_file`/`edit_file` capture an undo snapshot before mutating
//! (see [`crate::snapshots`]); `bash` mutations are not captured.
//! When the caller installs formatter settings (round 222,
//! [`crate::formatters`]), a successful write/edit then runs the
//! matching formatter before the snapshot commits, so undo/redo
//! and diff review see the formatted content.
//!
//! The approval hook is deliberately simple and local to this module:
//! `&dyn Fn(tool_name, arguments) -> bool`. A richer permission gate can
//! be adapted to that signature by the caller.

use crate::snapshots::SnapshotStore;
use crate::todos::{TodoReadTool, TodoStore, TodoWriteTool};
use crate::types::ToolCall;
use anyhow::{anyhow, Context};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Approval hook consulted before a tool runs. Return `true` to allow.
/// `Send + Sync` so agent-run futures stay `Send` (spawnable from a
/// Tauri command, and awaitable inside the subagent `task` tool);
/// stateful approval belongs in `agent::PermissionGateHook`.
pub type ApprovalHook<'a> = &'a (dyn Fn(&str, &Value) -> bool + Send + Sync);

/// Approval hook that allows everything (tests, trusted runs).
pub fn approve_all(_name: &str, _args: &Value) -> bool {
    true
}

/// Approval hook that denies everything.
pub fn deny_all(_name: &str, _args: &Value) -> bool {
    false
}

/// A cloneable stop switch for one turn (round 90;
/// defined here since round 382 so a tool's
/// execution context can carry it — `agent`
/// re-exports it under its original path). The
/// caller keeps a clone, hands one to
/// `AgentLoop::with_cancel_token` (and to the
/// subagent `task` tool, so children stop too), and
/// calls [`CancelToken::cancel`] from wherever the
/// stop gesture lives — a UI button, Esc, Ctrl+C.
/// Cancelling is idempotent and one-way: a token is
/// per-turn, never reset and reused.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    inner: Arc<CancelInner>,
}

#[derive(Debug, Default)]
struct CancelInner {
    cancelled: AtomicBool,
    notify: tokio::sync::Notify,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pull the switch. Every clone sees it; later calls are no-ops.
    pub fn cancel(&self) {
        if !self.inner.cancelled.swap(true, Ordering::SeqCst) {
            self.inner.notify.notify_waiters();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::SeqCst)
    }

    /// Resolve once cancelled (immediately if already). The
    /// notified future is pinned and enabled before the flag is
    /// re-checked, so a cancel racing the wait cannot be lost.
    pub async fn cancelled(&self) {
        loop {
            if self.is_cancelled() {
                return;
            }
            let notified = self.inner.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }
}

/// Round 382: who is calling a tool, for tools
/// that report it to code they run (custom tools'
/// OpenCode-shaped `context.sessionID` /
/// `messageID` / `callID` / `agent` / `abort`).
/// Every field is optional and honestly absent
/// when the caller does not know it — an ephemeral
/// (`--no-save`) turn has no session ID to give,
/// a direct registry call has no message/call ID.
/// Values are identifiers only, never prompt text,
/// arguments or secrets; consumers that hand them
/// to a subprocess validate their shape first
/// (see `custom_tools`).
#[derive(Debug, Clone, Default)]
pub struct ToolInvocationContext {
    /// Stored session this turn belongs to.
    pub session_id: Option<String>,
    /// Assistant message that issued the call
    /// (set per step by the agent loop).
    pub message_id: Option<String>,
    /// Model-issued tool call ID (set per call by
    /// the registry).
    pub call_id: Option<String>,
    /// Primary agent name (`build` / `plan`, or a
    /// custom agent's name).
    pub agent: Option<String>,
    /// The turn's stop switch, when one is wired.
    pub cancel_token: Option<CancelToken>,
}

/// OpenCode `tool_output` defaults (round 235):
/// a tool result is truncated past 2,000 lines
/// or 51,200 bytes, whichever comes first.
pub const DEFAULT_TOOL_OUTPUT_MAX_LINES: usize = 2_000;
pub const DEFAULT_TOOL_OUTPUT_MAX_BYTES: usize = 51_200;
/// Accepted config ranges (round 235). The caps
/// keep a typo'd trusted value from handing the
/// model megabytes of tool output per call.
pub const MAX_TOOL_OUTPUT_MAX_LINES: usize = 100_000;
pub const MAX_TOOL_OUTPUT_MAX_BYTES: usize = 4_194_304;

/// Effective `tool_output` settings (round 235,
/// OpenCode parity rows 5/6): `max_lines` /
/// `max_bytes` merged live by
/// `crate::merged_config` (trusted/user layers
/// field-for-field, project tighten-only), each
/// with the layer that set it. `None` = the
/// OpenCode default above. Unlike OpenCode, the
/// full output is *not* written to a truncation
/// directory — tool output can carry secrets
/// (a read `.env`, a bash env dump), so only the
/// labelled preview survives.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ToolOutputSettings {
    pub max_lines: Option<usize>,
    pub max_lines_source: Option<String>,
    pub max_bytes: Option<usize>,
    pub max_bytes_source: Option<String>,
}

impl ToolOutputSettings {
    pub fn effective_max_lines(&self) -> usize {
        self.max_lines
            .unwrap_or(DEFAULT_TOOL_OUTPUT_MAX_LINES)
            .clamp(1, MAX_TOOL_OUTPUT_MAX_LINES)
    }

    pub fn effective_max_bytes(&self) -> usize {
        self.max_bytes
            .unwrap_or(DEFAULT_TOOL_OUTPUT_MAX_BYTES)
            .clamp(1, MAX_TOOL_OUTPUT_MAX_BYTES)
    }

    pub fn is_empty(&self) -> bool {
        self.max_lines.is_none() && self.max_bytes.is_none()
    }

    /// Cap one tool result at the effective
    /// limits. `tail` keeps the last lines/bytes
    /// (the `bash` tool: the end of a build log
    /// is where the failure is); everything else
    /// keeps the head. A result already carrying
    /// our truncation note is left alone, so the
    /// registry's global cut never double-notes a
    /// tool that already applied these settings.
    pub fn truncate_output(&self, s: String, tail: bool) -> String {
        let max_lines = self.effective_max_lines();
        let max_bytes = self.effective_max_bytes();
        let total_bytes = s.len();
        let total_lines = s.lines().count();
        if total_lines <= max_lines && total_bytes <= max_bytes {
            return s;
        }
        if s.contains("\n\u{2026}[tool output truncated:") {
            return s;
        }
        let lines: Vec<&str> = s.lines().collect();
        let kept_lines: Vec<&str> = if tail {
            lines[lines.len().saturating_sub(max_lines)..].to_vec()
        } else {
            lines[..max_lines.min(lines.len())].to_vec()
        };
        let mut kept = kept_lines.join("\n");
        if kept.len() > max_bytes {
            kept = if tail {
                let mut start = kept.len() - max_bytes;
                while !kept.is_char_boundary(start) {
                    start += 1;
                }
                kept[start..].to_string()
            } else {
                let mut end = max_bytes;
                while !kept.is_char_boundary(end) {
                    end -= 1;
                }
                kept[..end].to_string()
            };
        }
        let kept_line_count = kept.lines().count();
        let kept_bytes = kept.len();
        format!(
            "{kept}\n\u{2026}[tool output truncated: kept {} {kept_line_count} of {total_lines} lines, \
             {kept_bytes} of {total_bytes} bytes (tool_output max_lines={max_lines}, \
             max_bytes={max_bytes}); full output was not saved]",
            if tail { "last" } else { "first" }
        )
    }
}

/// One `watcher.ignore` pattern (round 238) with
/// the config layer that named it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct WatcherEntry {
    pub pattern: String,
    pub source: String,
}

/// Effective `watcher` settings (round 238,
/// OpenCode parity rows 5/6/27): the
/// `watcher.ignore` glob list merged live by
/// `crate::merged_config` (entries union across
/// global, `OPENCODE_CONFIG`, user and project
/// layers — ignoring more is tighten-only, so a
/// checkout may add patterns but no layer can
/// remove another's). There is no file watcher
/// in this build; the patterns govern the
/// discovery walks a watcher would feed — the
/// `search` tool walk and the `@` file list —
/// pruning matching dirs/files even when
/// `respect_gitignore=false`. They never block
/// an explicit `read_file`/`@file` mention:
/// ignoring is about discovery noise, not
/// access control.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct WatcherSettings {
    pub entries: Vec<WatcherEntry>,
}

/// Most `watcher.ignore` patterns one layer may
/// name; the merged total is capped in
/// `crate::merged_config`.
pub const MAX_WATCHER_PATTERNS_PER_LAYER: usize = 64;

impl WatcherSettings {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Is `rel` (root-relative, `/`-separated)
    /// ignored? A pattern also matches everything
    /// under a directory it matches, and a
    /// trailing `/**` prunes the named directory
    /// itself (`dist/**` hides `dist`, not just
    /// its contents).
    pub fn is_ignored(&self, rel: &str, _is_dir: bool) -> bool {
        if self.entries.is_empty() || rel.is_empty() {
            return false;
        }
        let parts: Vec<&str> = rel.split('/').collect();
        self.entries.iter().any(|entry| {
            let pattern = entry.pattern.as_str();
            let base = pattern.strip_suffix("/**");
            (1..=parts.len()).any(|end| {
                let prefix = parts[..end].join("/");
                glob_match(pattern, &prefix) || base.is_some_and(|base| glob_match(base, &prefix))
            })
        })
    }
}

/// Validate/normalize one `watcher.ignore`
/// pattern. The problem text never echoes the
/// value (it could be a secret pasted into the
/// wrong field). Absolute/`~/`/drive/`..`
/// patterns refuse: patterns are project-
/// relative globs. A leading `!` refuses too —
/// negation would re-include paths another
/// layer ignored, widening discovery, so it is
/// not supported here.
pub fn validate_watcher_pattern(raw: &str) -> Result<String, String> {
    let mut pattern = raw.trim().replace('\\', "/");
    while let Some(rest) = pattern.strip_prefix("./") {
        pattern = rest.to_string();
    }
    while pattern.len() > 1 && pattern.ends_with('/') {
        pattern.pop();
    }
    let drive = pattern.len() >= 3
        && pattern.as_bytes()[0].is_ascii_alphabetic()
        && pattern.as_bytes()[1] == b':'
        && pattern.as_bytes()[2] == b'/';
    if pattern.is_empty()
        || pattern.len() > 512
        || pattern.chars().any(char::is_control)
        || pattern.contains("{env:")
        || pattern.contains("{file:")
        || pattern.starts_with('/')
        || pattern.starts_with("~/")
        || pattern.starts_with('!')
        || drive
        || pattern.split('/').any(|seg| seg.is_empty() || seg == "..")
    {
        return Err("watcher.ignore entry is not a usable project-relative glob".to_string());
    }
    Ok(pattern)
}

/// Parse one layer's `watcher` value (round
/// 238) into entries carrying `source`.
/// Warnings are unprefixed (callers add the
/// layer) and name keys only — pattern values
/// are never echoed. Only `ignore` is applied;
/// any other key warns by name.
pub fn parse_watcher_value(
    value: &Value,
    source: &str,
    warnings: &mut Vec<String>,
) -> Vec<WatcherEntry> {
    let Some(map) = value.as_object() else {
        warnings.push("watcher is not an object and was ignored".to_string());
        return Vec::new();
    };
    let mut out: Vec<WatcherEntry> = Vec::new();
    for (key, field) in map {
        if key != "ignore" {
            if key.len() <= 64
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                warnings.push(format!("watcher.{key} is not applied here and was ignored"));
            } else {
                warnings
                    .push("watcher has a key that is not applied here and was ignored".to_string());
            }
            continue;
        }
        let Some(entries) = field.as_array() else {
            warnings.push("watcher.ignore is not an array and was ignored".to_string());
            continue;
        };
        let mut unusable = false;
        for entry in entries {
            let Some(text) = entry.as_str() else {
                unusable = true;
                continue;
            };
            match validate_watcher_pattern(text) {
                Ok(pattern) => {
                    if out.len() >= MAX_WATCHER_PATTERNS_PER_LAYER {
                        warnings.push(format!(
                            "more than {MAX_WATCHER_PATTERNS_PER_LAYER} watcher.ignore patterns; the rest were ignored"
                        ));
                        break;
                    }
                    if !out.iter().any(|seen| seen.pattern == pattern) {
                        out.push(WatcherEntry {
                            pattern,
                            source: source.to_string(),
                        });
                    }
                }
                Err(_) => unusable = true,
            }
        }
        if unusable {
            warnings.push(
                "a watcher.ignore entry is not a usable project-relative glob and was ignored"
                    .to_string(),
            );
        }
    }
    out
}

pub(crate) const SKIP_DIRS: [&str; 9] = [
    ".git",
    "target",
    "node_modules",
    ".hg",
    ".svn",
    ".next",
    ".cache",
    "__pycache__",
    ".venv",
];

// ---------------------------------------------------------------------------
// Sandbox
// ---------------------------------------------------------------------------

/// Execution context shared by all tools: the project root they are
/// sandboxed to, plus the undo snapshot store file mutations capture
/// into (`None` disables capture; registries install one by default).
#[derive(Debug, Clone)]
pub struct ToolContext {
    pub project_root: PathBuf,
    pub snapshots: Option<Arc<SnapshotStore>>,
    /// Round 234: capture is off because config
    /// (`snapshots: false`, trusted/user layers
    /// only) said so — write/edit say the edit
    /// cannot be undone instead of silently
    /// skipping capture like a bare context.
    pub snapshots_disabled: bool,
    /// Formatter settings for write/edit (round
    /// 222); `None` (the default) never formats.
    /// The shell/CLI discover them per turn from
    /// user/global config (project config may only
    /// tighten — see [`crate::formatters`]).
    pub formatters: Option<Arc<crate::formatters::FormatterSettings>>,
    /// `tool_output` limits for this turn (round
    /// 235); the default is OpenCode's
    /// 2,000 lines / 51,200 bytes. The shell/CLI
    /// install the merged config value per turn;
    /// subagent children inherit the parent's.
    pub tool_output: ToolOutputSettings,
    /// Configured `shell` for the `bash` tool
    /// (round 236); the default is the platform
    /// shell (`sh -c` / `cmd /C`). The shell/CLI
    /// install the merged config value per turn
    /// (trusted/user layers only — a project
    /// value never reaches here); subagent
    /// children are read-only and never run it.
    pub shell: crate::shell_escape::ShellSettings,
    /// `watcher.ignore` patterns for this turn
    /// (round 238); empty by default. The
    /// shell/CLI install the merged config value
    /// per turn; subagent children inherit the
    /// parent's. Prunes the `search` walk only —
    /// explicit reads are never blocked.
    pub watcher: WatcherSettings,
    /// Effective `lsp` config for this turn
    /// (round 279); default = no layer said, the
    /// on-demand gated tool stays available. The
    /// shell/CLI install the merged value per
    /// turn; a full-access General child inherits
    /// the parent's (read-only children never get
    /// the tool).
    pub lsp: crate::lsp::LspSettings,
    /// Effective `websearch` config for this turn
    /// (round 342); default = unconfigured keyless
    /// search. The shell/CLI install the merged
    /// value per turn; subagent children inherit
    /// the parent's, so a delegation cannot search
    /// through a provider (or at all) when config
    /// said otherwise.
    pub websearch: crate::web::WebSearchSettings,
    /// Who is calling (round 382): session /
    /// message / call / agent identifiers and the
    /// turn stop switch, for custom tools'
    /// OpenCode-shaped context. Default = all
    /// absent. The shell/CLI install session +
    /// agent per turn, the agent loop installs the
    /// token and per-step message ID, and the
    /// registry installs the per-call ID.
    /// Subagent children do NOT inherit it — a
    /// child is a different agent/session, and
    /// custom tools are never offered to children.
    pub invocation: ToolInvocationContext,
}

impl ToolContext {
    pub fn new(project_root: impl Into<PathBuf>) -> Self {
        Self {
            project_root: project_root.into(),
            snapshots: None,
            snapshots_disabled: false,
            formatters: None,
            tool_output: ToolOutputSettings::default(),
            shell: crate::shell_escape::ShellSettings::default(),
            watcher: WatcherSettings::default(),
            lsp: crate::lsp::LspSettings::default(),
            websearch: crate::web::WebSearchSettings::default(),
            invocation: ToolInvocationContext::default(),
        }
    }

    /// Context whose `write_file`/`edit_file` mutations capture undo
    /// snapshots into `snapshots` (shared with the caller, which owns
    /// undo/redo).
    pub fn with_snapshots(project_root: impl Into<PathBuf>, snapshots: Arc<SnapshotStore>) -> Self {
        Self {
            project_root: project_root.into(),
            snapshots: Some(snapshots),
            snapshots_disabled: false,
            formatters: None,
            tool_output: ToolOutputSettings::default(),
            shell: crate::shell_escape::ShellSettings::default(),
            watcher: WatcherSettings::default(),
            lsp: crate::lsp::LspSettings::default(),
            websearch: crate::web::WebSearchSettings::default(),
            invocation: ToolInvocationContext::default(),
        }
    }

    /// Run the matching formatter after a
    /// successful `write_file`/`edit_file` and
    /// return the final on-disk content plus the
    /// note for the tool result. Without settings
    /// (or with formatting off) the written content
    /// stands and no process runs. A formatter
    /// that deletes or garbles the file is reported
    /// in the note; the final content is whatever
    /// is on disk afterwards (`None` = gone), so
    /// the undo snapshot commits the truth.
    pub(crate) async fn format_after_write(
        &self,
        path: &Path,
        written: String,
    ) -> (Option<String>, String) {
        let Some(settings) = &self.formatters else {
            return (Some(written), String::new());
        };
        if !settings.enabled {
            return (Some(written), String::new());
        }
        let outcome = settings.format_file(&self.root_abs(), path).await;
        let Some(note) = outcome.note else {
            return (Some(written), String::new());
        };
        match tokio::fs::read_to_string(path).await {
            Ok(final_content) => (Some(final_content), format!("\n(note: {note})")),
            Err(_) => (
                None,
                format!("\n(note: {note}; the file could not be read back afterwards)"),
            ),
        }
    }

    /// Absolute, lexically-normalized project root.
    pub(crate) fn root_abs(&self) -> PathBuf {
        let root = if self.project_root.is_absolute() {
            self.project_root.clone()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(&self.project_root)
        };
        normalize_lexically(&root)
    }

    /// Resolve `path` (relative to the root, or absolute inside it) to an
    /// absolute path guaranteed to stay inside the project root.
    /// Rejects `..` escapes and symlink escapes.
    pub fn resolve(&self, path: &str) -> anyhow::Result<PathBuf> {
        if path.trim().is_empty() {
            return Err(anyhow!("path must not be empty"));
        }
        let root = self.root_abs();
        let candidate = {
            let p = Path::new(path);
            if p.is_absolute() {
                normalize_lexically(p)
            } else {
                normalize_lexically(&root.join(p))
            }
        };
        if candidate != root && !candidate.starts_with(&root) {
            return Err(anyhow!(
                "path '{path}' escapes the project root ({})",
                root.display()
            ));
        }
        // Symlink check: canonicalize the deepest existing ancestor and
        // make sure it still lands inside the canonical root.
        if let Ok(canon_root) = root.canonicalize() {
            let mut ancestor: &Path = &candidate;
            loop {
                match ancestor.canonicalize() {
                    Ok(canon) => {
                        if canon != canon_root && !canon.starts_with(&canon_root) {
                            return Err(anyhow!(
                                "path '{path}' escapes the project root via a symlink"
                            ));
                        }
                        break;
                    }
                    Err(_) => {
                        // F-06: canonicalize fails for a dangling symlink, so
                        // walking past it to the parent used to let write_file
                        // follow the link and create its target OUTSIDE the
                        // root. Refuse any unresolved component that is itself
                        // a symlink/reparse point, including symlink loops.
                        if std::fs::symlink_metadata(ancestor)
                            .map(|meta| meta.file_type().is_symlink())
                            .unwrap_or(false)
                        {
                            return Err(anyhow!(
                                "path '{path}' escapes the project root via a dangling symlink"
                            ));
                        }
                        match ancestor.parent() {
                            Some(parent) => ancestor = parent,
                            None => break,
                        }
                    }
                }
            }
        }
        Ok(candidate)
    }

    /// Path relative to the root, for display in tool output.
    pub fn relative(&self, path: &Path) -> String {
        path.strip_prefix(self.root_abs())
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }
}

/// Lexically resolve `.` and `..` without touching the filesystem.
fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Tool trait + registry
// ---------------------------------------------------------------------------

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    /// JSON Schema for the tool's arguments object.
    fn parameters_schema(&self) -> Value;
    /// Whether this tool can mutate anything (files, processes, or
    /// remote state). Defaults to `false` — a tool is mutating
    /// until it declares otherwise — so plan mode
    /// (`crate::types::AgentMode::Plan`) only ever offers tools
    /// that explicitly opt in here. MCP tools never opt in: a
    /// server's `readOnlyHint` is an unverified claim. The todo tools
    /// and the subagent `task` tool opt in because neither can mutate
    /// the project (see their module docs).
    fn read_only(&self) -> bool {
        false
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String>;

    /// OpenAI tool definition: `{"type":"function","function":{...}}`.
    fn definition(&self) -> Value {
        json!({
            "type": "function",
            "function": {
                "name": self.name(),
                "description": self.description(),
                "parameters": self.parameters_schema(),
            }
        })
    }
}

/// A shared tool can be registered while the caller
/// keeps a handle (round 220: the shell/CLI run
/// `@mentioned` subagents through the same `task`
/// tool instance the registry offers the model).
#[async_trait]
impl<T: Tool + ?Sized> Tool for Arc<T> {
    fn name(&self) -> &str {
        (**self).name()
    }
    fn description(&self) -> &str {
        (**self).description()
    }
    fn parameters_schema(&self) -> Value {
        (**self).parameters_schema()
    }
    fn read_only(&self) -> bool {
        (**self).read_only()
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        (**self).execute(ctx, args).await
    }
}

/// A set of tools bound to one project root, sharing one task list
/// and one undo snapshot store with the caller (the shell keeps both
/// per session across turns; a fresh registry gets fresh stores).
pub struct ToolRegistry {
    ctx: ToolContext,
    tools: Vec<Box<dyn Tool>>,
    todos: Arc<TodoStore>,
    snapshots: Arc<SnapshotStore>,
    /// Round 244: non-read-only tools explicitly
    /// allowed in plan mode for this registry only
    /// (the Explore/Scout child registries' web
    /// tools). Empty everywhere else, so a primary
    /// plan turn is unchanged. The permission gate
    /// still decides each call — this only lifts
    /// the plan-mode execution guard for the named
    /// tools, never for anything else.
    plan_allowed: Vec<String>,
}

impl ToolRegistry {
    pub fn new(project_root: impl Into<PathBuf>) -> Self {
        let snapshots = Arc::new(SnapshotStore::new());
        Self {
            ctx: ToolContext::with_snapshots(project_root, snapshots.clone()),
            tools: Vec::new(),
            todos: Arc::new(TodoStore::new()),
            snapshots,
            plan_allowed: Vec::new(),
        }
    }

    /// Registry pre-loaded with all built-in tools, including the
    /// task-list tools bound to this registry's [`TodoStore`]. The
    /// subagent `task` tool is *not* built in — it needs the parent's
    /// provider, so the shell/CLI register it explicitly (which is
    /// also what makes subagent recursion impossible).
    pub fn with_builtins(project_root: impl Into<PathBuf>) -> Self {
        let mut registry = Self::new(project_root);
        registry.register(Box::new(ReadFileTool));
        registry.register(Box::new(WriteFileTool));
        registry.register(Box::new(EditFileTool));
        registry.register(Box::new(crate::patch::ApplyPatchTool));
        registry.register(Box::new(SearchTool));
        // Round 344: OpenCode `glob` beside `search`.
        registry.register(Box::new(GlobTool));
        // Round 345: OpenCode `grep` beside `search`.
        registry.register(Box::new(GrepTool));
        registry.register(Box::new(GitStatusTool));
        registry.register(Box::new(GitDiffTool));
        registry.register(Box::new(BashTool::default()));
        // Not read-only: LSP spawns a server that can execute
        // project code (build scripts), web tools are network
        // egress. Plan mode/subagents exclude all three; the
        // permission gate asks before first use (permissions.rs).
        registry.register(Box::new(crate::lsp::LspDiagnosticsTool::new()));
        // Round 280: OpenCode `lsp` operations on
        // the same pooled servers/gate.
        registry.register(Box::new(crate::lsp::LspTool::new()));
        registry.register(Box::new(crate::web::WebFetchTool::new()));
        registry.register(Box::new(crate::web::WebSearchTool::new()));
        registry.register(Box::new(TodoWriteTool::new(registry.todos.clone())));
        registry.register(Box::new(TodoReadTool::new(registry.todos.clone())));
        registry
    }

    /// The shared task list the todo tools read/write.
    pub fn todo_store(&self) -> Arc<TodoStore> {
        self.todos.clone()
    }

    /// The shared undo snapshot store file mutations capture into.
    pub fn snapshot_store(&self) -> Arc<SnapshotStore> {
        self.snapshots.clone()
    }

    /// Point the todo tools at an existing store (the shell's
    /// per-session list, loaded from SQLite). Re-registers the todo
    /// tools bound to `todos`; other tools are untouched.
    pub fn with_todo_store(mut self, todos: Arc<TodoStore>) -> Self {
        self.todos = todos;
        self.register(Box::new(TodoWriteTool::new(self.todos.clone())));
        self.register(Box::new(TodoReadTool::new(self.todos.clone())));
        self
    }

    /// Capture undo snapshots into an existing store (the shell's
    /// per-session stack, so undo survives across turns).
    pub fn with_snapshot_store(mut self, snapshots: Arc<SnapshotStore>) -> Self {
        self.ctx.snapshots = Some(snapshots.clone());
        self.snapshots = snapshots;
        self
    }

    /// Stop capturing new undo snapshots this
    /// turn (round 234, `snapshots: false` from
    /// trusted/user config). The store itself is
    /// kept, so edits captured earlier stay
    /// undoable; write/edit results say the new
    /// edit cannot be undone.
    pub fn without_snapshot_capture(mut self) -> Self {
        self.ctx.snapshots = None;
        self.ctx.snapshots_disabled = true;
        self
    }

    /// Format files after `write_file`/`edit_file`
    /// with these settings (round 222). Registries
    /// without this never format; subagent children
    /// are read-only and never get settings.
    pub fn with_formatters(mut self, formatters: crate::formatters::FormatterSettings) -> Self {
        self.ctx.formatters = Some(Arc::new(formatters));
        self
    }

    /// Cap tool results at these `tool_output`
    /// limits (round 235). Registries without
    /// this use OpenCode's defaults
    /// (2,000 lines / 51,200 bytes).
    pub fn with_tool_output(mut self, settings: ToolOutputSettings) -> Self {
        self.ctx.tool_output = settings;
        self
    }

    /// Run the `bash` tool through the configured
    /// `shell` (round 236, trusted/user config
    /// only). Registries without this use the
    /// platform default (`sh -c` / `cmd /C`).
    pub fn with_shell(mut self, settings: crate::shell_escape::ShellSettings) -> Self {
        self.ctx.shell = settings;
        self
    }

    /// Prune the `search` walk by these
    /// `watcher.ignore` patterns (round 238,
    /// merged config; project layers may add
    /// patterns, never remove another layer's).
    pub fn with_watcher(mut self, settings: WatcherSettings) -> Self {
        self.ctx.watcher = settings;
        self
    }

    /// Apply the merged `websearch` config (round
    /// 342): re-register `web_search` carrying the
    /// selected provider, or drop it entirely when
    /// `websearch: false` — a disabled search tool
    /// is not offered to the model, as in OpenCode.
    /// The permission rule stays; nothing here
    /// answers a prompt, and no key is stored.
    pub fn with_websearch(mut self, settings: crate::web::WebSearchSettings) -> Self {
        self.ctx.websearch = settings.clone();
        if settings.disabled {
            self.remove("web_search");
        } else if self.get("web_search").is_some() {
            // Only re-register where the tool already
            // stands: a read-only child registry must
            // not regain web_search from config alone.
            let config = crate::web::WebConfig {
                websearch: settings,
                ..Default::default()
            };
            self.register(Box::new(crate::web::WebSearchTool::with_config(config)));
        }
        self
    }

    /// Install who is calling (round 382):
    /// session/agent identifiers and the turn
    /// stop switch custom tools report as their
    /// OpenCode-shaped context. Identifiers only —
    /// nothing here widens what a tool may do,
    /// and the permission gate still decides
    /// every call.
    pub fn with_invocation_context(mut self, invocation: ToolInvocationContext) -> Self {
        self.ctx.invocation = invocation;
        self
    }

    /// Mutable form of
    /// [`Self::with_invocation_context`], for a
    /// caller that learns the session ID after
    /// the registry is built (the CLI creates or
    /// forks the session mid-turn-setup).
    pub fn set_invocation_context(&mut self, invocation: ToolInvocationContext) {
        self.ctx.invocation = invocation;
    }

    /// The installed invocation context (round 382).
    pub fn invocation_context(&self) -> &ToolInvocationContext {
        &self.ctx.invocation
    }

    /// Set one invocation field (round 382)
    /// without disturbing the others — the agent
    /// loop installs its stop switch and mode
    /// default around a caller's session/agent.
    pub fn set_invocation_session_id(&mut self, session_id: Option<String>) {
        self.ctx.invocation.session_id = session_id;
    }

    pub fn set_invocation_agent(&mut self, agent: Option<String>) {
        self.ctx.invocation.agent = agent;
    }

    pub fn set_invocation_cancel_token(&mut self, token: Option<CancelToken>) {
        self.ctx.invocation.cancel_token = token;
    }

    /// Apply the merged `lsp` config (round 279):
    /// re-register `lsp_diagnostics` and the
    /// round-280 `lsp` tool carrying the
    /// settings, or drop it entirely when config
    /// disables every server — a tool that can only
    /// refuse is not offered to the model. The
    /// permission rule stays; nothing here answers
    /// a prompt.
    pub fn with_lsp(mut self, settings: crate::lsp::LspSettings) -> Self {
        self.ctx.lsp = settings.clone();
        if settings.any_enabled() {
            self.register(Box::new(
                crate::lsp::LspDiagnosticsTool::new().with_settings(settings.clone()),
            ));
            self.register(Box::new(crate::lsp::LspTool::new().with_settings(settings)));
        } else {
            self.remove("lsp_diagnostics");
            self.remove("lsp");
        }
        self
    }

    /// Round 245: inherit the parent turn's execution
    /// context (undo snapshot store or its disabled
    /// state, formatters, configured shell,
    /// `tool_output` limits, `watcher.ignore`,
    /// `lsp` config) so a
    /// full-access General child's edits are undoable
    /// and formatted exactly like the primary's, and
    /// its `bash` runs the configured shell. The
    /// project root is not inherited — the registry's
    /// own root stands. Neither is the invocation
    /// context (round 382): a child is a different
    /// agent/session, so the parent's identifiers
    /// must not be reported as the child's.
    pub fn inherit_context(mut self, parent: &ToolContext) -> Self {
        self.ctx.snapshots = parent.snapshots.clone();
        if let Some(store) = &parent.snapshots {
            self.snapshots = store.clone();
        }
        self.ctx.snapshots_disabled = parent.snapshots_disabled;
        self.ctx.formatters = parent.formatters.clone();
        self.ctx.shell = parent.shell.clone();
        self.ctx.tool_output = parent.tool_output.clone();
        self.ctx.watcher = parent.watcher.clone();
        // Round 342: the child's web_search runs
        // under the parent's websearch config (or
        // is absent when disabled).
        let websearch = parent.websearch.clone();
        self.ctx.websearch = websearch.clone();
        if websearch.disabled {
            self.remove("web_search");
        } else if websearch.is_configured() && self.get("web_search").is_some() {
            let config = crate::web::WebConfig {
                websearch,
                ..Default::default()
            };
            self.register(Box::new(crate::web::WebSearchTool::with_config(config)));
        }
        // Round 279: the child's lsp_diagnostics
        // (General only; read-only children have it
        // removed after this) runs under the same
        // merged config as the parent's.
        let lsp = parent.lsp.clone();
        self.ctx.lsp = lsp.clone();
        if lsp.any_enabled() {
            self.register(Box::new(
                crate::lsp::LspDiagnosticsTool::new().with_settings(lsp.clone()),
            ));
            self.register(Box::new(crate::lsp::LspTool::new().with_settings(lsp)));
        } else {
            self.remove("lsp_diagnostics");
            self.remove("lsp");
        }
        self
    }

    /// Drop a tool by name (returns whether one was present). Used to
    /// build the subagent child's registry without todo/task tools.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.tools.len();
        self.tools.retain(|t| t.name() != name);
        self.tools.len() != before
    }

    pub fn register(&mut self, tool: Box<dyn Tool>) {
        self.tools.retain(|t| t.name() != tool.name());
        self.tools.push(tool);
    }

    /// Register several tools at once (e.g. every tool of a connected
    /// MCP server — see `mcp::client::ConnectedMcpServer::register_into`).
    /// Same-name tools replace earlier ones, as with [`Self::register`].
    pub fn register_many(&mut self, tools: impl IntoIterator<Item = Box<dyn Tool>>) {
        for tool in tools {
            self.register(tool);
        }
    }

    pub fn context(&self) -> &ToolContext {
        &self.ctx
    }

    pub fn names(&self) -> Vec<&str> {
        self.tools.iter().map(|t| t.name()).collect()
    }

    pub fn get(&self, name: &str) -> Option<&dyn Tool> {
        self.tools
            .iter()
            .find(|t| t.name() == name)
            .map(|t| t.as_ref())
    }

    /// OpenAI tool definitions for every registered tool.
    pub fn definitions(&self) -> Vec<Value> {
        self.tools.iter().map(|t| t.definition()).collect()
    }

    /// Whether the named tool is registered and declares itself
    /// read-only. Unknown tools are not read-only.
    pub fn is_read_only(&self, name: &str) -> bool {
        self.get(name).is_some_and(|t| t.read_only())
    }

    /// Names of the registered read-only tools, in registry order.
    pub fn read_only_names(&self) -> Vec<&str> {
        self.tools
            .iter()
            .filter(|t| t.read_only())
            .map(|t| t.name())
            .collect()
    }

    /// Tool definitions to offer the model in `mode`: everything in
    /// build mode, only read-only tools in plan mode. Filtering the
    /// definitions is the first line of plan-mode enforcement (the
    /// model cannot ask for what it was never offered); the agent
    /// loop's execution guard is the second.
    pub fn definitions_for_mode(&self, mode: crate::types::AgentMode) -> Vec<Value> {
        match mode {
            crate::types::AgentMode::Build => self.definitions(),
            crate::types::AgentMode::Plan => self
                .tools
                .iter()
                .filter(|t| t.read_only() || self.allowed_in_plan(t.name()))
                .map(|t| t.definition())
                .collect(),
        }
    }

    /// Round 244: allow the named registered tools
    /// in plan mode for this registry only (see the
    /// `plan_allowed` field). Names that are not
    /// registered grant nothing.
    pub fn allow_in_plan(&mut self, names: &[&str]) {
        for name in names {
            if !self.plan_allowed.iter().any(|n| n == name) {
                self.plan_allowed.push(name.to_string());
            }
        }
    }

    /// Whether this registry explicitly allows the
    /// named tool in plan mode (round 244).
    pub fn allowed_in_plan(&self, name: &str) -> bool {
        self.plan_allowed.iter().any(|n| n == name)
    }

    /// Drop every tool that does not declare itself read-only.
    /// Callers building a registry for a plan turn can use this so
    /// mutating tools are not merely hidden but absent.
    pub fn retain_read_only(&mut self) {
        self.tools.retain(|t| t.read_only());
    }

    /// Names from `names` that are not registered here, in the
    /// order given. Callers validating a user-supplied tool
    /// allowlist check this first and refuse unknown names by
    /// name — a typo must never silently narrow (or fail to
    /// narrow) the tool surface.
    pub fn unknown_names(&self, names: &[String]) -> Vec<String> {
        names
            .iter()
            .filter(|name| self.get(name).is_none())
            .cloned()
            .collect()
    }

    /// Keep only the named tools (round 64: the CLI's
    /// `--tools <a,b>` allowlist / `--no-tools`). Removed tools
    /// are absent, not merely hidden: they are not offered to
    /// the model and a hallucinated call to one fails as an
    /// unknown tool instead of executing. Validate with
    /// [`Self::unknown_names`] first if unknown names must be
    /// refused rather than ignored. An empty `names` removes
    /// every tool (a pure-chat turn; the provider request then
    /// carries no `tools` field at all).
    pub fn retain_only(&mut self, names: &[String]) {
        self.tools.retain(|t| names.iter().any(|n| n == t.name()));
    }

    /// Drop the named tools, keep everything else (round 68:
    /// the CLI's `--exclude-tools <a,b>` denylist — the
    /// complement of [`Self::retain_only`], for "everything
    /// except bash/web" turns where naming the full allowlist
    /// would be long and would silently omit future/MCP tools
    /// the user did want). Removed tools are absent, not
    /// merely hidden, exactly as with the allowlist. Validate
    /// with [`Self::unknown_names`] first: a typo'd exclusion
    /// must refuse, never silently leave the dangerous tool
    /// registered. An empty `names` removes nothing.
    pub fn retain_excluding(&mut self, names: &[String]) {
        self.tools.retain(|t| !names.iter().any(|n| n == t.name()));
    }

    /// Execute a tool by name after consulting the approval hook.
    pub async fn execute(
        &self,
        name: &str,
        args: &Value,
        approval: ApprovalHook<'_>,
    ) -> anyhow::Result<String> {
        self.execute_with_context(name, args, approval, &self.ctx)
            .await
    }

    async fn execute_with_context(
        &self,
        name: &str,
        args: &Value,
        approval: ApprovalHook<'_>,
        ctx: &ToolContext,
    ) -> anyhow::Result<String> {
        let tool = self
            .get(name)
            .ok_or_else(|| anyhow!("unknown tool '{name}' (have: {})", self.names().join(", ")))?;
        if !approval(name, args) {
            return Err(anyhow!("tool '{name}' denied by approval hook"));
        }
        // Round 235: one global `tool_output` cut
        // for every registered tool (built-ins,
        // MCP, skills, task, question), success or
        // error — a huge error body swamps the
        // context exactly like a huge result.
        // `bash` keeps its tail; the rest keep
        // their head. Tools that already applied
        // these settings carry the note and pass
        // through unchanged.
        let tail = name == "bash";
        match tool.execute(ctx, args).await {
            Ok(output) => Ok(ctx.tool_output.truncate_output(output, tail)),
            Err(err) => {
                let text = format!("{err:#}");
                if text.lines().count() > ctx.tool_output.effective_max_lines()
                    || text.len() > ctx.tool_output.effective_max_bytes()
                {
                    Err(anyhow!(ctx.tool_output.truncate_output(text, tail)))
                } else {
                    Err(err)
                }
            }
        }
    }

    /// Execute a model-issued [`ToolCall`]. The
    /// call's own ID rides the invocation context
    /// (round 382) so a custom tool can report
    /// `context.callID`; the registry's stored
    /// context is not mutated, so parallel calls
    /// cannot overwrite each other's IDs.
    pub async fn execute_call(
        &self,
        call: &ToolCall,
        approval: ApprovalHook<'_>,
    ) -> anyhow::Result<String> {
        self.execute_call_in_message(call, None, approval).await
    }

    /// [`Self::execute_call`] with the ID of the
    /// assistant message that issued the call
    /// (round 382, `context.messageID`).
    pub async fn execute_call_in_message(
        &self,
        call: &ToolCall,
        message_id: Option<&str>,
        approval: ApprovalHook<'_>,
    ) -> anyhow::Result<String> {
        let mut ctx = self.ctx.clone();
        ctx.invocation.call_id = Some(call.id.clone());
        if let Some(message_id) = message_id {
            ctx.invocation.message_id = Some(message_id.to_string());
        }
        self.execute_with_context(&call.name, &call.arguments, approval, &ctx)
            .await
    }
}

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

/// Round 348: required string for the mutating
/// file tools, where several spellings name one
/// argument (`path`/`filePath`, `old_text`/
/// `oldString`, …). Unlike the read-only
/// first-wins alias handling, a call that
/// carries two spellings with different values
/// — or a non-string spelling — refuses by
/// argument name (values never echoed) instead
/// of silently picking one target/text.
fn req_str_no_conflict<'a>(args: &'a Value, keys: &[&str]) -> anyhow::Result<&'a str> {
    let mut found: Option<(&str, &str)> = None;
    for key in keys {
        match args.get(key) {
            None => {}
            Some(Value::String(s)) => match found {
                None => found = Some((key, s)),
                Some((first_key, first)) if first != s => {
                    return Err(anyhow!(
                        "conflicting arguments '{first_key}' and '{key}': give only one spelling"
                    ));
                }
                Some(_) => {}
            },
            Some(_) => {
                return Err(anyhow!("argument '{key}' must be a string"));
            }
        }
    }
    found
        .map(|(_, s)| s)
        .ok_or_else(|| anyhow!("missing required string argument '{}'", keys[0]))
}

/// Round 353: strict argument shape for the
/// file/skill/memory tools, like `todo_write`/
/// `question`/`web_fetch` before them. An
/// unknown key refuses by name (values never
/// echoed) instead of being silently ignored —
/// a model that sends `append: true` to
/// `write_file`, `description: "…"` to
/// `edit_file`, or a junk `resource`/`scope`
/// must learn the call did not mean what it
/// thought, not have the tool quietly do the
/// plainer thing (overwrite, load the whole
/// skill, write project memory). Agreeing
/// alias spellings stay accepted exactly as
/// before; only keys outside the documented
/// shape refuse.
pub(crate) fn refuse_unknown_args(
    tool: &str,
    args: &Value,
    allowed: &[&str],
) -> anyhow::Result<()> {
    let obj = args
        .as_object()
        .ok_or_else(|| anyhow!("{tool} arguments must be an object"))?;
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            let list = allowed
                .iter()
                .map(|name| format!("'{name}'"))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(anyhow!(
                "{tool}: unknown argument '{key}' (only {list} are accepted)"
            ));
        }
    }
    Ok(())
}

/// Round 354: strict optional integer for the
/// remaining tools (`search`/`glob`/`grep`/
/// `git_diff`/`web_search`/`lsp_diagnostics`).
/// Absent is `None`; anything present that is
/// not a non-negative integer (string, float,
/// negative, boolean, null) refuses by argument
/// name, value never echoed, instead of the old
/// silent fallback to the default — a model that
/// asked for `limit: "5"` or `max_results: -1`
/// must learn the call was not understood, not
/// receive a differently-sized result. Numeric
/// values keep their existing clamps at the
/// call site, so documented shapes are
/// byte-identical.
pub(crate) fn opt_u64_strict(args: &Value, key: &str) -> anyhow::Result<Option<u64>> {
    match args.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_u64()
            .map(Some)
            .ok_or_else(|| anyhow!("argument '{key}' must be a non-negative integer")),
    }
}

/// Round 354: strict optional `path` for the
/// search/git/LSP-diagnostics tools. Absent,
/// empty and `"."` keep the whole-project
/// default exactly as before; a non-string
/// `path` refuses by name instead of silently
/// widening the call to the whole project (the
/// model named a scope the tool then ignored).
pub(crate) fn opt_path_strict(args: &Value) -> anyhow::Result<Option<&str>> {
    match args.get("path") {
        None => Ok(None),
        Some(Value::String(raw)) if raw.is_empty() || raw == "." => Ok(None),
        Some(Value::String(raw)) => Ok(Some(raw)),
        Some(_) => Err(anyhow!("argument 'path' must be a string")),
    }
}

// ---------------------------------------------------------------------------
// read_file
// ---------------------------------------------------------------------------

/// Most entries one directory listing scans
/// (round 346). Past this the listing refuses
/// with the true count instead of sorting an
/// arbitrary subset and paging dishonestly;
/// the same 50,000 cap bounds the search walk.
pub const MAX_DIRECTORY_ENTRIES: usize = 50_000;

/// OpenCode `read` page caps (round 347): a
/// paged file read returns at most 2,000
/// numbered lines and 50 KiB, and an
/// individual line is shortened after 2,000
/// characters. A smaller `tool_output` still
/// wins; a larger one does not widen the page.
pub const MAX_READ_PAGE_LINES: usize = 2_000;
pub const MAX_READ_PAGE_BYTES: usize = 51_200;
pub const MAX_READ_LINE_CHARS: usize = 2_000;
/// F-05: read_file/edit_file/apply_patch load the whole file into memory before
/// applying their own 51 KiB output/page caps. A huge text file in a hostile
/// checkout could therefore exhaust memory during a read-only tool call.
/// Refuse text files above this size before reading them.
pub const MAX_TEXT_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Refuse an oversized text file before `read_to_string` allocates it.
pub(crate) fn ensure_text_file_size(path: &Path, display: &str) -> anyhow::Result<()> {
    let meta = std::fs::metadata(path).with_context(|| format!("cannot stat {display}"))?;
    if meta.len() > MAX_TEXT_FILE_BYTES {
        anyhow::bail!(
            "{display} is {} bytes; text tools cap files at {} bytes ({} MiB) to bound memory use \
             - use search/grep to inspect part of it",
            meta.len(),
            MAX_TEXT_FILE_BYTES,
            MAX_TEXT_FILE_BYTES / (1024 * 1024)
        );
    }
    Ok(())
}

/// OpenCode's `read` tool (rounds 346-347): a
/// text file, or a non-recursive directory
/// listing when `path` names a directory (`.`
/// is the project root). `offset`/`limit` page
/// lines for a file and entries for a directory
/// (0-based here, as file paging has always
/// been; OpenCode counts from 1). Round 347:
/// an explicitly paged file read (either
/// argument present) is OpenCode's numbered
/// page — a header naming the project-relative
/// file and its line count, `N: ` prefixes
/// (1-based, not part of the file), at most
/// 2,000 lines and 50 KiB per page and never
/// past `tool_output`, individual lines
/// shortened after 2,000 characters, and an
/// honest showing/continue note (empty,
/// past-the-end and `limit: 0` stated plainly).
/// A read with neither argument stays the
/// exact whole-file content, byte-identical to
/// before, so `edit_file`/`apply_patch` exact
/// text never carries line-number prefixes —
/// the stated deviation from OpenCode, whose
/// every text read is numbered; the paged view
/// is display only (CRLF/final-newline shape
/// is not preserved there). A listing
/// names entries only — directories with a
/// trailing `/`, symlinks with a trailing `@`
/// and their targets never disclosed or
/// followed — sorted case-insensitively, hidden
/// and gitignored/build entries included
/// (an explicit read is not discovery, exactly
/// like an explicit file read bypassing
/// watcher.ignore), capped by the default
/// 2,000-entry page, `tool_output`, and
/// [`MAX_DIRECTORY_ENTRIES`]. The sandbox is
/// unchanged: the directory must resolve inside
/// the project root, a symlinked directory
/// pointing outside refuses, and no absolute
/// path is ever printed. Honest differences
/// from OpenCode: whole-file reads are exact
/// and unnumbered (above), no image/PDF
/// pass-through, no instruction-file reminder
/// appended, and junk `offset`/`limit` types
/// refuse by name instead of coercing.
pub struct ReadFileTool;

#[async_trait]
impl Tool for ReadFileTool {
    fn name(&self) -> &str {
        "read_file"
    }
    fn read_only(&self) -> bool {
        true
    }
    fn description(&self) -> &str {
        "Read a text file inside the project, or list a directory \
         (non-recursive; \".\" is the project root, directories end \
         with \"/\", symlinks with \"@\" and are never followed). \
         With neither offset nor limit, a file read returns its \
         exact whole content (use that for edit_file/apply_patch \
         exact text). With offset and/or limit, a file read \
         returns a numbered page (1-based \"N: \" prefixes are not \
         part of the file; offset is 0-based; at most 2000 lines \
         and 50 KiB per page, lines shortened after 2000 \
         characters, and a note gives the next offset), and a \
         directory read pages its entries the same way."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "File or directory path relative to the project root (\".\" lists the root)"},
                "filePath": {"type": "string", "description": "Alias for path (OpenCode spelling)"},
                "offset": {"type": "integer", "description": "First line (file) or entry (directory) to return (0-based); supplying offset and/or limit makes a file read a numbered page"},
                "limit": {"type": "integer", "description": "Maximum number of lines (file, capped at 2000 per page) or entries (directory) to return"}
            },
            "required": ["path"]
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 353: strict shape — unknown keys
        // refuse by name, and disagreeing path
        // spellings refuse instead of first-wins,
        // so the path read is the path the gate
        // resource named.
        refuse_unknown_args(
            "read_file",
            args,
            &["path", "filePath", "file_path", "offset", "limit"],
        )?;
        let offset_arg = opt_usize_strict(args, "offset")?;
        let offset = offset_arg.unwrap_or(0);
        let limit = opt_usize_strict(args, "limit")?;
        let path = ctx.resolve(req_str_no_conflict(
            args,
            &["path", "filePath", "file_path"],
        )?)?;
        // symlink_metadata first: a symlink to a
        // directory inside the root lists that
        // directory (the sandbox already refused
        // any target outside), while a dangling
        // symlink falls through to the file read
        // and its existing error.
        if path.is_dir() {
            let tool_output = ctx.tool_output.clone();
            let ctx = ctx.clone();
            let out = tokio::task::spawn_blocking(move || {
                list_directory_blocking(&ctx, &path, offset, limit)
            })
            .await
            .context("directory listing task failed")??;
            return Ok(tool_output.truncate_output(out, false));
        }
        ensure_text_file_size(&path, &ctx.relative(&path))?;
        let content = tokio::fs::read_to_string(&path)
            .await
            .with_context(|| format!("cannot read {}", ctx.relative(&path)))?;
        // Neither paging argument: the exact whole
        // file, byte-identical (round 347 keeps
        // edit/apply_patch exact text prefix-free).
        if offset_arg.is_none() && limit.is_none() {
            return Ok(ctx.tool_output.truncate_output(content, false));
        }
        let page = read_file_page(ctx, &ctx.relative(&path), &content, offset, limit);
        Ok(ctx.tool_output.truncate_output(page, false))
    }
}

/// Strict `offset`/`limit` (round 346): absent
/// is `None`; anything present that is not a
/// non-negative integer refuses by name, never
/// echoing the value, instead of silently
/// paging from the start.
fn opt_usize_strict(args: &Value, key: &str) -> anyhow::Result<Option<usize>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| anyhow!("argument '{key}' must be a non-negative integer")),
    }
}

/// Escape control characters (and backslash, so
/// an escaped name cannot be confused with a
/// literal one) in a directory entry name: a
/// newline in a filename must not forge extra
/// listing lines.
fn escape_entry_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => out.push_str(&format!("\\u{{{:x}}}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out
}

/// One numbered page of a text file (round
/// 347). The header and the showing/continue
/// note are part of the page budget, so the
/// note that says how to continue survives a
/// smaller `tool_output` instead of being cut
/// by the generic truncation. A first line
/// that alone busts a tiny byte budget is
/// shortened to fit, so paging always makes
/// progress by at least one line.
fn read_file_page(
    ctx: &ToolContext,
    rel: &str,
    content: &str,
    offset: usize,
    limit: Option<usize>,
) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let total = lines.len();
    let header = format!(
        "{} (file, {total} {})",
        escape_entry_name(rel),
        if total == 1 { "line" } else { "lines" }
    );
    if total == 0 {
        return format!("{header}\n(empty)");
    }
    if offset >= total {
        return format!(
            "{header}\n\u{2026}[offset {offset} is past the end; the file has {total} lines]"
        );
    }
    if limit == Some(0) {
        return format!("{header}\n\u{2026}[limit 0 shows no lines; the file has {total} lines]");
    }
    let page_cap = limit
        .unwrap_or(MAX_READ_PAGE_LINES)
        .min(MAX_READ_PAGE_LINES)
        .min(
            ctx.tool_output
                .effective_max_lines()
                .saturating_sub(2)
                .max(1),
        );
    let byte_budget = MAX_READ_PAGE_BYTES.min(ctx.tool_output.effective_max_bytes());
    // Reserve room for the header and the note.
    let lines_budget = byte_budget.saturating_sub(header.len() + 1 + 160);
    let mut out: Vec<String> = vec![header];
    let mut used = 0usize;
    let mut shown = 0usize;
    for (index, line) in lines.iter().enumerate().skip(offset).take(page_cap) {
        let text: String = if line.chars().count() > MAX_READ_LINE_CHARS {
            let kept: String = line.chars().take(MAX_READ_LINE_CHARS).collect();
            format!("{kept} \u{2026}[line shortened after {MAX_READ_LINE_CHARS} characters]")
        } else {
            (*line).to_string()
        };
        let rendered = format!("{}: {text}", index + 1);
        let cost = rendered.len() + 1;
        if used + cost > lines_budget {
            if shown == 0 && lines_budget > 0 {
                // One line, shortened to the budget,
                // so the next offset still advances.
                let marker = " \u{2026}[line shortened]";
                let room = lines_budget.saturating_sub(marker.len());
                let mut end = room.min(rendered.len());
                while end > 0 && !rendered.is_char_boundary(end) {
                    end -= 1;
                }
                if end > 0 {
                    out.push(format!("{}{marker}", &rendered[..end]));
                    shown = 1;
                }
            }
            break;
        }
        used += cost;
        shown += 1;
        out.push(rendered);
    }
    let end = offset + shown;
    if end < total {
        out.push(format!(
            "\u{2026}[showing lines {}-{end} of {total}; use offset={end} to continue]",
            offset + 1
        ));
    } else if offset > 0 {
        out.push(format!(
            "\u{2026}[showing lines {}-{end} of {total}]",
            offset + 1
        ));
    }
    out.join("\n")
}

fn list_directory_blocking(
    ctx: &ToolContext,
    dir: &Path,
    offset: usize,
    limit: Option<usize>,
) -> anyhow::Result<String> {
    let rel = ctx.relative(dir);
    let shown_dir = if rel.is_empty() {
        ".".to_string()
    } else {
        format!("{}/", escape_entry_name(&rel))
    };
    let read = std::fs::read_dir(dir)
        .with_context(|| format!("cannot list directory {}", shown_dir.trim_end_matches('/')))?;
    let mut entries: Vec<String> = Vec::new();
    let mut total = 0usize;
    for entry in read {
        let entry = entry.with_context(|| {
            format!("cannot list directory {}", shown_dir.trim_end_matches('/'))
        })?;
        total += 1;
        if entries.len() >= MAX_DIRECTORY_ENTRIES {
            continue; // count the rest for an honest refusal
        }
        let name = escape_entry_name(&entry.file_name().to_string_lossy());
        // file_type does not follow symlinks: a
        // symlink is marked `@` whatever it points
        // at, and its target is never disclosed.
        let suffix = match entry.file_type() {
            Ok(kind) if kind.is_symlink() => "@",
            Ok(kind) if kind.is_dir() => "/",
            _ => "",
        };
        entries.push(format!("{name}{suffix}"));
    }
    if total > MAX_DIRECTORY_ENTRIES {
        return Err(anyhow!(
            "directory {} has {total} entries, more than the {MAX_DIRECTORY_ENTRIES} a listing scans; read a subdirectory instead",
            shown_dir.trim_end_matches('/')
        ));
    }
    // Case-insensitive order (OpenCode sorts by
    // locale), exact name as the tiebreak so the
    // order is deterministic everywhere.
    entries.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    // Default page: OpenCode's 2,000, but never
    // past what tool_output would keep anyway
    // (header + entries + paging note), so the
    // note that says how to continue survives.
    let page = limit.unwrap_or_else(|| {
        DEFAULT_TOOL_OUTPUT_MAX_LINES.min(
            ctx.tool_output
                .effective_max_lines()
                .saturating_sub(2)
                .max(1),
        )
    });
    let start = offset.min(total);
    let end = start.saturating_add(page).min(total);
    let mut out = vec![format!(
        "{shown_dir} (directory, {total} {})",
        if total == 1 { "entry" } else { "entries" }
    )];
    if total == 0 {
        out.push("(empty)".to_string());
    } else if offset >= total {
        out.push(format!(
            "\u{2026}[offset {offset} is past the end; the directory has {total} entries]"
        ));
    } else if page == 0 {
        out.push(format!(
            "\u{2026}[limit 0 shows no entries; the directory has {total} entries]"
        ));
    } else {
        out.extend(entries[start..end].iter().cloned());
        if end < total {
            out.push(format!(
                "\u{2026}[showing entries {}-{end} of {total}; use offset={end} to continue]",
                start + 1
            ));
        } else if start > 0 {
            out.push(format!(
                "\u{2026}[showing entries {}-{end} of {total}]",
                start + 1
            ));
        }
    }
    Ok(out.join("\n"))
}

// ---------------------------------------------------------------------------
// write_file
// ---------------------------------------------------------------------------

/// Round 348: OpenCode `write` argument shape —
/// `filePath` (its spelling) beside `path`;
/// conflicting spellings refuse (see
/// `req_str_no_conflict`). The path stays
/// sandboxed to the project root (relative, or
/// absolute inside it) and the permission gate
/// already names `filePath` as the resource, so
/// the alias cannot bypass a path rule. No
/// read-first prerequisite is enforced (stated
/// deviation; the snapshot/undo capture is the
/// safety net here).
pub struct WriteFileTool;

#[async_trait]
impl Tool for WriteFileTool {
    fn name(&self) -> &str {
        "write_file"
    }
    fn description(&self) -> &str {
        "Write (create or overwrite) a text file inside the project, creating parent directories as needed. `filePath` is accepted as an alias for `path` (OpenCode spelling); give only one spelling."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Path relative to the project root"},
                "filePath": {"type": "string", "description": "Alias for path (OpenCode spelling); give only one spelling"},
                "content": {"type": "string", "description": "Full new file content"}
            },
            "required": ["path", "content"]
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 353: strict shape (see
        // `refuse_unknown_args`) — `append`,
        // `description` and friends refuse by
        // name instead of silently overwriting;
        // a non-string `content` refuses by name
        // too. Nothing is written on a refusal.
        refuse_unknown_args(
            "write_file",
            args,
            &["path", "filePath", "file_path", "content"],
        )?;
        let path = ctx.resolve(req_str_no_conflict(
            args,
            &["path", "filePath", "file_path"],
        )?)?;
        let content = req_str_no_conflict(args, &["content"])?;
        // Capture the before-state for undo; committed only if the
        // write succeeds (dropping the pending snapshot records
        // nothing). A skip (oversized/non-text) is reported in the
        // output so nobody assumes this edit can be undone.
        let pending = ctx
            .snapshots
            .as_ref()
            .map(|store| store.begin(&ctx.relative(&path), &path, "write_file"));
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .with_context(|| format!("cannot create {}", ctx.relative(parent)))?;
        }
        tokio::fs::write(&path, content)
            .await
            .with_context(|| format!("cannot write {}", ctx.relative(&path)))?;
        // Round 222: format before the snapshot
        // commits, so undo/redo/diff see the final
        // content; the byte count is the final one.
        let (final_content, format_note) = ctx.format_after_write(&path, content.to_string()).await;
        let final_len = final_content.as_ref().map_or(0, |text| text.len());
        let skip_note = match (pending, &ctx.snapshots) {
            (Some(pending), Some(store)) => pending
                .commit(store, final_content)
                .map(|skip| format!("\n(note: {})", skip.describe()))
                .unwrap_or_default(),
            _ if ctx.snapshots_disabled => "\n(note: undo snapshot not captured — snapshots are disabled in config, so this edit cannot be undone)".to_string(),
            _ => String::new(),
        };
        Ok(format!(
            "wrote {} bytes to {}{}{}",
            final_len,
            ctx.relative(&path),
            format_note,
            skip_note
        ))
    }
}

// ---------------------------------------------------------------------------
// edit_file
// ---------------------------------------------------------------------------

/// Round 348: OpenCode `edit` argument shape —
/// `filePath`/`oldString`/`newString` beside
/// `path`/`old_text`/`new_text`, and
/// `replaceAll` (default false): without it the
/// old text must occur exactly once (unchanged
/// behaviour and output); with it every exact
/// occurrence is replaced and the count is
/// reported. `oldString` must differ from
/// `newString` (OpenCode's rule; a no-op edit
/// now refuses instead of rewriting the file).
/// Conflicting spellings and a non-boolean
/// `replaceAll` refuse by argument name, values
/// never echoed. Deliberate deviations: exact
/// matching only (none of OpenCode's fuzzy
/// replacer strategies — a loose match could
/// edit the wrong text), no read-first
/// prerequisite, and the path stays sandboxed
/// to the project root under the existing edit
/// gate (which already names `filePath` as the
/// permission resource).
pub struct EditFileTool;

#[async_trait]
impl Tool for EditFileTool {
    fn name(&self) -> &str {
        "edit_file"
    }
    fn description(&self) -> &str {
        "Replace an exact string in a file. The old text must occur exactly once unless `replaceAll` is true, which replaces every exact occurrence; include enough surrounding context to make it unique otherwise. `filePath`/`oldString`/`newString` are accepted as aliases for `path`/`old_text`/`new_text` (OpenCode spellings); give only one spelling of each. The new text must differ from the old text."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Path relative to the project root"},
                "filePath": {"type": "string", "description": "Alias for path (OpenCode spelling); give only one spelling"},
                "old_text": {"type": "string", "description": "Exact text to replace (must be unique in the file unless replaceAll is true)"},
                "oldString": {"type": "string", "description": "Alias for old_text (OpenCode spelling); give only one spelling"},
                "new_text": {"type": "string", "description": "Replacement text (must differ from the old text)"},
                "newString": {"type": "string", "description": "Alias for new_text (OpenCode spelling); give only one spelling"},
                "replaceAll": {"type": "boolean", "description": "Replace every exact occurrence instead of requiring a unique match (default false)"}
            },
            "required": ["path", "old_text", "new_text"]
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 353: strict shape (see
        // `refuse_unknown_args`) — an unknown
        // key refuses by name before anything
        // is read or written.
        refuse_unknown_args(
            "edit_file",
            args,
            &[
                "path",
                "filePath",
                "file_path",
                "old_text",
                "old_string",
                "oldString",
                "new_text",
                "new_string",
                "newString",
                "replaceAll",
                "replace_all",
            ],
        )?;
        let path = ctx.resolve(req_str_no_conflict(
            args,
            &["path", "filePath", "file_path"],
        )?)?;
        let old_text = req_str_no_conflict(args, &["old_text", "old_string", "oldString"])?;
        let new_text = req_str_no_conflict(args, &["new_text", "new_string", "newString"])?;
        // `replaceAll` (OpenCode) / `replace_all`:
        // junk refuses by name via `opt_bool`, and
        // two spellings that disagree refuse too.
        let replace_all = match (args.get("replaceAll"), args.get("replace_all")) {
            (Some(_), Some(_)) => {
                let camel = opt_bool(args, "replaceAll")?;
                if camel != opt_bool(args, "replace_all")? {
                    return Err(anyhow!(
                        "conflicting arguments 'replaceAll' and 'replace_all': give only one spelling"
                    ));
                }
                camel
            }
            (Some(_), None) => opt_bool(args, "replaceAll")?,
            (None, Some(_)) => opt_bool(args, "replace_all")?,
            (None, None) => false,
        };
        if old_text.is_empty() {
            return Err(anyhow!("old_text must not be empty"));
        }
        if old_text == new_text {
            return Err(anyhow!(
                "old_text and new_text must differ; a no-op edit changes nothing"
            ));
        }
        ensure_text_file_size(&path, &ctx.relative(&path))?;
        let content = tokio::fs::read_to_string(&path)
            .await
            .with_context(|| format!("cannot read {}", ctx.relative(&path)))?;
        let occurrences = content.matches(old_text).count();
        match occurrences {
            0 => Err(anyhow!("old_text not found in {}", ctx.relative(&path))),
            n if n == 1 || replace_all => {
                let updated = if replace_all {
                    content.replace(old_text, new_text)
                } else {
                    content.replacen(old_text, new_text, 1)
                };
                let pending = ctx.snapshots.as_ref().map(|store| {
                    store.begin_with_before(
                        &ctx.relative(&path),
                        &path,
                        "edit_file",
                        Some(content.clone()),
                    )
                });
                tokio::fs::write(&path, &updated)
                    .await
                    .with_context(|| format!("cannot write {}", ctx.relative(&path)))?;
                let (final_content, format_note) = ctx.format_after_write(&path, updated).await;
                let skip_note = match (pending, &ctx.snapshots) {
                    (Some(pending), Some(store)) => pending
                        .commit(store, final_content)
                        .map(|skip| format!("\n(note: {})", skip.describe()))
                        .unwrap_or_default(),
                    _ if ctx.snapshots_disabled => "\n(note: undo snapshot not captured — snapshots are disabled in config, so this edit cannot be undone)".to_string(),
                    _ => String::new(),
                };
                // Round 348: only an explicit
                // `replaceAll` adds the count note;
                // the default edit output is
                // byte-identical to before.
                let count_note = if replace_all {
                    format!(
                        " (replaced {n} occurrence{})",
                        if n == 1 { "" } else { "s" }
                    )
                } else {
                    String::new()
                };
                Ok(format!(
                    "edited {}{}{}{}",
                    ctx.relative(&path),
                    count_note,
                    format_note,
                    skip_note
                ))
            }
            n => Err(anyhow!(
                "old_text occurs {n} times in {}; it must be unique — add more surrounding context or set replaceAll to replace every occurrence",
                ctx.relative(&path)
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// search (grep-like)
// ---------------------------------------------------------------------------

/// How `search` reports hits, mirroring `grep` / `grep -l` / `grep -c`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchOutput {
    Matches,
    Files,
    Count,
}

struct SearchOptions {
    pattern: String,
    case_insensitive: bool,
    whole_word: bool,
    glob: Option<String>,
    exclude_glob: Option<String>,
    context_lines: usize,
    output: SearchOutput,
    max_results: usize,
    respect_gitignore: bool,
}

pub struct SearchTool;

#[async_trait]
impl Tool for SearchTool {
    fn name(&self) -> &str {
        "search"
    }
    fn read_only(&self) -> bool {
        true
    }
    fn description(&self) -> &str {
        "Search file contents (grep-like, plain substring) across the project. \
         Skips .git/target/node_modules and similar build dirs, binary files, \
         and root .gitignore'd paths (unless respect_gitignore=false) and \
         config watcher.ignore patterns. Returns \
         path:line: text in deterministic path/line order; output_mode \
         \"files\" lists matching files only, \"count\" gives per-file match \
         counts. Supports glob/exclude_glob filename filters (e.g. \"*.rs\", \
         \"src/**/*.ts\"), whole_word, and context_lines around each match."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string", "description": "Substring to search for (literal, not regex)"},
                "path": {"type": "string", "description": "Subdirectory or file to search, relative to the project root (default: whole project)"},
                "case_insensitive": {"type": "boolean", "description": "Match case-insensitively"},
                "whole_word": {"type": "boolean", "description": "Only match whole words (grep -w)"},
                "glob": {"type": "string", "description": "Only search files matching this glob, e.g. \"*.rs\" or \"src/**/*.ts\""},
                "exclude_glob": {"type": "string", "description": "Skip files matching this glob, e.g. \"*.min.js\" or \"tests/**\""},
                "context_lines": {"type": "integer", "description": "Lines of context before/after each match (grep -C, max 10; matches mode only)"},
                "output_mode": {"type": "string", "enum": ["matches", "files", "count"], "description": "matches (default), files (grep -l), or count (grep -c)"},
                "max_results": {"type": "integer", "description": "Maximum matches (or files in files/count mode) to return (default 100, max 1000)"},
                "respect_gitignore": {"type": "boolean", "description": "Honor the project root .gitignore (default true)"},
                "query": {"type": "string", "description": "Alias for pattern; if both are sent they must agree"}
            },
            "required": ["pattern"],
            "additionalProperties": false
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 354: strict shape — unknown keys,
        // disagreeing `pattern`/`query` spellings,
        // a non-string `path` (which used to widen
        // silently to the whole project), junk
        // numbers/booleans and an unknown
        // `output_mode` refuse by argument name,
        // values never echoed, nothing searched.
        refuse_unknown_args(
            "search",
            args,
            &[
                "pattern",
                "query",
                "path",
                "case_insensitive",
                "whole_word",
                "glob",
                "exclude_glob",
                "context_lines",
                "output_mode",
                "max_results",
                "respect_gitignore",
            ],
        )?;
        let pattern = req_str_no_conflict(args, &["pattern", "query"])?.to_string();
        if pattern.is_empty() {
            return Err(anyhow!("pattern must not be empty"));
        }
        let start = match opt_path_strict(args)? {
            Some(p) => ctx.resolve(p)?,
            None => ctx.root_abs(),
        };
        let output = match args.get("output_mode") {
            None => SearchOutput::Matches,
            Some(Value::String(raw)) => match raw.as_str() {
                "matches" => SearchOutput::Matches,
                "files" => SearchOutput::Files,
                "count" => SearchOutput::Count,
                _ => {
                    return Err(anyhow!(
                        "argument 'output_mode' must be \"matches\", \"files\" or \"count\""
                    ))
                }
            },
            Some(_) => return Err(anyhow!("argument 'output_mode' must be a string")),
        };
        let respect_gitignore = match args.get("respect_gitignore") {
            None => true,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(anyhow!("argument 'respect_gitignore' must be a boolean")),
        };
        let options = SearchOptions {
            pattern,
            case_insensitive: opt_bool(args, "case_insensitive")?,
            whole_word: opt_bool(args, "whole_word")?,
            glob: opt_string(args, "glob")?,
            exclude_glob: opt_string(args, "exclude_glob")?,
            context_lines: opt_u64_strict(args, "context_lines")?.unwrap_or(0).min(10) as usize,
            output,
            max_results: opt_u64_strict(args, "max_results")?
                .unwrap_or(100)
                .clamp(1, 1000) as usize,
            respect_gitignore,
        };
        let tool_output = ctx.tool_output.clone();
        let ctx = ctx.clone();
        // Walking + reading many files is blocking work; keep it off the
        // async runtime's worker threads.
        let out = tokio::task::spawn_blocking(move || search_blocking(&ctx, &start, &options))
            .await
            .context("search task failed")??;
        Ok(tool_output.truncate_output(out, false))
    }
}

// ---------------------------------------------------------------------------
// glob (round 344)
// ---------------------------------------------------------------------------

/// OpenCode's `glob` tool: find file paths by glob pattern
/// (`**/*.ts`), optionally under a subdirectory, `hidden`
/// including dotfiles/dot-directories, `limit` capping the
/// results (default 100). Read-only, so plan mode and
/// subagent children get it like `search`; the permission
/// gate maps it to the existing `search` gate (config
/// `permission: {glob|grep|list|search: …}` already names
/// that gate), so no config that denied file search can
/// be loosened by this tool existing. Honest differences
/// from OpenCode: results are in deterministic path order
/// (not modification time), there is no ripgrep engine,
/// brace expansion (`{a,b}`) is not supported, symlinks
/// are never followed, `.git`/build dirs are always
/// skipped, and root `.gitignore` + watcher.ignore apply
/// exactly as in `search`.
pub struct GlobTool;

#[async_trait]
impl Tool for GlobTool {
    fn name(&self) -> &str {
        "glob"
    }
    fn read_only(&self) -> bool {
        true
    }
    fn description(&self) -> &str {
        "Find file paths matching a glob pattern (e.g. \"**/*.rs\", \"src/**/*.ts\")          inside the project. A pattern with no \"/\" matches the file name at any          depth. Optionally search under a subdirectory (`path`), include hidden          files/directories (`hidden`, default false), and cap the results          (`limit`, default 100, max 1000). Skips .git/target/node_modules and          similar build dirs, symlinks, and root .gitignore'd / watcher.ignore'd          paths. Returns project-relative paths in path order. Brace expansion          is not supported; use `search` to match file contents."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string", "description": "Glob pattern to match file paths against, e.g. \"**/*.rs\""},
                "path": {"type": "string", "description": "Subdirectory to search under, relative to the project root (default: whole project)"},
                "hidden": {"type": "boolean", "description": "Include hidden files and directories (default false; .git is always skipped)"},
                "limit": {"type": "integer", "description": "Maximum paths to return (default 100, max 1000)"}
            },
            "required": ["pattern"],
            "additionalProperties": false
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 354: strict shape (see `search`).
        refuse_unknown_args("glob", args, &["pattern", "path", "hidden", "limit"])?;
        let pattern = req_str_no_conflict(args, &["pattern"])?.trim().to_string();
        if pattern.is_empty() {
            return Err(anyhow!("pattern must not be empty"));
        }
        if pattern.starts_with('/') || pattern.split('/').any(|seg| seg == "..") {
            return Err(anyhow!(
                "pattern must be project-relative (no leading \"/\" or \"..\" segment)"
            ));
        }
        let start = match opt_path_strict(args)? {
            Some(p) => ctx.resolve(p)?,
            None => ctx.root_abs(),
        };
        if !start.is_dir() {
            return Err(anyhow!(
                "path {} is not a directory inside the project",
                ctx.relative(&start)
            ));
        }
        let hidden = opt_bool(args, "hidden")?;
        let limit = opt_u64_strict(args, "limit")?.unwrap_or(100).clamp(1, 1000) as usize;
        let tool_output = ctx.tool_output.clone();
        let ctx = ctx.clone();
        let out = tokio::task::spawn_blocking(move || {
            glob_blocking(&ctx, &start, &pattern, hidden, limit)
        })
        .await
        .context("glob task failed")?;
        Ok(tool_output.truncate_output(out, false))
    }
}

// ---------------------------------------------------------------------------
// grep (round 345)
// ---------------------------------------------------------------------------

/// OpenCode's `grep` tool: search file contents by regular
/// expression (`pattern`), optionally narrowed by `path`
/// (file or subdirectory), `include` (file glob such as
/// `*.ts`), `caseSensitive` and `limit` (default 100
/// matching lines); `literal: true` matches the pattern as
/// plain text. Read-only, so plan mode and subagent
/// children get it like `search`; the permission gate maps
/// it to the existing `search` gate with the pattern as
/// the resource detail (config `permission:
/// {grep|glob|list|search: …}` already names that gate),
/// so no config that denied content search can be loosened
/// by this tool existing, and the literal `search` tool is
/// unchanged. Safety shape: the `regex` crate matches in
/// linear time (no backtracking, so no catastrophic
/// pattern), the pattern is capped at 1,000 chars and the
/// compiled program at 1 MiB, files over 2 MB and binary
/// files are skipped, and the walk is capped at 50,000
/// files exactly as in `search`. Honest differences from
/// OpenCode: no ripgrep engine and no 30-second search
/// timeout, lookaround/backreferences are not supported
/// (the linear-time engine refuses them by name, without
/// echoing the pattern), results are in deterministic
/// path/line order, symlinks are never followed,
/// `.git`/build dirs are always skipped, and root
/// `.gitignore` + watcher.ignore apply exactly as in
/// `search`. There is no separate `list` tool —
/// current OpenCode documentation has `read` return a
/// directory listing instead, which `read_file` does
/// here too (round 346).
pub struct GrepTool;

#[async_trait]
impl Tool for GrepTool {
    fn name(&self) -> &str {
        "grep"
    }
    fn read_only(&self) -> bool {
        true
    }
    fn description(&self) -> &str {
        "Search file contents by regular expression inside the project.          `pattern` is a regex unless `literal` is true. Optionally narrow          with `path` (file or subdirectory), `include` (file glob such as          \"*.ts\"), `caseSensitive` (default true) and `limit` (default 100          matching lines, max 1000). Returns path:line: preview in path/line          order. Skips .git/target/node_modules and similar build dirs,          binary and oversized files, symlinks, and root .gitignore'd /          watcher.ignore'd paths. Lookaround and backreferences are not          supported; use `search` for plain substring matching with context          lines or count/files modes, and `glob` to find files by name."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string", "description": "Regular expression to search for (plain text when literal is true)"},
                "path": {"type": "string", "description": "File or subdirectory to search, relative to the project root (default: whole project)"},
                "include": {"type": "string", "description": "Only search files matching this glob, e.g. \"*.ts\" or \"src/**/*.rs\""},
                "caseSensitive": {"type": "boolean", "description": "Match case-sensitively (default true)"},
                "literal": {"type": "boolean", "description": "Treat pattern as literal text, not a regex (default false)"},
                "limit": {"type": "integer", "description": "Maximum matching lines to return (default 100, max 1000)"}
            },
            "required": ["pattern"],
            "additionalProperties": false
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 354: strict shape (see `search`).
        refuse_unknown_args(
            "grep",
            args,
            &[
                "pattern",
                "path",
                "include",
                "caseSensitive",
                "literal",
                "limit",
            ],
        )?;
        let pattern = req_str_no_conflict(args, &["pattern"])?.to_string();
        if pattern.is_empty() {
            return Err(anyhow!("pattern must not be empty"));
        }
        if pattern.chars().count() > 1000 {
            return Err(anyhow!("pattern is too long (at most 1000 characters)"));
        }
        let literal = opt_bool(args, "literal")?;
        let case_sensitive = match args.get("caseSensitive") {
            None => true,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(anyhow!("argument 'caseSensitive' must be a boolean")),
        };
        let source = if literal {
            regex::escape(&pattern)
        } else {
            pattern
        };
        let matcher = regex::RegexBuilder::new(&source)
            .case_insensitive(!case_sensitive)
            .size_limit(1 << 20)
            .dfa_size_limit(1 << 20)
            .build()
            .map_err(|_| {
                anyhow!(
                    "pattern is not a supported regular expression here \
                     (lookaround and backreferences are not supported; \
                     set literal: true to match it as plain text)"
                )
            })?;
        let start = match opt_path_strict(args)? {
            Some(p) => ctx.resolve(p)?,
            None => ctx.root_abs(),
        };
        if !start.exists() {
            return Err(anyhow!(
                "path {} does not exist inside the project",
                ctx.relative(&start)
            ));
        }
        let include = opt_string(args, "include")?;
        let limit = opt_u64_strict(args, "limit")?.unwrap_or(100).clamp(1, 1000) as usize;
        let tool_output = ctx.tool_output.clone();
        let ctx = ctx.clone();
        let out = tokio::task::spawn_blocking(move || {
            grep_blocking(&ctx, &start, &matcher, include.as_deref(), limit)
        })
        .await
        .context("grep task failed")?;
        Ok(tool_output.truncate_output(out, false))
    }
}

fn grep_blocking(
    ctx: &ToolContext,
    start: &Path,
    matcher: &regex::Regex,
    include: Option<&str>,
    limit: usize,
) -> String {
    let gitignore = Gitignore::load(&ctx.root_abs());
    let (files, visited_capped) =
        collect_search_files(ctx, start, &gitignore, include, None, false);
    let mut out: Vec<String> = Vec::new();
    let mut truncated = visited_capped;
    'scan: for path in &files {
        if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > 2_000_000 {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        if bytes.contains(&0) {
            continue; // binary
        }
        let text = String::from_utf8_lossy(&bytes);
        for (i, line) in text.lines().enumerate() {
            if let Some(found) = matcher.find(line) {
                if out.len() >= limit {
                    truncated = true;
                    break 'scan;
                }
                let pos = line[..found.start()].chars().count();
                out.push(format!(
                    "{}:{}: {}",
                    ctx.relative(path),
                    i + 1,
                    display_line(line, Some(pos))
                ));
            }
        }
    }
    if out.is_empty() {
        return "no matches".to_string();
    }
    if truncated {
        out.push(format!(
            "\u{2026}[results truncated at {limit}; narrow the pattern/path or raise limit]"
        ));
    }
    out.join("\n")
}

fn glob_blocking(
    ctx: &ToolContext,
    start: &Path,
    pattern: &str,
    hidden: bool,
    limit: usize,
) -> String {
    let gitignore = Gitignore::load(&ctx.root_abs());
    let mut matches: Vec<String> = Vec::new();
    let mut stack = vec![start.to_path_buf()];
    let mut visited_capped = false;
    while let Some(dir) = stack.pop() {
        if matches.len() >= 50_000 {
            visited_capped = true;
            break;
        }
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let file_type = meta.file_type();
            if file_type.is_symlink() {
                continue; // never follow symlinks out of the sandbox
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !hidden && name.starts_with('.') {
                continue;
            }
            let rel = ctx.relative(&path);
            if file_type.is_dir() {
                if SKIP_DIRS.contains(&name)
                    || gitignore.is_ignored(&rel, true)
                    || ctx.watcher.is_ignored(&rel, true)
                {
                    continue;
                }
                stack.push(path);
            } else if file_type.is_file() {
                if gitignore.is_ignored(&rel, false) || ctx.watcher.is_ignored(&rel, false) {
                    continue;
                }
                // Match against the path relative to the search
                // start, so `path: "src"` + `pattern: "**/*.rs"`
                // behaves as documented; report root-relative.
                let under = path
                    .strip_prefix(start)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                if glob_match(pattern, &under) {
                    matches.push(rel);
                }
            }
        }
    }
    matches.sort();
    matches.dedup();
    if matches.is_empty() {
        return format!("no files match {pattern:?}");
    }
    let truncated = visited_capped || matches.len() > limit;
    matches.truncate(limit);
    let mut out = matches.join("\n");
    if truncated {
        out.push_str(&format!(
            "\n(results truncated: showing first {limit}; use a more specific pattern or path)"
        ));
    }
    out
}

fn opt_bool(args: &Value, key: &str) -> anyhow::Result<bool> {
    match args.get(key) {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(anyhow!("argument '{key}' must be a boolean")),
    }
}

fn opt_string(args: &Value, key: &str) -> anyhow::Result<Option<String>> {
    match args.get(key) {
        None => Ok(None),
        Some(Value::String(s)) if !s.is_empty() => Ok(Some(s.clone())),
        Some(Value::String(_)) => Ok(None),
        Some(_) => Err(anyhow!("argument '{key}' must be a string")),
    }
}

/// Glob match for `/`-separated relative paths. `*`/`?` match within a
/// segment, `**` matches zero or more whole segments. A pattern with
/// no `/` matches the basename at any depth (`*.rs`); otherwise the
/// whole relative path must match (`src/**/*.ts`).
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim_start_matches("./");
    if !pattern.contains('/') {
        let base = path.rsplit('/').next().unwrap_or(path);
        return segment_match(pattern, base);
    }
    let pat: Vec<&str> = pattern.split('/').collect();
    let segs: Vec<&str> = path.split('/').collect();
    glob_segments(&pat, &segs)
}

fn glob_segments(pat: &[&str], segs: &[&str]) -> bool {
    match pat.first() {
        None => segs.is_empty(),
        Some(&"**") => {
            // Zero segments, or consume one and stay on `**`.
            glob_segments(&pat[1..], segs) || (!segs.is_empty() && glob_segments(pat, &segs[1..]))
        }
        Some(head) => {
            !segs.is_empty() && segment_match(head, segs[0]) && glob_segments(&pat[1..], &segs[1..])
        }
    }
}

/// `*`/`?` wildcard match within one path segment.
fn segment_match(pattern: &str, text: &str) -> bool {
    let pat: Vec<char> = pattern.chars().collect();
    let txt: Vec<char> = text.chars().collect();
    // Classic two-pointer wildcard match with backtracking on `*`.
    let (mut p, mut t) = (0usize, 0usize);
    let (mut star, mut star_t) = (None::<usize>, 0usize);
    while t < txt.len() {
        if p < pat.len() && (pat[p] == '?' || pat[p] == txt[t]) {
            p += 1;
            t += 1;
        } else if p < pat.len() && pat[p] == '*' {
            star = Some(p);
            star_t = t;
            p += 1;
        } else if let Some(s) = star {
            p = s + 1;
            star_t += 1;
            t = star_t;
        } else {
            return false;
        }
    }
    while p < pat.len() && pat[p] == '*' {
        p += 1;
    }
    p == pat.len()
}

// --- root .gitignore (subset) ---------------------------------------------
//
// Supported: blank lines/comments, `!` negation (last match wins),
// trailing `/` for directories, leading `/` or any inner `/` anchoring
// to the root, otherwise basename-at-any-depth, and `*`/`?`/`**`
// globs. Not supported: nested .gitignore files, character classes,
// escaped trailing spaces. A negated file inside an ignored directory
// is not re-included (the directory is pruned), matching git's own
// behaviour unless the directory itself is negated.

struct IgnoreRule {
    negated: bool,
    dir_only: bool,
    anchored: bool,
    pattern: String,
}

pub(crate) struct Gitignore {
    rules: Vec<IgnoreRule>,
}

impl Gitignore {
    pub(crate) fn load(root: &Path) -> Self {
        let text = std::fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
        let mut rules = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (negated, line) = match line.strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            let (dir_only, line) = match line.strip_suffix('/') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            let anchored = line.starts_with('/') || line.contains('/');
            let pattern = line.trim_start_matches('/').to_string();
            if pattern.is_empty() {
                continue;
            }
            rules.push(IgnoreRule {
                negated,
                dir_only,
                anchored,
                pattern,
            });
        }
        Self { rules }
    }

    /// Is `rel` (root-relative, `/`-separated) ignored? A rule also
    /// matches everything under a directory it matches.
    pub(crate) fn is_ignored(&self, rel: &str, is_dir: bool) -> bool {
        let mut ignored = false;
        for rule in &self.rules {
            if rule.matches(rel, is_dir) {
                ignored = !rule.negated;
            }
        }
        ignored
    }
}

impl IgnoreRule {
    fn matches(&self, rel: &str, is_dir: bool) -> bool {
        // Candidate prefixes: the path itself plus each ancestor dir.
        let parts: Vec<&str> = rel.split('/').collect();
        for end in 1..=parts.len() {
            let prefix = parts[..end].join("/");
            let prefix_is_dir = end < parts.len() || is_dir;
            if self.dir_only && !prefix_is_dir {
                continue;
            }
            let hit = if self.anchored {
                glob_match(&self.pattern, &prefix)
            } else {
                // Basename pattern: any single component may match.
                segment_match(&self.pattern, parts[end - 1])
            };
            if hit {
                return true;
            }
        }
        false
    }
}

/// First match of `needle` in `line` as a char index, honouring
/// case-insensitivity and whole-word boundaries.
fn find_match(
    line: &str,
    needle: &[char],
    case_insensitive: bool,
    whole_word: bool,
) -> Option<usize> {
    let hay: Vec<char> = if case_insensitive {
        line.chars().flat_map(|c| c.to_lowercase()).collect()
    } else {
        line.chars().collect()
    };
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    (0..=hay.len() - needle.len()).find(|&i| {
        hay[i..i + needle.len()] == *needle
            && (!whole_word
                || ((i == 0 || !is_word(hay[i - 1]))
                    && (i + needle.len() == hay.len() || !is_word(hay[i + needle.len()]))))
    })
}

/// Display form of a matched/context line: trimmed, and windowed
/// around the match when the line is very long (minified files), so
/// the match itself is always visible.
fn display_line(line: &str, match_char: Option<usize>) -> String {
    let trimmed = line.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 200 {
        return trimmed.to_string();
    }
    // Match position was measured on the untrimmed line; approximate
    // its position in the trimmed line by the leading-whitespace width.
    let lead = line.len() - line.trim_start().len();
    let pos = match_char
        .map(|p| p.saturating_sub(lead))
        .unwrap_or(0)
        .min(chars.len());
    let start = pos.saturating_sub(80);
    let end = (pos + 120).min(chars.len());
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(&chars[start..end]);
    if end < chars.len() {
        out.push('…');
    }
    out
}

struct FileMatches {
    rel: String,
    lines: Vec<String>,
    /// (0-based line index, match char position) per matching line.
    hits: Vec<(usize, usize)>,
}

/// Collect candidate files for `search`/`grep`, sorted by
/// relative path so results are deterministic regardless of
/// walk order. Symlinks are never followed, build dirs are
/// always skipped, root `.gitignore` + watcher.ignore prune,
/// and the walk is capped at 50,000 files (second return
/// value reports the cap). An explicit file `start` is
/// searched even if ignored, matching `search`'s prior
/// behaviour; whether it also bypasses the glob filter is
/// the caller's flag (search: yes, grep include: no).
fn collect_search_files(
    ctx: &ToolContext,
    start: &Path,
    gitignore: &Gitignore,
    glob: Option<&str>,
    exclude_glob: Option<&str>,
    explicit_file_bypasses_glob: bool,
) -> (Vec<PathBuf>, bool) {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut stack = vec![start.to_path_buf()];
    let mut visited_capped = false;
    while let Some(dir) = stack.pop() {
        if files.len() >= 50_000 {
            visited_capped = true;
            break;
        }
        if dir.is_file() {
            // `search` has always searched an explicitly
            // named file even when its glob filter would
            // skip it in a walk; `grep`'s `include`
            // filters even a named file. The flag keeps
            // both behaviours exact.
            if !explicit_file_bypasses_glob {
                let rel = ctx.relative(&dir);
                if let Some(glob) = glob {
                    if !glob_match(glob, &rel) {
                        continue;
                    }
                }
                if let Some(glob) = exclude_glob {
                    if glob_match(glob, &rel) {
                        continue;
                    }
                }
            }
            files.push(dir);
            continue;
        }
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let file_type = meta.file_type();
            if file_type.is_symlink() {
                continue; // never follow symlinks out of the sandbox
            }
            let rel = ctx.relative(&path);
            if file_type.is_dir() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if SKIP_DIRS.contains(&name)
                    || gitignore.is_ignored(&rel, true)
                    || ctx.watcher.is_ignored(&rel, true)
                {
                    continue;
                }
                stack.push(path);
            } else if file_type.is_file() {
                if gitignore.is_ignored(&rel, false) || ctx.watcher.is_ignored(&rel, false) {
                    continue;
                }
                if let Some(glob) = glob {
                    if !glob_match(glob, &rel) {
                        continue;
                    }
                }
                if let Some(glob) = exclude_glob {
                    if glob_match(glob, &rel) {
                        continue;
                    }
                }
                files.push(path);
            }
        }
    }
    files.sort_by_key(|p| ctx.relative(p));
    (files, visited_capped)
}

fn search_blocking(
    ctx: &ToolContext,
    start: &Path,
    options: &SearchOptions,
) -> anyhow::Result<String> {
    let needle: Vec<char> = if options.case_insensitive {
        options
            .pattern
            .chars()
            .flat_map(|c| c.to_lowercase())
            .collect()
    } else {
        options.pattern.chars().collect()
    };
    let gitignore = if options.respect_gitignore {
        Gitignore::load(&ctx.root_abs())
    } else {
        Gitignore { rules: Vec::new() }
    };

    let (files, visited_capped) = collect_search_files(
        ctx,
        start,
        &gitignore,
        options.glob.as_deref(),
        options.exclude_glob.as_deref(),
        true,
    );

    // Scan. In matches mode, collect one hit past the cap so the
    // truncation note is honest; files/count modes scan everything
    // (grep -l/-c semantics) and cap only what's listed.
    let hit_cap = options.max_results + 1;
    let mut results: Vec<FileMatches> = Vec::new();
    let mut total_hits = 0usize;
    'scan: for path in &files {
        if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > 2_000_000 {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        if bytes.contains(&0) {
            continue; // binary
        }
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut hits = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if let Some(pos) =
                find_match(line, &needle, options.case_insensitive, options.whole_word)
            {
                hits.push((i, pos));
                total_hits += 1;
                if options.output == SearchOutput::Matches && total_hits >= hit_cap {
                    results.push(FileMatches {
                        rel: ctx.relative(path),
                        lines,
                        hits,
                    });
                    break 'scan;
                }
            }
        }
        if !hits.is_empty() {
            results.push(FileMatches {
                rel: ctx.relative(path),
                lines,
                hits,
            });
        }
    }

    if results.is_empty() {
        return Ok("no matches".to_string());
    }
    let mut out: Vec<String> = Vec::new();
    let mut truncated = visited_capped;
    match options.output {
        SearchOutput::Files => {
            truncated |= results.len() > options.max_results;
            out.extend(
                results
                    .iter()
                    .take(options.max_results)
                    .map(|f| f.rel.clone()),
            );
        }
        SearchOutput::Count => {
            truncated |= results.len() > options.max_results;
            out.extend(
                results
                    .iter()
                    .take(options.max_results)
                    .map(|f| format!("{}:{}", f.rel, f.hits.len())),
            );
        }
        SearchOutput::Matches => {
            truncated |= total_hits > options.max_results;
            let mut shown = 0usize;
            for file in &results {
                if shown >= options.max_results {
                    break;
                }
                let hits: Vec<(usize, usize)> = file
                    .hits
                    .iter()
                    .take(options.max_results - shown)
                    .copied()
                    .collect();
                shown += hits.len();
                out.extend(render_matches(file, &hits, options.context_lines));
            }
        }
    }
    if truncated {
        out.push(format!(
            "…[results truncated at {}; narrow the pattern/path or raise max_results]",
            options.max_results
        ));
    }
    Ok(out.join("\n"))
}

/// Render one file's hits, merging overlapping context windows.
/// Match lines are `path:line: text`, context lines `path-line- text`,
/// groups separated by `--` (grep -C style).
fn render_matches(file: &FileMatches, hits: &[(usize, usize)], context: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut covered_until: Option<usize> = None; // last line index rendered
    for &(line_idx, pos) in hits {
        let from = line_idx.saturating_sub(context);
        let to = (line_idx + context).min(file.lines.len().saturating_sub(1));
        let start = match covered_until {
            Some(prev) if from <= prev + 1 => prev + 1,
            Some(_) => {
                out.push("--".to_string());
                from
            }
            None => from,
        };
        for i in start..=to {
            if i == line_idx {
                out.push(format!(
                    "{}:{}: {}",
                    file.rel,
                    i + 1,
                    display_line(&file.lines[i], Some(pos))
                ));
            } else {
                out.push(format!(
                    "{}-{}- {}",
                    file.rel,
                    i + 1,
                    display_line(&file.lines[i], None)
                ));
            }
        }
        covered_until = Some(to);
    }
    out
}

// ---------------------------------------------------------------------------
// git_status / git_diff (read-only)
// ---------------------------------------------------------------------------
//
// Both tools run the `git` binary directly (no shell) with a fixed
// argument list — the model can only choose among the documented
// options and an in-sandbox pathspec, never pass flags through.
// Read-only hardening:
//   * `GIT_OPTIONAL_LOCKS=0` — status won't refresh/write the index;
//   * `--no-ext-diff --no-textconv` — a repo config can't make diff
//     execute an external diff driver or textconv filter;
//   * `-c core.fsmonitor=false` — no fsmonitor hook execution;
//   * pathspec is always scoped to the project root (`-- .` or an
//     in-root path), so a project inside a larger repo can't see or
//     diff files outside the sandbox.

const GIT_TIMEOUT: Duration = Duration::from_secs(15);

/// Validate the optional `path` argument into a pathspec relative to
/// the project root (`.` for the whole project).
fn git_pathspec(ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
    // Round 354: a non-string `path` refuses by
    // name instead of silently widening to the
    // whole project.
    match opt_path_strict(args)? {
        None => Ok(".".to_string()),
        Some(p) => {
            let resolved = ctx.resolve(p)?;
            let rel = ctx.relative(&resolved);
            Ok(if rel.is_empty() { ".".to_string() } else { rel })
        }
    }
}

async fn run_git(ctx: &ToolContext, args: &[&str]) -> anyhow::Result<String> {
    let root = ctx.root_abs();
    let mut cmd = tokio::process::Command::new("git");
    cmd.arg("--no-pager")
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(&root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let output = tokio::time::timeout(GIT_TIMEOUT, cmd.output())
        .await
        .map_err(|_| anyhow!("git {} timed out", args.first().unwrap_or(&"")))?
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                anyhow!("git executable not found on PATH")
            } else {
                anyhow!("failed to run git: {err}")
            }
        })?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first = stderr.lines().next().unwrap_or("").trim();
        if first.contains("not a git repository") {
            Err(anyhow!(
                "not a git repository: {} is not inside a git work tree",
                root.display()
            ))
        } else {
            Err(anyhow!(
                "git {} failed: {first}",
                args.first().unwrap_or(&"")
            ))
        }
    }
}

/// Strip the repo prefix (`sub/`) from a porcelain status line's
/// path(s), leaving branch (`## …`) lines untouched.
fn strip_status_prefix(line: &str, prefix: &str) -> String {
    if prefix.is_empty() || line.starts_with("##") || line.len() < 4 {
        return line.to_string();
    }
    let (code, path) = line.split_at(3); // "XY "
    let path = match path.split_once(" -> ") {
        Some((old, new)) => format!(
            "{} -> {}",
            old.strip_prefix(prefix).unwrap_or(old),
            new.strip_prefix(prefix).unwrap_or(new)
        ),
        None => path.strip_prefix(prefix).unwrap_or(path).to_string(),
    };
    format!("{code}{path}")
}

pub struct GitStatusTool;

#[async_trait]
impl Tool for GitStatusTool {
    fn name(&self) -> &str {
        "git_status"
    }
    fn read_only(&self) -> bool {
        true
    }
    fn description(&self) -> &str {
        "Read-only `git status` for the project (branch + porcelain format: \
         XY path, ?? = untracked). Scoped to the project root even if it sits \
         inside a larger repository. Never modifies the repo or index."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Limit status to this path inside the project (default: whole project)"}
            },
            "additionalProperties": false
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 354: strict shape (see `search`).
        refuse_unknown_args("git_status", args, &["path"])?;
        let pathspec = git_pathspec(ctx, args)?;
        // Porcelain paths are repo-root-relative; when the project is
        // a subdirectory of the repo, strip that prefix so paths are
        // relative to the project root like every other tool's.
        // (Also validates that we are in a repo at all.)
        let prefix = run_git(ctx, &["rev-parse", "--show-prefix"]).await?;
        let prefix = prefix.trim();
        let out = run_git(
            ctx,
            &[
                "status",
                "--porcelain=v1",
                "--branch",
                "--untracked-files=normal",
                "--",
                &pathspec,
            ],
        )
        .await?;
        let out = out
            .trim_end()
            .lines()
            .map(|line| strip_status_prefix(line, prefix))
            .collect::<Vec<_>>()
            .join("\n");
        // Porcelain with --branch always prints a `## branch` line;
        // anything beyond it means changes.
        if out.lines().count() <= 1 {
            Ok(format!("{out}\n(working tree clean)"))
        } else {
            Ok(ctx.tool_output.truncate_output(out, false))
        }
    }
}

pub struct GitDiffTool;

#[async_trait]
impl Tool for GitDiffTool {
    fn name(&self) -> &str {
        "git_diff"
    }
    fn read_only(&self) -> bool {
        true
    }
    fn description(&self) -> &str {
        "Read-only `git diff` for the project: unstaged changes by default, \
         staged=true for the index, stat=true for a summary, name_status=true \
         for changed-file list. Untracked files never appear in a diff (use \
         git_status). Scoped to the project root; never modifies the repo."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "Limit the diff to this path inside the project (default: whole project)"},
                "staged": {"type": "boolean", "description": "Diff the staged index instead of the working tree"},
                "stat": {"type": "boolean", "description": "Show diffstat summary instead of the full diff"},
                "name_status": {"type": "boolean", "description": "List changed files with status letters instead of the full diff"},
                "context_lines": {"type": "integer", "description": "Context lines around changes (default 3, max 20)"}
            },
            "additionalProperties": false
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 354: strict shape (see `search`).
        refuse_unknown_args(
            "git_diff",
            args,
            &["path", "staged", "stat", "name_status", "context_lines"],
        )?;
        let pathspec = git_pathspec(ctx, args)?;
        let staged = opt_bool(args, "staged")?;
        let stat = opt_bool(args, "stat")?;
        let name_status = opt_bool(args, "name_status")?;
        if stat && name_status {
            return Err(anyhow!("stat and name_status are mutually exclusive"));
        }
        let context = opt_u64_strict(args, "context_lines")?.unwrap_or(3).min(20);
        let unified = format!("--unified={context}");
        let mut git_args: Vec<&str> = vec!["diff", "--no-ext-diff", "--no-textconv", &unified];
        if staged {
            git_args.push("--cached");
        }
        if stat {
            git_args.push("--stat");
        }
        if name_status {
            git_args.push("--name-status");
        }
        git_args.push("--");
        git_args.push(&pathspec);
        let out = run_git(ctx, &git_args).await?;
        if out.trim().is_empty() {
            Ok(if staged {
                "(no staged changes)".to_string()
            } else {
                "(no unstaged changes; untracked files are not shown by git diff — use git_status)"
                    .to_string()
            })
        } else {
            Ok(ctx
                .tool_output
                .truncate_output(out.trim_end().to_string(), false))
        }
    }
}

// ---------------------------------------------------------------------------
// bash
// ---------------------------------------------------------------------------

/// Round 349: the `bash` working directory —
/// the project root by default, or the
/// `workdir`/`cwd` argument resolved through
/// the same sandbox as file paths (relative
/// or absolute-inside-root; `..`/symlink
/// escapes refuse). It must already exist as
/// a directory. Errors name the argument
/// only, never its value. This confines
/// where the command *starts*; the command
/// itself is not sandboxed (see the tool
/// description) and the approval gate, whose
/// resource stays the command, is unchanged.
fn bash_workdir(ctx: &ToolContext, args: &Value) -> anyhow::Result<PathBuf> {
    let mut found: Option<(&str, &str)> = None;
    for key in ["workdir", "cwd"] {
        match args.get(key) {
            None => {}
            Some(Value::String(s)) => match found {
                None => found = Some((key, s)),
                Some((first_key, first)) if first != s => {
                    return Err(anyhow!(
                        "conflicting arguments '{first_key}' and '{key}': give only one spelling"
                    ));
                }
                Some(_) => {}
            },
            Some(_) => return Err(anyhow!("argument '{key}' must be a string")),
        }
    }
    let Some((key, raw)) = found else {
        return Ok(ctx.root_abs());
    };
    if raw.trim().is_empty() {
        return Err(anyhow!("argument '{key}' must not be empty"));
    }
    let resolved = ctx
        .resolve(raw)
        .map_err(|_| anyhow!("argument '{key}' must stay inside the project root"))?;
    if !resolved.is_dir() {
        return Err(anyhow!(
            "argument '{key}' must name an existing directory inside the project root"
        ));
    }
    Ok(resolved)
}

/// Round 349: the `bash` timeout — OpenCode
/// `timeout` in milliseconds beside the
/// existing `timeout_secs`. Both present
/// must agree exactly; junk (non-integer,
/// zero, negative, fractional) refuses by
/// argument name with the value never
/// echoed, instead of the old silent
/// fallback to the default for a junk
/// `timeout_secs`. The 30s default and the
/// 300s cap are unchanged (values above the
/// cap clamp to it, as `timeout_secs`
/// already did), so this never loosens
/// timeout safety.
fn bash_timeout(args: &Value, default: Duration) -> anyhow::Result<Duration> {
    let parse = |key: &str| -> anyhow::Result<Option<u64>> {
        match args.get(key) {
            None => Ok(None),
            Some(value) => match value.as_u64() {
                Some(n) if n > 0 => Ok(Some(n)),
                _ => Err(anyhow!("argument '{key}' must be a positive whole number")),
            },
        }
    };
    let timeout_ms = parse("timeout")?;
    let timeout_secs = parse("timeout_secs")?;
    match (timeout_ms, timeout_secs) {
        (Some(ms), Some(secs)) => {
            if secs.checked_mul(1000) != Some(ms) {
                return Err(anyhow!(
                    "conflicting arguments 'timeout' and 'timeout_secs': give only one, or both agreeing"
                ));
            }
            Ok(Duration::from_millis(ms.min(300_000)))
        }
        (Some(ms), None) => Ok(Duration::from_millis(ms.min(300_000))),
        (None, Some(secs)) => Ok(Duration::from_secs(secs.min(300))),
        (None, None) => Ok(default),
    }
}

pub struct BashTool {
    pub default_timeout: Duration,
}

impl Default for BashTool {
    fn default() -> Self {
        Self {
            default_timeout: Duration::from_secs(30),
        }
    }
}

#[async_trait]
impl Tool for BashTool {
    fn name(&self) -> &str {
        "bash"
    }
    fn description(&self) -> &str {
        "Run a shell command with the project root as working directory (or `workdir`, a directory inside the project root; `cwd` is accepted as an alias). `description` is an optional short label. `timeout` is in milliseconds and `timeout_secs` in seconds (default 30s, max 300s either way; give only one, or both agreeing). Returns exit code, stdout and stderr. Not sandboxed — the approval hook is the gate, and the command itself can still reach outside the project."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": {"type": "string", "description": "Shell command to run"},
                "description": {"type": "string", "description": "Optional short label for the command"},
                "workdir": {"type": "string", "description": "Working directory inside the project root (default: the project root)"},
                "cwd": {"type": "string", "description": "Alias for workdir"},
                "timeout": {"type": "integer", "minimum": 1, "maximum": 300000, "description": "Kill the command after this many milliseconds (default 30000, max 300000)"},
                "timeout_secs": {"type": "integer", "minimum": 1, "maximum": 300, "description": "Kill the command after this many seconds (default 30, max 300)"},
                "background": {"type": "boolean", "description": "Only false is supported; background runs are refused, never silently run in the foreground"}
            },
            "required": ["command"],
            "additionalProperties": false
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 354: strict shape — an unknown key
        // (say `env`, `shell` or a background-run
        // spelling this tool does not take) refuses
        // by name instead of being silently ignored
        // while the command runs without it, a
        // non-string `command` refuses by name, and
        // an empty command refuses instead of
        // running a silent no-op. Nothing runs on
        // a refusal; documented shapes are exact.
        refuse_unknown_args(
            "bash",
            args,
            &[
                "command",
                "description",
                "workdir",
                "cwd",
                "timeout",
                "timeout_secs",
                "background",
            ],
        )?;
        let command = req_str_no_conflict(args, &["command"])?;
        if command.trim().is_empty() {
            return Err(anyhow!("argument 'command' must not be empty"));
        }
        // Round 349: OpenCode `shell`/`bash`
        // argument shape — `description`,
        // `workdir` (alias `cwd`) and `timeout`
        // in milliseconds beside the existing
        // `timeout_secs`. Before this, a model
        // speaking that shape had all three
        // silently ignored: the command ran in
        // the project root under the 30s
        // default whatever it asked for. Junk
        // or conflicting spellings refuse by
        // argument name (values never echoed)
        // instead of silently picking one, the
        // workdir stays sandboxed inside the
        // project root, and the default (30s)
        // and cap (300s) are unchanged — the
        // documented OpenCode 120s default and
        // background runs are not adopted, so
        // timeout safety never loosens.
        match args.get("description") {
            None | Some(Value::String(_)) => {}
            Some(_) => return Err(anyhow!("argument 'description' must be a string")),
        }
        match args.get("background") {
            None | Some(Value::Bool(false)) => {}
            Some(Value::Bool(true)) => {
                return Err(anyhow!(
                    "argument 'background' is not supported: background runs are refused, never silently run in the foreground"
                ));
            }
            Some(_) => return Err(anyhow!("argument 'background' must be a boolean")),
        }
        let workdir = bash_workdir(ctx, args)?;
        let timeout = bash_timeout(args, self.default_timeout)?;
        // Round 236: the configured `shell`
        // (trusted/user config only) or the
        // platform default, with the argument
        // style that shell family takes.
        let (program, args) =
            crate::shell_escape::shell_command(ctx.shell.shell.as_deref(), command);
        let mut cmd = tokio::process::Command::new(&program);
        cmd.args(&args);
        cmd.current_dir(&workdir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let output = tokio::time::timeout(timeout, cmd.output())
            .await
            .map_err(|_| {
                // Whole-second timeouts keep the
                // pre-349 message byte-identically;
                // a millisecond timeout reports ms.
                let ms = timeout.as_millis();
                if ms % 1000 == 0 {
                    anyhow!("command timed out after {}s: {command}", timeout.as_secs())
                } else {
                    anyhow!("command timed out after {ms}ms: {command}")
                }
            })?
            .with_context(|| format!("failed to run command: {command}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut result = format!(
            "exit code: {}\nstdout:\n{}",
            output
                .status
                .code()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "signal".into()),
            stdout
        );
        if !stderr.trim().is_empty() {
            result.push_str(&format!("\nstderr:\n{stderr}"));
        }
        Ok(ctx.tool_output.truncate_output(result, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_project() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-tools-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sandbox_rejects_escapes() {
        let root = temp_project();
        let ctx = ToolContext::new(&root);
        assert!(ctx.resolve("src/main.rs").is_ok());
        assert!(ctx.resolve("./a/../b.txt").is_ok());
        assert!(ctx.resolve("../outside.txt").is_err());
        assert!(ctx.resolve("a/../../outside.txt").is_err());
        assert!(ctx.resolve("/etc/passwd").is_err());
        // Absolute path inside the root is fine.
        let inside = root.join("x.txt");
        assert!(ctx.resolve(inside.to_str().unwrap()).is_ok());
        std::fs::remove_dir_all(&root).ok();
    }

    #[cfg(unix)]
    #[test]
    fn sandbox_rejects_symlink_escape() {
        let root = temp_project();
        let outside = temp_project();
        std::fs::write(outside.join("secret.txt"), "secret").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let ctx = ToolContext::new(&root);
        assert!(ctx.resolve("link/secret.txt").is_err());
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&outside).ok();
    }

    /// F-06: canonicalize() fails on a dangling symlink, so the old ancestor
    /// walk skipped the link and allowed write_file to follow it. The target
    /// path below does not exist yet, so writing must be refused and nothing
    /// may appear outside the project root.
    #[cfg(unix)]
    #[tokio::test]
    async fn sandbox_rejects_dangling_symlink_write_escape() {
        let root = temp_project();
        let outside = temp_project();
        let target = outside.join("created-outside.txt");
        std::os::unix::fs::symlink(&target, root.join("dangling.txt")).unwrap();
        let ctx = ToolContext::new(&root);
        assert!(ctx.resolve("dangling.txt").is_err());
        let registry = ToolRegistry::with_builtins(&root);
        let err = registry
            .execute(
                "write_file",
                &json!({"path": "dangling.txt", "content": "escaped"}),
                &approve_all,
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("dangling symlink"), "{err}");
        assert!(
            !target.exists(),
            "write followed the dangling symlink outside root"
        );
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&outside).ok();
    }

    #[tokio::test]
    async fn write_read_and_edit_roundtrip() {
        let root = temp_project();
        let registry = ToolRegistry::with_builtins(&root);
        let out = registry
            .execute(
                "write_file",
                &json!({"path": "sub/hello.txt", "content": "hello world\nhello again\n"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("sub/hello.txt"), "{out}");

        let read = registry
            .execute("read_file", &json!({"path": "sub/hello.txt"}), &approve_all)
            .await
            .unwrap();
        assert_eq!(read, "hello world\nhello again\n");

        // Non-unique old_text is rejected and the file is unchanged.
        let err = registry
            .execute(
                "edit_file",
                &json!({"path": "sub/hello.txt", "old_text": "hello", "new_text": "hi"}),
                &approve_all,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("unique"), "{err}");

        // Missing old_text is rejected too.
        assert!(registry
            .execute(
                "edit_file",
                &json!({"path": "sub/hello.txt", "old_text": "nope", "new_text": "hi"}),
                &approve_all,
            )
            .await
            .is_err());

        registry
            .execute(
                "edit_file",
                &json!({"path": "sub/hello.txt", "old_text": "hello world", "new_text": "hi world"}),
                &approve_all,
            )
            .await
            .unwrap();
        let read = registry
            .execute("read_file", &json!({"path": "sub/hello.txt"}), &approve_all)
            .await
            .unwrap();
        assert!(read.starts_with("hi world"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn edit_file_replace_all_and_opencode_spellings() {
        // Round 348: OpenCode `edit`/`write`
        // argument shape.
        let root = temp_project();
        let registry = ToolRegistry::with_builtins(&root);
        // write_file via the OpenCode `filePath`.
        let out = registry
            .execute(
                "write_file",
                &json!({"filePath": "notes.txt", "content": "cat cat cat\n"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("notes.txt"), "{out}");
        // Default edit still requires uniqueness
        // and names the replaceAll route.
        let err = registry
            .execute(
                "edit_file",
                &json!({"path": "notes.txt", "old_text": "cat", "new_text": "dog"}),
                &approve_all,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("replaceAll"), "{err}");
        assert_eq!(
            std::fs::read_to_string(root.join("notes.txt")).unwrap(),
            "cat cat cat\n"
        );
        // replaceAll with OpenCode spellings
        // replaces every occurrence and counts.
        let out = registry
            .execute(
                "edit_file",
                &json!({"filePath": "notes.txt", "oldString": "cat",
                        "newString": "dog", "replaceAll": true}),
                &approve_all,
            )
            .await
            .unwrap();
        assert_eq!(out, "edited notes.txt (replaced 3 occurrences)");
        assert_eq!(
            std::fs::read_to_string(root.join("notes.txt")).unwrap(),
            "dog dog dog\n"
        );
        // replaceAll on a single occurrence counts
        // one; replaceAll:false keeps the plain
        // byte-identical output.
        let out = registry
            .execute(
                "edit_file",
                &json!({"path": "notes.txt", "old_text": "dog dog dog",
                        "new_text": "dog", "replace_all": true}),
                &approve_all,
            )
            .await
            .unwrap();
        assert_eq!(out, "edited notes.txt (replaced 1 occurrence)");
        let out = registry
            .execute(
                "edit_file",
                &json!({"path": "notes.txt", "old_text": "dog",
                        "new_text": "fox", "replaceAll": false}),
                &approve_all,
            )
            .await
            .unwrap();
        assert_eq!(out, "edited notes.txt");
        // A no-op edit refuses (old must differ
        // from new) and changes nothing.
        let err = registry
            .execute(
                "edit_file",
                &json!({"path": "notes.txt", "oldString": "fox", "newString": "fox"}),
                &approve_all,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("must differ"), "{err}");
        // Junk/conflicting arguments refuse by
        // name, values never echoed.
        for (args, needle) in [
            (
                json!({"path": "notes.txt", "old_text": "fox",
                       "new_text": "owl", "replaceAll": "sekrit-yes"}),
                "replaceAll",
            ),
            (
                json!({"path": "notes.txt", "filePath": "sekrit-other.txt",
                       "old_text": "fox", "new_text": "owl"}),
                "conflicting arguments 'path' and 'filePath'",
            ),
            (
                json!({"path": "notes.txt", "old_text": "fox",
                       "oldString": "sekrit", "new_text": "owl"}),
                "conflicting arguments 'old_text' and 'oldString'",
            ),
            (
                json!({"path": "notes.txt", "old_text": "fox",
                       "new_text": "owl", "replaceAll": true,
                       "replace_all": false}),
                "conflicting arguments 'replaceAll' and 'replace_all'",
            ),
            (
                json!({"filePath": 42, "content": "x"}),
                "argument 'filePath' must be a string",
            ),
        ] {
            let tool = if args.get("content").is_some() {
                "write_file"
            } else {
                "edit_file"
            };
            let err = registry
                .execute(tool, &args, &approve_all)
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains(needle), "{err}");
            assert!(!err.contains("sekrit"), "{err}");
        }
        assert_eq!(
            std::fs::read_to_string(root.join("notes.txt")).unwrap(),
            "fox\n"
        );
        // The schema advertises the OpenCode
        // spellings and replaceAll.
        let schema = EditFileTool.parameters_schema();
        for key in ["filePath", "oldString", "newString", "replaceAll"] {
            assert!(schema["properties"].get(key).is_some(), "{key}");
        }
        assert!(WriteFileTool.parameters_schema()["properties"]
            .get("filePath")
            .is_some());
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn read_file_lists_directories_with_paging_and_sandbox() {
        // Round 346: OpenCode `read` directory listing.
        let root = temp_project();
        for rel in [
            "src/main.rs",
            "src/Beta.rs",
            "src/alpha.rs",
            "src/deep/mod.rs",
            "src/.hidden",
            "src/target/gen.rs",
            "empty/.keep",
        ] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        std::fs::remove_file(root.join("empty/.keep")).unwrap();
        std::fs::write(root.join(".gitignore"), "ignored.txt\n").unwrap();
        std::fs::write(root.join("src/ignored.txt"), "x").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let read = |args: Value| {
            let registry = &registry;
            async move { registry.execute("read_file", &args, &approve_all).await }
        };
        // Non-recursive, case-insensitive order, dirs
        // marked, hidden/gitignored/build entries
        // included on an explicit read, no absolute path.
        let out = read(json!({"path": "src"})).await.unwrap();
        assert_eq!(
            out,
            "src/ (directory, 7 entries)\n.hidden\nalpha.rs\nBeta.rs\ndeep/\nignored.txt\nmain.rs\ntarget/"
        );
        assert!(!out.contains(root.to_str().unwrap()), "{out}");
        // Root via "." and the OpenCode filePath alias.
        let out = read(json!({"filePath": "."})).await.unwrap();
        assert!(out.starts_with(". (directory, 3 entries)"), "{out}");
        assert!(out.contains("\nsrc/"), "{out}");
        // Paging: offset/limit over entries, honest note.
        let out = read(json!({"path": "src", "offset": 2, "limit": 2}))
            .await
            .unwrap();
        assert_eq!(
            out,
            "src/ (directory, 7 entries)\nBeta.rs\ndeep/\n\u{2026}[showing entries 3-4 of 7; use offset=4 to continue]"
        );
        let out = read(json!({"path": "src", "offset": 6})).await.unwrap();
        assert!(
            out.ends_with("target/\n\u{2026}[showing entries 7-7 of 7]"),
            "{out}"
        );
        let out = read(json!({"path": "src", "offset": 99})).await.unwrap();
        assert!(out.contains("offset 99 is past the end"), "{out}");
        let out = read(json!({"path": "src", "limit": 0})).await.unwrap();
        assert!(out.contains("limit 0 shows no entries"), "{out}");
        // Empty directory.
        let out = read(json!({"path": "empty"})).await.unwrap();
        assert_eq!(out, "empty/ (directory, 0 entries)\n(empty)");
        // Junk paging refuses by name, value un-echoed;
        // escapes and missing paths still refuse.
        let err = read(json!({"path": "src", "offset": "secret-offset"}))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("'offset'"), "{err}");
        assert!(!err.to_string().contains("secret-offset"), "{err}");
        assert!(read(json!({"path": "src", "limit": -1})).await.is_err());
        assert!(read(json!({"path": "../"})).await.is_err());
        assert!(read(json!({"path": "nope"})).await.is_err());
        // Regular files: a whole read is exact and
        // unchanged; an explicitly paged read is
        // the numbered page (round 347).
        std::fs::write(root.join("note.txt"), "one\ntwo\nthree\n").unwrap();
        assert_eq!(
            read(json!({"path": "note.txt"})).await.unwrap(),
            "one\ntwo\nthree\n"
        );
        assert_eq!(
            read(json!({"path": "note.txt", "offset": 1, "limit": 1}))
                .await
                .unwrap(),
            "note.txt (file, 3 lines)\n2: two\n\u{2026}[showing lines 2-2 of 3; use offset=2 to continue]"
        );
        // Plan mode offers it (read-only tool).
        assert!(registry
            .definitions_for_mode(crate::types::AgentMode::Plan)
            .iter()
            .any(|d| d["function"]["name"] == "read_file"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn read_file_paged_reads_are_numbered_capped_and_honest() {
        // Round 347: OpenCode `read` numbered pages
        // on an explicit offset/limit; a whole read
        // stays exact so edit exact text is safe.
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "one\r\ntwo\nthree").unwrap();
        std::fs::write(root.join("empty.txt"), "").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let read = |args: Value| {
            let registry = &registry;
            async move { registry.execute("read_file", &args, &approve_all).await }
        };
        // Whole read: exact bytes, CRLF and the
        // missing final newline preserved.
        assert_eq!(
            read(json!({"path": "note.txt"})).await.unwrap(),
            "one\r\ntwo\nthree"
        );
        // Explicit offset 0 pages (numbered), and a
        // page covering the file needs no note.
        assert_eq!(
            read(json!({"path": "note.txt", "offset": 0, "limit": 99}))
                .await
                .unwrap(),
            "note.txt (file, 3 lines)\n1: one\n2: two\n3: three"
        );
        // Offset alone pages to the end, stated.
        assert_eq!(
            read(json!({"path": "note.txt", "offset": 2}))
                .await
                .unwrap(),
            "note.txt (file, 3 lines)\n3: three\n\u{2026}[showing lines 3-3 of 3]"
        );
        // Empty / past-the-end / limit 0 are stated,
        // never a silent empty result.
        assert_eq!(
            read(json!({"path": "empty.txt", "limit": 5}))
                .await
                .unwrap(),
            "empty.txt (file, 0 lines)\n(empty)"
        );
        let out = read(json!({"path": "note.txt", "offset": 99}))
            .await
            .unwrap();
        assert!(out.contains("offset 99 is past the end"), "{out}");
        let out = read(json!({"path": "note.txt", "limit": 0})).await.unwrap();
        assert!(out.contains("limit 0 shows no lines"), "{out}");
        // Junk paging still refuses by name.
        let err = read(json!({"path": "note.txt", "limit": "secret-limit"}))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("'limit'"), "{err}");
        assert!(!err.to_string().contains("secret-limit"), "{err}");

        // Line cap: limit past 2,000 still pages
        // inside the caps — under the default
        // tool_output the header and note count
        // too, so 1,998 numbered lines ride.
        let many: String = (1..=2100).map(|n| format!("line{n}\n")).collect();
        std::fs::write(root.join("many.txt"), many).unwrap();
        let out = read(json!({"path": "many.txt", "limit": 5000}))
            .await
            .unwrap();
        assert_eq!(out.lines().count(), 2000, "header + page + note");
        assert!(out.contains("\n1998: line1998\n"), "page end");
        assert!(!out.contains("1999: line1999"), "cap holds");
        assert!(
            out.ends_with("showing lines 1-1998 of 2100; use offset=1998 to continue]"),
            "{out:.200}"
        );
        // The continuation offset really continues.
        let out = read(json!({"path": "many.txt", "offset": 1998, "limit": 2}))
            .await
            .unwrap();
        assert!(out.contains("\n1999: line1999\n2000: line2000\n"), "{out}");

        // Byte cap: 1,000 wide lines page inside
        // 50 KiB, note included, offset advances.
        let wide: String = (1..=1000)
            .map(|n| format!("{n:04}{}\n", "x".repeat(96)))
            .collect();
        std::fs::write(root.join("wide.txt"), wide).unwrap();
        let out = read(json!({"path": "wide.txt", "limit": 1000}))
            .await
            .unwrap();
        assert!(out.len() <= MAX_READ_PAGE_BYTES, "{} bytes", out.len());
        assert!(out.contains("use offset="), "{out:.200}");
        assert!(!out.contains("\n1000: "), "byte cap cut the page");

        // A long line is shortened after 2,000
        // characters in a page, exact in a whole read.
        let long = "y".repeat(2500);
        std::fs::write(root.join("long.txt"), format!("{long}\nshort\n")).unwrap();
        let out = read(json!({"path": "long.txt", "limit": 1})).await.unwrap();
        assert_eq!(out.matches('y').count(), 2000, "{out:.120}");
        assert!(
            out.contains("[line shortened after 2000 characters]"),
            "{out:.120}"
        );
        assert_eq!(
            read(json!({"path": "long.txt"})).await.unwrap(),
            format!("{long}\nshort\n")
        );

        // A smaller tool_output wins over the page
        // caps, and the continue note survives it.
        let small = ToolRegistry::with_builtins(&root).with_tool_output(ToolOutputSettings {
            max_lines: Some(5),
            max_bytes: Some(400),
            ..Default::default()
        });
        let out = small
            .execute(
                "read_file",
                &json!({"path": "many.txt", "limit": 100}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.lines().count() <= 5, "{out}");
        assert!(out.len() <= 400, "{} bytes: {out}", out.len());
        assert!(out.contains("use offset=3 to continue"), "{out}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn read_file_directory_listing_never_follows_symlinks_out() {
        // Round 346: symlink entries are marked and
        // their targets undisclosed; a symlinked
        // directory escaping the root refuses, one
        // pointing inside lists.
        let root = temp_project();
        let outside = temp_project();
        std::fs::write(outside.join("secret.txt"), "secret").unwrap();
        std::fs::create_dir_all(root.join("real")).unwrap();
        std::fs::write(root.join("real/inside.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("escape")).unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("alias")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("real/link.txt")).unwrap();
        // A newline in a filename cannot forge lines.
        std::fs::write(root.join("real/bad\nname.txt"), "x").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let out = registry
            .execute("read_file", &json!({"path": "."}), &approve_all)
            .await
            .unwrap();
        assert!(out.contains("\nalias@"), "{out}");
        assert!(out.contains("\nescape@"), "{out}");
        assert!(!out.contains(outside.to_str().unwrap()), "{out}");
        assert!(!out.contains("secret"), "{out}");
        // The escaping directory itself refuses.
        assert!(registry
            .execute("read_file", &json!({"path": "escape"}), &approve_all)
            .await
            .is_err());
        // Inside-pointing alias lists; symlink entry
        // marked, newline escaped onto one line.
        let out = registry
            .execute("read_file", &json!({"path": "alias"}), &approve_all)
            .await
            .unwrap();
        assert!(out.contains("link.txt@"), "{out}");
        assert!(out.contains("bad\\nname.txt"), "{out}");
        assert_eq!(out.lines().count(), 4, "{out}");
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&outside).ok();
    }

    #[tokio::test]
    async fn glob_finds_paths_hidden_limit_and_refusals() {
        // Round 344: OpenCode `glob` — pattern/path/hidden/limit,
        // read-only, gitignore + build dirs honoured like search.
        let root = temp_project();
        for rel in [
            "src/main.rs",
            "src/lib.rs",
            "src/deep/mod.rs",
            "tests/it.rs",
            "README.md",
            ".hidden/secret.rs",
            ".dotfile.rs",
            "target/gen.rs",
            "ignored.rs",
        ] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        std::fs::write(root.join(".gitignore"), "ignored.rs\n").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let glob = |args: Value| {
            let registry = &registry;
            async move { registry.execute("glob", &args, &approve_all).await }
        };
        // ** pattern, path order, hidden/target/gitignored excluded.
        let out = glob(json!({"pattern": "**/*.rs"})).await.unwrap();
        assert_eq!(out, "src/deep/mod.rs\nsrc/lib.rs\nsrc/main.rs\ntests/it.rs");
        // No-slash pattern matches the basename at any depth.
        let out = glob(json!({"pattern": "*.md"})).await.unwrap();
        assert_eq!(out, "README.md");
        // path scopes the match; results stay root-relative.
        let out = glob(json!({"pattern": "**/*.rs", "path": "src"}))
            .await
            .unwrap();
        assert_eq!(out, "src/deep/mod.rs\nsrc/lib.rs\nsrc/main.rs");
        // hidden includes dotfiles/dot-dirs (gitignore still applies).
        let out = glob(json!({"pattern": "**/*.rs", "hidden": true}))
            .await
            .unwrap();
        assert!(out.contains(".hidden/secret.rs"), "{out}");
        assert!(out.contains(".dotfile.rs"), "{out}");
        assert!(!out.contains("ignored.rs"), "{out}");
        assert!(!out.contains("target/"), "{out}");
        // limit truncates with an honest note.
        let out = glob(json!({"pattern": "**/*.rs", "limit": 2}))
            .await
            .unwrap();
        assert!(out.starts_with("src/deep/mod.rs\nsrc/lib.rs\n"), "{out}");
        assert!(out.contains("results truncated: showing first 2"), "{out}");
        // No match is a plain answer, not an error.
        let out = glob(json!({"pattern": "**/*.py"})).await.unwrap();
        assert!(out.contains("no files match"), "{out}");
        // Refusals: empty/absolute/escaping pattern, file as path,
        // escaping path, non-boolean hidden.
        for args in [
            json!({"pattern": ""}),
            json!({"pattern": "/etc/**"}),
            json!({"pattern": "../**/*.rs"}),
            json!({"pattern": "*.rs", "path": "README.md"}),
            json!({"pattern": "*.rs", "path": "../outside"}),
            json!({"pattern": "*.rs", "hidden": "yes"}),
        ] {
            assert!(glob(args).await.is_err());
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn grep_regex_literal_include_case_and_limit() {
        // Round 345: OpenCode `grep` — regex by default,
        // literal/caseSensitive/include/path/limit,
        // read-only, gitignore + build dirs honoured
        // like search; literal `search` unchanged.
        let root = temp_project();
        for (rel, body) in [
            ("src/main.rs", "fn timeout() {}\nlet TIMEOUT = 30;\n"),
            ("src/lib.ts", "export const timeout = 30;\n"),
            ("docs/readme.md", "timeout. literally\n"),
            ("target/gen.rs", "fn timeout() {}\n"),
            ("ignored.rs", "fn timeout() {}\n"),
        ] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        std::fs::write(root.join(".gitignore"), "ignored.rs\n").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let grep = |args: Value| {
            let registry = &registry;
            async move { registry.execute("grep", &args, &approve_all).await }
        };
        // Regex: anchors/classes work; case-sensitive by
        // default; target/gitignored excluded.
        let out = grep(json!({"pattern": "^fn timeout"})).await.unwrap();
        assert_eq!(out, "src/main.rs:1: fn timeout() {}");
        let out = grep(json!({"pattern": "TIMEOUT|timeout = 30"}))
            .await
            .unwrap();
        assert!(out.contains("src/lib.ts:1:"), "{out}");
        assert!(out.contains("src/main.rs:2:"), "{out}");
        assert!(!out.contains("target/"), "{out}");
        assert!(!out.contains("ignored.rs"), "{out}");
        // caseSensitive:false folds case.
        let out =
            grep(json!({"pattern": "timeout", "caseSensitive": false, "path": "src/main.rs"}))
                .await
                .unwrap();
        assert_eq!(out.lines().count(), 2, "{out}");
        // include filters by file glob, even with a
        // named file path.
        let out = grep(json!({"pattern": "timeout", "include": "*.ts"}))
            .await
            .unwrap();
        assert_eq!(out, "src/lib.ts:1: export const timeout = 30;");
        let out = grep(json!({"pattern": "timeout", "include": "*.ts", "path": "src/main.rs"}))
            .await
            .unwrap();
        assert_eq!(out, "no matches");
        // literal: the dot is text, not any-char.
        let out = grep(json!({"pattern": "timeout.", "literal": true}))
            .await
            .unwrap();
        assert_eq!(out, "docs/readme.md:1: timeout. literally");
        // limit truncates matching lines with a note.
        let out = grep(json!({"pattern": "timeout|TIMEOUT", "limit": 2}))
            .await
            .unwrap();
        assert_eq!(out.lines().count(), 3, "{out}");
        assert!(out.contains("results truncated at 2"), "{out}");
        // No match is a plain answer, not an error.
        let out = grep(json!({"pattern": "zzz[0-9]+"})).await.unwrap();
        assert_eq!(out, "no matches");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn grep_refusals_never_echo_the_pattern() {
        // Round 345: invalid/unsupported regex, empty and
        // oversized patterns, escaping/missing path and
        // junk argument types refuse by name; the
        // pattern text itself is never echoed, and a
        // catastrophic-backtracking shape completes
        // (linear-time engine).
        let root = temp_project();
        std::fs::write(root.join("a.txt"), format!("{}b\n", "a".repeat(200))).unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let grep = |args: Value| {
            let registry = &registry;
            async move { registry.execute("grep", &args, &approve_all).await }
        };
        for args in [
            json!({"pattern": ""}),
            json!({"pattern": "(unclosed-secret"}),
            json!({"pattern": "(?=lookahead-secret)x"}),
            json!({"pattern": "(a)\\1-secret"}),
            json!({"pattern": "x".repeat(1001)}),
            json!({"pattern": "a", "path": "../outside"}),
            json!({"pattern": "a", "path": "missing.txt"}),
            json!({"pattern": "a", "literal": "yes"}),
            json!({"pattern": "a", "caseSensitive": "no"}),
            json!({"pattern": "a", "include": 42}),
        ] {
            let err = grep(args).await.unwrap_err().to_string();
            assert!(!err.contains("secret"), "{err}");
        }
        // (a+)+$ against a long non-matching line is the
        // classic exponential shape for backtrackers.
        let out = grep(json!({"pattern": "(a+)+$"})).await.unwrap();
        assert_eq!(out, "no matches");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn search_family_git_and_bash_strict_shape_round354() {
        // Round 354: the remaining built-in tools
        // refuse unknown keys, junk types and
        // disagreeing spellings by argument name,
        // values never echoed, nothing searched,
        // diffed or run; documented shapes keep
        // working byte-identically (clamps too).
        let root = temp_project();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.txt"), "needle here\n").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let run = |tool: &'static str, args: Value| {
            let registry = &registry;
            async move { registry.execute(tool, &args, &approve_all).await }
        };
        for (tool, args, needle) in [
            (
                "search",
                json!({"pattern": "needle", "regex": true}),
                "unknown argument 'regex'",
            ),
            (
                "search",
                json!({"pattern": "needle", "query": "sekrit-other"}),
                "conflicting arguments 'pattern' and 'query'",
            ),
            (
                "search",
                json!({"pattern": "needle", "path": 42}),
                "argument 'path' must be a string",
            ),
            (
                "search",
                json!({"pattern": "needle", "max_results": "sekrit"}),
                "argument 'max_results' must be a non-negative integer",
            ),
            (
                "search",
                json!({"pattern": "needle", "context_lines": -1}),
                "argument 'context_lines'",
            ),
            (
                "search",
                json!({"pattern": "needle", "respect_gitignore": "sekrit"}),
                "argument 'respect_gitignore' must be a boolean",
            ),
            (
                "search",
                json!({"pattern": "needle", "output_mode": "sekrit-mode"}),
                "argument 'output_mode' must be",
            ),
            (
                "search",
                json!({"pattern": 42}),
                "argument 'pattern' must be a string",
            ),
            (
                "glob",
                json!({"pattern": "**/*.txt", "hidden_files": true}),
                "unknown argument 'hidden_files'",
            ),
            (
                "glob",
                json!({"pattern": "**/*.txt", "path": true}),
                "argument 'path' must be a string",
            ),
            (
                "glob",
                json!({"pattern": "**/*.txt", "limit": 1.5}),
                "argument 'limit' must be a non-negative integer",
            ),
            (
                "grep",
                json!({"pattern": "needle", "multiline": true}),
                "unknown argument 'multiline'",
            ),
            (
                "grep",
                json!({"pattern": "needle", "path": ["src"]}),
                "argument 'path' must be a string",
            ),
            (
                "grep",
                json!({"pattern": "needle", "limit": null}),
                "argument 'limit' must be a non-negative integer",
            ),
            (
                "git_status",
                json!({"porcelain": true}),
                "unknown argument 'porcelain'",
            ),
            (
                "git_status",
                json!({"path": 42}),
                "argument 'path' must be a string",
            ),
            (
                "git_diff",
                json!({"cached": true}),
                "unknown argument 'cached'",
            ),
            (
                "git_diff",
                json!({"context_lines": "sekrit"}),
                "argument 'context_lines' must be a non-negative integer",
            ),
            (
                "bash",
                json!({"command": "echo sekrit-ran", "env": {"A": "sekrit"}}),
                "unknown argument 'env'",
            ),
            (
                "bash",
                json!({"command": 42, "description": "sekrit"}),
                "argument 'command' must be a string",
            ),
            (
                "bash",
                json!({"command": "   "}),
                "argument 'command' must not be empty",
            ),
        ] {
            let err = run(tool, args).await.unwrap_err().to_string();
            assert!(err.contains(needle), "{tool}: {err}");
            assert!(!err.contains("sekrit"), "{tool}: {err}");
        }
        // The refused bash command never ran.
        assert!(!root.join("sekrit-ran").exists());
        // Documented shapes unchanged: agreeing
        // search spellings, empty/dot path = root,
        // numeric clamps, plain bash.
        let out = run(
            "search",
            json!({"pattern": "needle", "query": "needle", "path": ".", "max_results": 0}),
        )
        .await
        .unwrap();
        assert!(out.contains("src/a.txt:1:"), "{out}");
        let out = run(
            "glob",
            json!({"pattern": "**/*.txt", "path": "", "limit": 5000}),
        )
        .await
        .unwrap();
        assert_eq!(out, "src/a.txt");
        let out = run("grep", json!({"pattern": "needle", "limit": 0}))
            .await
            .unwrap();
        assert!(out.contains("src/a.txt:1:"), "{out}");
        let out = run(
            "bash",
            json!({"command": "echo documented", "description": "label"}),
        )
        .await
        .unwrap();
        assert!(out.contains("documented"), "{out}");
        // Schemas advertise the strict shape.
        for schema in [
            SearchTool.parameters_schema(),
            GlobTool.parameters_schema(),
            GrepTool.parameters_schema(),
            GitStatusTool.parameters_schema(),
            GitDiffTool.parameters_schema(),
            BashTool::default().parameters_schema(),
        ] {
            assert_eq!(schema["additionalProperties"], json!(false), "{schema}");
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn search_finds_matches_and_skips_ignored_dirs() {
        let root = temp_project();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::write(root.join("src/a.rs"), "fn needle() {}\n").unwrap();
        std::fs::write(root.join("target/b.rs"), "fn needle() {}\n").unwrap();
        std::fs::write(root.join("node_modules/pkg/c.js"), "needle\n").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let out = registry
            .execute("search", &json!({"pattern": "needle"}), &approve_all)
            .await
            .unwrap();
        assert!(out.contains("src/a.rs:1:"), "{out}");
        assert!(!out.contains("target/"), "{out}");
        assert!(!out.contains("node_modules"), "{out}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn bash_runs_in_project_root_with_timeout() {
        let root = temp_project();
        std::fs::write(root.join("marker.txt"), "x").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let out = registry
            .execute(
                "bash",
                &json!({"command": "ls marker.txt && echo done"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("exit code: 0"), "{out}");
        assert!(out.contains("done"), "{out}");

        let err = registry
            .execute(
                "bash",
                &json!({"command": "sleep 5", "timeout_secs": 1}),
                &approve_all,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("timed out"), "{err}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn bash_workdir_timeout_description_opencode_shape() {
        // Round 349: OpenCode `shell`/`bash`
        // `description`/`workdir`/`timeout`
        // (milliseconds) beside `timeout_secs`.
        let root = temp_project();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/marker.txt"), "in-src").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let bash = |args: Value| {
            let registry = &registry;
            async move { registry.execute("bash", &args, &approve_all).await }
        };
        // workdir + description: runs in src.
        let out = bash(json!({"command": "cat marker.txt",
                              "description": "read the marker",
                              "workdir": "src"}))
        .await
        .unwrap();
        assert!(out.contains("in-src"), "{out}");
        // The `cwd` alias, agreeing spellings,
        // and an absolute in-root workdir.
        let out = bash(json!({"command": "cat marker.txt", "cwd": "src",
                              "workdir": "src"}))
        .await
        .unwrap();
        assert!(out.contains("in-src"), "{out}");
        let abs = root.join("src").to_string_lossy().into_owned();
        let out = bash(json!({"command": "cat marker.txt", "workdir": abs}))
            .await
            .unwrap();
        assert!(out.contains("in-src"), "{out}");
        // Escaping, missing, file, conflicting
        // and junk workdirs refuse by argument
        // name, value never echoed.
        for args in [
            json!({"command": "ls", "workdir": "../outside-secret-dir"}),
            json!({"command": "ls", "workdir": "no-such-dir-secret"}),
            json!({"command": "ls", "workdir": "src/marker.txt"}),
            json!({"command": "ls", "workdir": "src", "cwd": "."}),
            json!({"command": "ls", "workdir": 42}),
            json!({"command": "ls", "description": 42}),
        ] {
            let err = bash(args).await.unwrap_err().to_string();
            assert!(
                err.contains("workdir") || err.contains("cwd") || err.contains("description"),
                "{err}"
            );
            assert!(!err.contains("secret"), "{err}");
        }
        // Millisecond timeout fires and reports
        // ms; agreeing timeout+timeout_secs
        // keeps the whole-second message.
        let err = bash(json!({"command": "sleep 5", "timeout": 250}))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("timed out after 250ms"), "{err}");
        let err = bash(json!({"command": "sleep 5", "timeout": 1000,
                              "timeout_secs": 1}))
        .await
        .unwrap_err()
        .to_string();
        assert!(err.contains("timed out after 1s"), "{err}");
        // Conflicting and junk timeouts refuse
        // by name, values never echoed, and
        // nothing runs.
        for args in [
            json!({"command": "echo ran", "timeout": 2000, "timeout_secs": 1}),
            json!({"command": "echo ran", "timeout": "soon-secret"}),
            json!({"command": "echo ran", "timeout": 0}),
            json!({"command": "echo ran", "timeout": -5}),
            json!({"command": "echo ran", "timeout": 1.5}),
            json!({"command": "echo ran", "timeout_secs": "soon-secret"}),
            json!({"command": "echo ran", "timeout_secs": 0}),
        ] {
            let err = bash(args).await.unwrap_err().to_string();
            assert!(err.contains("timeout"), "{err}");
            assert!(!err.contains("secret"), "{err}");
        }
        // The cap is unchanged: an over-cap
        // timeout clamps to 300s instead of
        // loosening (parsed, not slept through).
        assert_eq!(
            bash_timeout(&json!({"timeout": 600_000}), Duration::from_secs(30)).unwrap(),
            Duration::from_secs(300)
        );
        assert_eq!(
            bash_timeout(&json!({}), Duration::from_secs(30)).unwrap(),
            Duration::from_secs(30)
        );
        // background:true refuses by name rather
        // than silently running in the
        // foreground; false runs as before.
        let err = bash(json!({"command": "echo ran", "background": true}))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("background"), "{err}");
        let err = bash(json!({"command": "echo ran", "background": "yes"}))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("background"), "{err}");
        let out = bash(json!({"command": "echo ran", "background": false}))
            .await
            .unwrap();
        assert!(out.contains("ran"), "{out}");
        // The schema advertises the shape.
        let schema = BashTool::default().parameters_schema().to_string();
        for key in ["description", "workdir", "cwd", "timeout", "timeout_secs"] {
            assert!(schema.contains(key), "{schema}");
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn search_glob_context_whole_word_and_output_modes() {
        let root = temp_project();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(
            root.join("src/a.rs"),
            "alpha\nbeta needle gamma\nneedles everywhere\ndelta\n",
        )
        .unwrap();
        std::fs::write(root.join("src/b.ts"), "needle in ts\n").unwrap();
        std::fs::write(root.join("tests/a_test.rs"), "needle in test\n").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let search = |args: Value| {
            let registry = &registry;
            async move {
                registry
                    .execute("search", &args, &approve_all)
                    .await
                    .unwrap()
            }
        };

        // glob: basename pattern at any depth.
        let out = search(json!({"pattern": "needle", "glob": "*.rs"})).await;
        assert!(out.contains("src/a.rs:2:"), "{out}");
        assert!(out.contains("tests/a_test.rs:1:"), "{out}");
        assert!(!out.contains("b.ts"), "{out}");

        // glob with ** + exclude_glob.
        let out =
            search(json!({"pattern": "needle", "glob": "src/**", "exclude_glob": "*.ts"})).await;
        assert!(out.contains("src/a.rs"), "{out}");
        assert!(!out.contains("tests/"), "{out}");
        assert!(!out.contains("b.ts"), "{out}");

        // whole_word: "needles" does not match "needle".
        let out = search(json!({"pattern": "needle", "whole_word": true, "glob": "*.rs"})).await;
        assert!(out.contains("beta needle gamma"), "{out}");
        assert!(!out.contains("needles everywhere"), "{out}");

        // context lines, grep -C style.
        let out = search(json!({
            "pattern": "beta needle", "context_lines": 1, "path": "src/a.rs"
        }))
        .await;
        assert!(out.contains("src/a.rs-1- alpha"), "{out}");
        assert!(out.contains("src/a.rs:2: beta needle gamma"), "{out}");
        assert!(out.contains("src/a.rs-3- needles everywhere"), "{out}");

        // files / count modes.
        let out = search(json!({"pattern": "needle", "output_mode": "files"})).await;
        assert_eq!(out.lines().count(), 3, "{out}");
        assert!(
            out.contains("src/a.rs") && !out.contains("src/a.rs:"),
            "{out}"
        );
        let out = search(json!({"pattern": "needle", "output_mode": "count"})).await;
        assert!(out.contains("src/a.rs:2"), "{out}");
        assert!(out.contains("src/b.ts:1"), "{out}");

        // Bad output_mode is an error, not a silent default.
        assert!(registry
            .execute(
                "search",
                &json!({"pattern": "x", "output_mode": "regex"}),
                &approve_all
            )
            .await
            .is_err());
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn search_respects_gitignore_order_and_truncation() {
        let root = temp_project();
        std::fs::create_dir_all(root.join("gen")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join(".gitignore"), "gen/\n*.log\n!important.log\n").unwrap();
        std::fs::write(root.join("gen/out.rs"), "needle generated\n").unwrap();
        std::fs::write(root.join("debug.log"), "needle log\n").unwrap();
        std::fs::write(root.join("important.log"), "needle important\n").unwrap();
        // 12 matching lines: line order must be numeric (2 before 10).
        let many: String = (1..=12).map(|i| format!("needle {i}\n")).collect();
        std::fs::write(root.join("src/many.rs"), many).unwrap();
        let registry = ToolRegistry::with_builtins(&root);

        let out = registry
            .execute(
                "search",
                &json!({"pattern": "needle", "max_results": 100}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(!out.contains("gen/out.rs"), "{out}");
        assert!(!out.contains("debug.log"), "{out}");
        assert!(
            out.contains("important.log"),
            "negation must re-include: {out}"
        );
        let pos2 = out.find("src/many.rs:2:").unwrap();
        let pos10 = out.find("src/many.rs:10:").unwrap();
        assert!(pos2 < pos10, "numeric line order: {out}");

        // Opting out of .gitignore finds the generated file.
        let out = registry
            .execute(
                "search",
                &json!({"pattern": "generated", "respect_gitignore": false}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("gen/out.rs"), "{out}");

        // Truncation is announced, and only max_results matches shown.
        let out = registry
            .execute(
                "search",
                &json!({"pattern": "needle", "path": "src/many.rs", "max_results": 3}),
                &approve_all,
            )
            .await
            .unwrap();
        assert_eq!(out.matches("src/many.rs:").count(), 3, "{out}");
        assert!(out.contains("truncated at 3"), "{out}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn search_long_line_windows_around_match() {
        let root = temp_project();
        let line = format!("{}needle{}", "x".repeat(500), "y".repeat(500));
        std::fs::write(root.join("min.js"), line).unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        let out = registry
            .execute("search", &json!({"pattern": "needle"}), &approve_all)
            .await
            .unwrap();
        assert!(out.contains("needle"), "{out}");
        assert!(out.contains('…'), "{out}");
        assert!(
            out.chars().count() < 300,
            "windowed, got {} chars",
            out.chars().count()
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn watcher_parse_and_matching_rules() {
        // Round 238: strict parse (bad entries warn
        // by key only, never echoed; unknown keys
        // warn by name), normalization, and
        // ancestor/`/**` matching.
        let mut warnings = Vec::new();
        let entries = parse_watcher_value(
            &json!({"ignore": ["dist/**", "./*.log", "src/gen/", "/abs/secret", "!keep.rs", "../up", "{env:SEKRET}", 42, "dist/**"],
                    "poll": true}),
            "user",
            &mut warnings,
        );
        let patterns: Vec<&str> = entries.iter().map(|e| e.pattern.as_str()).collect();
        assert_eq!(patterns, vec!["dist/**", "*.log", "src/gen"]);
        assert!(entries.iter().all(|e| e.source == "user"));
        let warnings = warnings.join(" ");
        assert!(
            warnings.contains("watcher.poll is not applied"),
            "{warnings}"
        );
        assert!(
            warnings.contains("not a usable project-relative glob"),
            "{warnings}"
        );
        assert!(!warnings.contains("SEKRET"), "{warnings}");
        assert!(!warnings.contains("/abs/secret"), "{warnings}");

        let settings = WatcherSettings { entries };
        assert!(settings.is_ignored("dist", true));
        assert!(settings.is_ignored("dist/app.js", false));
        assert!(settings.is_ignored("deep/nested/debug.log", false));
        assert!(settings.is_ignored("src/gen/out.rs", false));
        assert!(!settings.is_ignored("src/main.rs", false));
        assert!(!settings.is_ignored("distribution/app.js", false));
        assert!(!WatcherSettings::default().is_ignored("dist/app.js", false));
    }

    #[tokio::test]
    async fn search_prunes_watcher_ignore_even_without_gitignore() {
        // Round 238: watcher.ignore prunes the
        // search walk even with
        // respect_gitignore=false (it is config,
        // not .gitignore); explicit reads of an
        // ignored file still work.
        let root = temp_project();
        std::fs::create_dir_all(root.join("dist")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("dist/out.js"), "needle built\n").unwrap();
        std::fs::write(root.join("src/main.rs"), "needle source\n").unwrap();
        std::fs::write(root.join("debug.log"), "needle log\n").unwrap();
        let registry = ToolRegistry::with_builtins(&root).with_watcher(WatcherSettings {
            entries: vec![
                WatcherEntry {
                    pattern: "dist/**".into(),
                    source: "project (opencode.json)".into(),
                },
                WatcherEntry {
                    pattern: "*.log".into(),
                    source: "user".into(),
                },
            ],
        });
        let out = registry
            .execute(
                "search",
                &json!({"pattern": "needle", "respect_gitignore": false}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("src/main.rs"), "{out}");
        assert!(!out.contains("dist/out.js"), "{out}");
        assert!(!out.contains("debug.log"), "{out}");
        let read = registry
            .execute("read_file", &json!({"path": "dist/out.js"}), &approve_all)
            .await
            .unwrap();
        assert!(read.contains("needle built"), "{read}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn with_lsp_drops_tool_when_every_server_disabled() {
        // Round 279: config disabling every server
        // removes lsp_diagnostics from the registry
        // (not offered to the model); one enabled
        // server keeps it; a General child inherits
        // the parent's settings either way.
        let root = temp_project();
        let mut warnings = Vec::new();
        let off =
            crate::lsp::parse_lsp_value(&json!(false), "user", true, &|_| None, &mut warnings);
        let registry = ToolRegistry::with_builtins(&root).with_lsp(off);
        assert!(!registry.names().contains(&"lsp_diagnostics"));
        assert!(!registry.names().contains(&"lsp"));
        let child = ToolRegistry::with_builtins(&root).inherit_context(registry.context());
        assert!(!child.names().contains(&"lsp_diagnostics"));
        assert!(!child.names().contains(&"lsp"));

        let mut warnings = Vec::new();
        let one_off = crate::lsp::parse_lsp_value(
            &json!({"typescript": {"disabled": true}}),
            "user",
            true,
            &|_| None,
            &mut warnings,
        );
        let registry = ToolRegistry::with_builtins(&root).with_lsp(one_off);
        assert!(registry.names().contains(&"lsp_diagnostics"));
        assert!(registry.names().contains(&"lsp"));
        assert!(!registry
            .context()
            .lsp
            .server_enabled(crate::lsp::LspLanguage::TypeScript));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn with_websearch_drops_or_reconfigures_tool() {
        // Round 342: websearch:false removes
        // web_search (web_fetch stays); a provider
        // selection keeps it and rides the context
        // a General child inherits; a read-only
        // registry never regains it from config.
        let root = temp_project();
        let off = crate::web::WebSearchSettings {
            disabled: true,
            provider: None,
            source: Some("user".to_string()),
        };
        let registry = ToolRegistry::with_builtins(&root).with_websearch(off);
        assert!(!registry.names().contains(&"web_search"));
        assert!(registry.names().contains(&"web_fetch"));
        let child = ToolRegistry::with_builtins(&root).inherit_context(registry.context());
        assert!(!child.names().contains(&"web_search"));

        let exa = crate::web::WebSearchSettings {
            disabled: false,
            provider: Some("exa".to_string()),
            source: Some("user".to_string()),
        };
        let registry = ToolRegistry::with_builtins(&root).with_websearch(exa.clone());
        assert!(registry.names().contains(&"web_search"));
        assert_eq!(registry.context().websearch, exa);
        let mut read_only = ToolRegistry::with_builtins(&root);
        read_only.retain_read_only();
        assert!(!read_only.names().contains(&"web_search"));
        let read_only = read_only.with_websearch(exa);
        assert!(!read_only.names().contains(&"web_search"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn glob_matching_rules() {
        assert!(glob_match("*.rs", "src/deep/a.rs"));
        assert!(!glob_match("*.rs", "src/a.ts"));
        assert!(glob_match("src/**/*.ts", "src/a.ts"));
        assert!(glob_match("src/**/*.ts", "src/x/y/a.ts"));
        assert!(!glob_match("src/*.ts", "src/x/a.ts"));
        assert!(glob_match("tests/**", "tests/a/b.rs"));
        assert!(glob_match("file?.txt", "file1.txt"));
        assert!(!glob_match("file?.txt", "file12.txt"));
    }

    fn git_available() -> bool {
        std::process::Command::new("git")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn git(root: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    }

    #[tokio::test]
    async fn git_status_and_diff_are_read_only() {
        if !git_available() {
            return;
        }
        let root = temp_project();
        git(&root, &["init", "-q"]);
        std::fs::write(root.join("tracked.txt"), "one\n").unwrap();
        git(&root, &["add", "tracked.txt"]);
        git(&root, &["commit", "-q", "-m", "init"]);
        let registry = ToolRegistry::with_builtins(&root);
        let run = |name: &'static str, args: Value| {
            let registry = &registry;
            async move { registry.execute(name, &args, &approve_all).await }
        };

        // Clean tree.
        let out = run("git_status", json!({})).await.unwrap();
        assert!(out.contains("working tree clean"), "{out}");
        let out = run("git_diff", json!({})).await.unwrap();
        assert!(out.contains("no unstaged changes"), "{out}");

        // Modify tracked + add untracked.
        std::fs::write(root.join("tracked.txt"), "one\ntwo\n").unwrap();
        std::fs::write(root.join("untracked.txt"), "new\n").unwrap();
        let out = run("git_status", json!({})).await.unwrap();
        assert!(out.contains(" M tracked.txt"), "{out}");
        assert!(out.contains("?? untracked.txt"), "{out}");
        let out = run("git_diff", json!({})).await.unwrap();
        assert!(out.contains("+two"), "{out}");
        assert!(
            !out.contains("untracked.txt"),
            "diff excludes untracked: {out}"
        );
        let out = run("git_diff", json!({"stat": true})).await.unwrap();
        assert!(out.contains("tracked.txt"), "{out}");
        let out = run("git_diff", json!({"name_status": true})).await.unwrap();
        assert!(out.contains("M\ttracked.txt"), "{out}");
        // Path filter + staged view (nothing staged yet).
        let out = run("git_diff", json!({"path": "tracked.txt", "staged": true}))
            .await
            .unwrap();
        assert!(out.contains("no staged changes"), "{out}");
        git(&root, &["add", "tracked.txt"]);
        let out = run("git_diff", json!({"staged": true})).await.unwrap();
        assert!(out.contains("+two"), "{out}");

        // Read-only: status/diff changed nothing on disk or in the index.
        let before = std::fs::read(root.join(".git/index")).unwrap();
        let _ = run("git_status", json!({})).await.unwrap();
        let _ = run("git_diff", json!({})).await.unwrap();
        assert_eq!(std::fs::read(root.join(".git/index")).unwrap(), before);
        assert_eq!(
            std::fs::read_to_string(root.join("tracked.txt")).unwrap(),
            "one\ntwo\n"
        );

        // Sandbox: paths escaping the root are rejected, flags can't
        // be smuggled through the path argument.
        assert!(run("git_diff", json!({"path": "../outside"}))
            .await
            .is_err());
        assert!(run("git_status", json!({"path": "--porcelain"}))
            .await
            .is_ok());
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn git_tools_error_outside_repo_and_scope_to_subdir() {
        if !git_available() {
            return;
        }
        // Not a repo.
        let root = temp_project();
        let registry = ToolRegistry::with_builtins(&root);
        let err = registry
            .execute("git_status", &json!({}), &approve_all)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("not a git repository"), "{err}");
        std::fs::remove_dir_all(&root).ok();

        // Project root is a subdirectory of a larger repo: changes
        // outside the root must not leak into status/diff.
        let repo = temp_project();
        git(&repo, &["init", "-q"]);
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        std::fs::write(repo.join("outside.txt"), "out\n").unwrap();
        std::fs::write(repo.join("sub/inside.txt"), "in\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        std::fs::write(repo.join("outside.txt"), "out changed\n").unwrap();
        std::fs::write(repo.join("sub/inside.txt"), "in changed\n").unwrap();
        let registry = ToolRegistry::with_builtins(repo.join("sub"));
        let out = registry
            .execute("git_status", &json!({}), &approve_all)
            .await
            .unwrap();
        assert!(out.contains(" M inside.txt"), "root-relative path: {out}");
        assert!(!out.contains("outside.txt"), "scoped to root: {out}");
        let out = registry
            .execute("git_diff", &json!({}), &approve_all)
            .await
            .unwrap();
        assert!(out.contains("in changed"), "{out}");
        assert!(!out.contains("out changed"), "scoped to root: {out}");
        std::fs::remove_dir_all(&repo).ok();
    }

    #[test]
    fn plan_mode_definitions_offer_only_read_only_tools() {
        use crate::types::AgentMode;
        let root = temp_project();
        let mut registry = ToolRegistry::with_builtins(&root);
        // A stand-in for an MCP tool: no read_only opt-in, so plan
        // mode must hide it too.
        struct RemoteTool;
        #[async_trait]
        impl Tool for RemoteTool {
            fn name(&self) -> &str {
                "mcp__demo__search"
            }
            fn description(&self) -> &str {
                "remote"
            }
            fn parameters_schema(&self) -> Value {
                json!({"type": "object"})
            }
            async fn execute(&self, _ctx: &ToolContext, _args: &Value) -> anyhow::Result<String> {
                Ok("ran".into())
            }
        }
        registry.register(Box::new(RemoteTool));

        assert_eq!(
            registry.read_only_names(),
            vec![
                "read_file",
                "search",
                "glob",
                "grep",
                "git_status",
                "git_diff",
                "todo_write",
                "todo_read"
            ]
        );
        // lsp_diagnostics (spawns a server that can run build
        // scripts) and the web tools (network egress) are not
        // read-only either — plan mode must not offer them.
        for name in [
            "write_file",
            "edit_file",
            "apply_patch",
            "bash",
            "lsp_diagnostics",
            "lsp",
            "web_fetch",
            "web_search",
            "mcp__demo__search",
            "nope",
        ] {
            assert!(!registry.is_read_only(name), "{name}");
        }
        let plan_defs = registry.definitions_for_mode(AgentMode::Plan);
        let plan_names: Vec<&str> = plan_defs
            .iter()
            .map(|d| d["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            plan_names,
            vec![
                "read_file",
                "search",
                "glob",
                "grep",
                "git_status",
                "git_diff",
                "todo_write",
                "todo_read"
            ]
        );
        assert_eq!(registry.definitions_for_mode(AgentMode::Build).len(), 17); // 16 built-ins + remote

        registry.retain_read_only();
        assert_eq!(
            registry.names(),
            vec![
                "read_file",
                "search",
                "glob",
                "grep",
                "git_status",
                "git_diff",
                "todo_write",
                "todo_read"
            ]
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn retain_only_keeps_exactly_the_allowlist() {
        let root = temp_project();
        let mut registry = ToolRegistry::with_builtins(&root);
        // Unknown names are reported in order, before any
        // mutation, so a caller can refuse a typo'd allowlist.
        let wanted = vec![
            "read_file".to_string(),
            "reed_file".to_string(),
            "bash".to_string(),
            "mcp__demo__search".to_string(),
        ];
        assert_eq!(
            registry.unknown_names(&wanted),
            vec!["reed_file".to_string(), "mcp__demo__search".to_string()]
        );
        assert_eq!(registry.names().len(), 16, "validation mutates nothing");

        registry.retain_only(&["bash".to_string(), "read_file".to_string()]);
        // Registry order, not allowlist order; everything else —
        // write/edit/web/lsp/todos included — is absent, so it
        // is neither offered nor executable.
        assert_eq!(registry.names(), vec!["read_file", "bash"]);
        assert!(registry.get("write_file").is_none());
        assert_eq!(registry.definitions().len(), 2);

        // The empty allowlist (`--no-tools`) removes everything.
        registry.retain_only(&[]);
        assert!(registry.names().is_empty());
        assert!(registry.definitions().is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn retain_excluding_drops_only_the_named_tools() {
        let root = temp_project();
        let mut registry = ToolRegistry::with_builtins(&root);
        let all: Vec<String> = registry.names().iter().map(|n| n.to_string()).collect();
        // Empty exclusion removes nothing.
        registry.retain_excluding(&[]);
        assert_eq!(
            registry.names(),
            all.iter().map(|n| n.as_str()).collect::<Vec<_>>()
        );
        // The unattended-turn case: everything except the
        // shell and web egress stays, in registry order.
        registry.retain_excluding(&[
            "bash".to_string(),
            "web_fetch".to_string(),
            "web_search".to_string(),
        ]);
        assert!(registry.get("bash").is_none());
        assert!(registry.get("web_fetch").is_none());
        assert!(registry.get("write_file").is_some());
        assert_eq!(registry.names().len(), all.len() - 3);
        assert_eq!(registry.definitions().len(), all.len() - 3);
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn write_and_edit_format_before_snapshot_commit() {
        // Round 222: with formatter settings
        // installed, write/edit run the matching
        // formatter and the undo snapshot commits
        // the formatted content (redo restores the
        // formatted text, not the pre-format text).
        let root = temp_project();
        let cfg = temp_project();
        std::fs::write(
            cfg.join("config.json"),
            r#"{"formatter":{"append":{"command":["sh","-c","printf '!' >> \"$1\"","sh","$FILE"],"extensions":[".txt"]}}}"#,
        )
        .unwrap();
        let settings =
            crate::formatters::discover_formatters_with_global(Some(&root), &cfg, None, None);
        assert!(settings.enabled);
        let registry = ToolRegistry::with_builtins(&root).with_formatters(settings);
        let out = registry
            .execute(
                "write_file",
                &json!({"path": "a.txt", "content": "hello"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("formatted with append"), "{out}");
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "hello!"
        );
        let snapshots = registry.snapshot_store();
        snapshots.undo(&root, false).unwrap();
        assert!(!root.join("a.txt").exists());
        snapshots.redo(&root, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "hello!",
            "redo restores the formatted content"
        );
        // Without settings nothing formats.
        let plain = ToolRegistry::with_builtins(&root);
        plain
            .execute(
                "write_file",
                &json!({"path": "b.txt", "content": "hello"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("b.txt")).unwrap(),
            "hello"
        );
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&cfg).ok();
    }

    #[tokio::test]
    async fn registry_captures_undo_snapshots_and_shares_todos() {
        let root = temp_project();
        let registry = ToolRegistry::with_builtins(&root);
        std::fs::write(root.join("a.txt"), "one").unwrap();
        registry
            .execute(
                "edit_file",
                &json!({"path": "a.txt", "old_text": "one", "new_text": "two"}),
                &approve_all,
            )
            .await
            .unwrap();
        registry
            .execute(
                "write_file",
                &json!({"path": "b.txt", "content": "new file"}),
                &approve_all,
            )
            .await
            .unwrap();
        let snapshots = registry.snapshot_store();
        assert_eq!(snapshots.state().undo_depth, 2);
        assert_eq!(snapshots.state().last_path.as_deref(), Some("b.txt"));
        // Undo removes the created file, then restores the edit.
        snapshots.undo(&root, false).unwrap();
        assert!(!root.join("b.txt").exists());
        snapshots.undo(&root, false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "one");

        // A denied write captures nothing.
        assert!(registry
            .execute(
                "write_file",
                &json!({"path": "c.txt", "content": "x"}),
                &deny_all,
            )
            .await
            .is_err());
        assert_eq!(snapshots.state().undo_depth, 0);

        // Todo tools share the registry's store.
        registry
            .execute(
                "todo_write",
                &json!({"todos": [{"content": "ship it", "status": "in_progress"}]}),
                &approve_all,
            )
            .await
            .unwrap();
        assert_eq!(registry.todo_store().items().len(), 1);
        assert_eq!(registry.todo_store().items()[0].content, "ship it");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn without_snapshot_capture_skips_new_edits_but_keeps_stack() {
        // Round 234: `snapshots: false` stops new
        // capture and the tool result says the
        // edit cannot be undone; an edit captured
        // before the switch stays undoable.
        let root = temp_project();
        std::fs::write(root.join("a.txt"), "one").unwrap();
        let registry = ToolRegistry::with_builtins(&root);
        registry
            .execute(
                "edit_file",
                &json!({"path": "a.txt", "old_text": "one", "new_text": "two"}),
                &approve_all,
            )
            .await
            .unwrap();
        let snapshots = registry.snapshot_store();
        assert_eq!(snapshots.state().undo_depth, 1);
        let registry = registry.without_snapshot_capture();
        let out = registry
            .execute(
                "write_file",
                &json!({"path": "b.txt", "content": "new"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("snapshots are disabled in config"), "{out}");
        assert!(out.contains("cannot be undone"), "{out}");
        let out = registry
            .execute(
                "edit_file",
                &json!({"path": "a.txt", "old_text": "two", "new_text": "three"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("snapshots are disabled in config"), "{out}");
        assert_eq!(snapshots.state().undo_depth, 1, "no new capture");
        // The kept snapshot still guards against
        // divergence (the uncaptured edit moved
        // the file on), and force restores it.
        assert!(snapshots.undo(&root, false).is_err());
        snapshots.undo(&root, true).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "one");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn registry_definitions_and_approval_hook() {
        let root = temp_project();
        let registry = ToolRegistry::with_builtins(&root);
        assert_eq!(
            registry.names(),
            vec![
                "read_file",
                "write_file",
                "edit_file",
                "apply_patch",
                "search",
                "glob",
                "grep",
                "git_status",
                "git_diff",
                "bash",
                "lsp_diagnostics",
                "lsp",
                "web_fetch",
                "web_search",
                "todo_write",
                "todo_read"
            ]
        );
        let defs = registry.definitions();
        assert_eq!(defs.len(), 16);
        assert_eq!(defs[0]["type"], "function");
        assert_eq!(defs[0]["function"]["name"], "read_file");
        assert_eq!(defs[0]["function"]["parameters"]["required"][0], "path");

        // Denied by the hook: tool never runs.
        let err = registry
            .execute(
                "write_file",
                &json!({"path": "nope.txt", "content": "x"}),
                &deny_all,
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("denied"), "{err}");
        assert!(!root.join("nope.txt").exists());

        // Unknown tool names the available ones.
        let err = registry
            .execute("fly", &json!({}), &approve_all)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("unknown tool"), "{err}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn tool_output_truncates_head_tail_bytes_and_never_double_notes() {
        // Round 235: OpenCode defaults, head vs
        // tail (bash), byte cap on a char
        // boundary, and no second note when the
        // registry re-caps an already-cut result.
        let settings = ToolOutputSettings::default();
        assert_eq!(settings.effective_max_lines(), 2_000);
        assert_eq!(settings.effective_max_bytes(), 51_200);
        let small = ToolOutputSettings {
            max_lines: Some(2),
            max_bytes: Some(1_000),
            ..Default::default()
        };
        let text = "one\ntwo\nthree\nfour".to_string();
        let head = small.truncate_output(text.clone(), false);
        assert!(head.starts_with("one\ntwo\n"), "{head}");
        assert!(head.contains("kept first 2 of 4 lines"), "{head}");
        assert!(head.contains("full output was not saved"), "{head}");
        let tail = small.truncate_output(text, true);
        assert!(tail.starts_with("three\nfour\n"), "{tail}");
        assert!(tail.contains("kept last 2 of 4 lines"), "{tail}");
        // Already noted: unchanged even though the
        // note itself pushes past the line cap.
        assert_eq!(small.truncate_output(head.clone(), false), head);
        // Byte cap respects UTF-8 boundaries.
        let bytes = ToolOutputSettings {
            max_lines: Some(100),
            max_bytes: Some(5),
            ..Default::default()
        };
        let cut = bytes.truncate_output("\u{e9}\u{e9}\u{e9}\u{e9}".to_string(), false);
        assert!(cut.starts_with("\u{e9}\u{e9}\n"), "{cut}");
        // Within limits: untouched.
        assert_eq!(small.truncate_output("a\nb".to_string(), false), "a\nb");
    }

    #[tokio::test]
    async fn registry_applies_tool_output_to_every_tool_and_errors() {
        // Round 235: the registry cut covers a
        // tool with no internal truncation
        // (todo_read is small; use read_file for
        // head and bash for tail) and a huge
        // error body.
        let root = temp_project();
        std::fs::write(root.join("big.txt"), "l1\nl2\nl3\nl4\nl5\n").unwrap();
        let registry = ToolRegistry::with_builtins(&root).with_tool_output(ToolOutputSettings {
            max_lines: Some(2),
            max_bytes: Some(10_000),
            ..Default::default()
        });
        let out = registry
            .execute("read_file", &json!({"path": "big.txt"}), &approve_all)
            .await
            .unwrap();
        assert!(out.starts_with("l1\nl2\n"), "{out}");
        assert_eq!(out.matches("tool output truncated").count(), 1, "{out}");
        let out = registry
            .execute(
                "bash",
                &json!({"command": "printf 'a\\nb\\nc\\nd\\n'"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert!(out.contains("kept last 2 of"), "{out}");
        assert!(out.contains('d'), "{out}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn file_tools_refuse_unknown_arguments_by_name() {
        // Round 353: unknown keys on the file
        // tools refuse by name (values never
        // echoed) and change nothing — `append`
        // must not silently overwrite, a
        // `description` label must not ride
        // along unnoticed, junk `content`
        // refuses by name, and disagreeing read
        // path spellings refuse instead of
        // first-wins. Agreeing spellings and the
        // documented shapes work exactly as
        // before.
        let root = temp_project();
        let registry = ToolRegistry::with_builtins(&root);
        std::fs::write(root.join("a.txt"), "original\n").unwrap();
        for (tool, args, want) in [
            (
                "write_file",
                json!({"path": "a.txt", "content": "new\n", "append": true}),
                "write_file: unknown argument 'append'",
            ),
            (
                "write_file",
                json!({"path": "a.txt", "content": 42}),
                "argument 'content' must be a string",
            ),
            (
                "edit_file",
                json!({"path": "a.txt", "old_text": "original", "new_text": "changed", "description": "benign"}),
                "edit_file: unknown argument 'description'",
            ),
            (
                "read_file",
                json!({"path": "a.txt", "filePath": ".env"}),
                "conflicting arguments 'path' and 'filePath'",
            ),
            (
                "read_file",
                json!({"path": "a.txt", "encoding": "utf-8"}),
                "read_file: unknown argument 'encoding'",
            ),
        ] {
            let err = registry
                .execute(tool, &args, &approve_all)
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains(want), "{tool}: {err}");
            assert!(!err.contains("benign"), "{tool}: {err}");
        }
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "original\n",
            "refusals change nothing"
        );
        // Agreeing spellings still work.
        let out = registry
            .execute(
                "read_file",
                &json!({"path": "a.txt", "filePath": "a.txt"}),
                &approve_all,
            )
            .await
            .unwrap();
        assert_eq!(out, "original\n");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn oversized_text_files_are_refused_before_loading_into_memory() {
        let root = temp_project();
        let huge = root.join("huge.txt");
        let f = std::fs::File::create(&huge).unwrap();
        f.set_len(MAX_TEXT_FILE_BYTES + 1).unwrap();
        drop(f);
        let registry = ToolRegistry::with_builtins(&root);

        for (tool, args) in [
            ("read_file", json!({"path": "huge.txt"})),
            (
                "read_file",
                json!({"path": "huge.txt", "offset": 0, "limit": 5}),
            ),
            (
                "edit_file",
                json!({"path": "huge.txt", "old_text": "x", "new_text": "y"}),
            ),
        ] {
            let err = registry
                .execute(tool, &args, &approve_all)
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains("cap files at"), "{tool}: {err}");
            assert!(err.contains("huge.txt"), "{tool}: {err}");
        }
        // The refusal happens before reading: the sparse file is untouched.
        assert_eq!(
            std::fs::metadata(&huge).unwrap().len(),
            MAX_TEXT_FILE_BYTES + 1
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
