//! Hooks: user/project shell commands that run at fixed points
//! in a turn — format after an edit, lint before a commit-shaped
//! `bash`, block writes to generated files, inject context at
//! turn start.
//!
//! Configuration is JSON, in two places:
//!
//! - **User**: `<config_dir>/hooks.json` — always enabled. You
//!   wrote it, outside any checkout.
//! - **Project**: `<root>/.boc/hooks.json` — **disabled by
//!   default**. A hook is arbitrary shell code, and a cloned
//!   repository must not get code execution just because you
//!   opened it and sent a message. Project hooks run only after
//!   you explicitly enable them (Settings → Project context →
//!   "Enable project hooks", persisted as `enable_project_hooks`
//!   in `config.json`, or `BOC_ENABLE_PROJECT_HOOKS=1`). Disabled
//!   project hooks are still listed — with the reason — so you
//!   can read exactly what would run before enabling anything.
//!
//! Shape (Claude-Code-style, plus a flat shorthand):
//!
//! ```json
//! {
//!   "hooks": {
//!     "PreToolUse": [
//!       { "matcher": "write_file|edit_file",
//!         "hooks": [{ "type": "command", "command": "./scripts/guard.sh", "timeout": 10 }] }
//!     ],
//!     "PostToolUse": [
//!       { "matcher": "edit_file", "command": "cargo fmt" }
//!     ],
//!     "UserPromptSubmit": [{ "command": "git status --short" }],
//!     "Stop": [{ "command": "notify-send done" }]
//!   }
//! }
//! ```
//!
//! Events: `turn_start` (aliases `UserPromptSubmit`), `pre_tool_use`
//! (`PreToolUse`), `post_tool_use` (`PostToolUse`,
//! `PostToolUseFailure`), `turn_end` (`Stop`). There is no
//! session-start event: the agent loop is per-turn, so a
//! `SessionStart` hook would either lie or run every turn — it is
//! reported as unsupported instead of being silently mapped.
//! Only `type: "command"` hooks exist; `prompt`/`agent`/`http`
//! hook types are reported as unsupported, not faked.
//!
//! `matcher` applies to tool events: empty/`*` matches every
//! tool, `a|b` matches either name, and `*` inside a name is a
//! glob (`mcp__github__*`). It is deliberately not a regex.
//!
//! Execution contract:
//!
//! - The command runs via `sh -c` (`cmd /C` on Windows) with the
//!   project root as cwd, a per-hook timeout (default
//!   [`DEFAULT_TIMEOUT_SECS`]s, max [`MAX_TIMEOUT_SECS`]s), and a
//!   JSON payload on stdin: `hook_event_name`, `event`,
//!   `tool_name`, `tool_input`, `tool_output`/`is_error` (post),
//!   `cwd`, `session_id`, `mode`, `agent` (`parent`/`subagent`).
//!   `BOC_HOOK_EVENT`, `BOC_PROJECT_ROOT`, `CLAUDE_PROJECT_DIR`
//!   (compat) and `BOC_TOOL_NAME` are set in the environment.
//! - **Block**: exit code 2, or stdout JSON
//!   `{"decision":"block","reason":"…"}` /
//!   `{"hookSpecificOutput":{"permissionDecision":"deny",…}}` /
//!   `{"continue":false,"stopReason":"…"}`. A blocked
//!   `pre_tool_use` means the tool does not run (the reason is
//!   fed back to the model); a blocked `turn_start` stops the
//!   turn before any model call. `post_tool_use`/`turn_end`
//!   cannot undo anything — a block there is feedback appended
//!   to the tool result / reported, nothing more.
//! - **Context**: plain stdout (or JSON `additionalContext`) on
//!   `turn_start` is appended to the system prompt for that
//!   turn; on tool events it is appended to the tool result,
//!   labelled as hook output. Output is capped.
//! - Any other non-zero exit, a timeout, or a spawn failure is a
//!   non-blocking error: reported (UI note + CLI stderr), the
//!   turn continues. Hooks never bypass the permission gate — a
//!   hook saying "allow" does not approve a tool call the gate
//!   would ask about, and plan mode refuses mutating tools
//!   before hooks are even consulted. A hook also cannot make a
//!   denied call run.
//! - Matching hooks run sequentially in config order (user file
//!   first, then project), stopping at the first block. Tool
//!   hooks also fire for subagent tool calls (payload `agent:
//!   "subagent"`), so a guard cannot be bypassed by delegating;
//!   turn hooks fire only for the top-level turn.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Default per-hook timeout, seconds.
pub const DEFAULT_TIMEOUT_SECS: u64 = 10;
/// Hard cap on a hook's configured timeout, seconds.
pub const MAX_TIMEOUT_SECS: u64 = 120;
/// Cap on hook stdout/stderr kept, in chars each.
pub const MAX_HOOK_OUTPUT_CHARS: usize = 8_000;
/// Env var that overrides the persisted project-hooks opt-in.
pub const ENABLE_PROJECT_HOOKS_ENV: &str = "BOC_ENABLE_PROJECT_HOOKS";

/// When a hook runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookEvent {
    TurnStart,
    PreToolUse,
    PostToolUse,
    TurnEnd,
}

impl HookEvent {
    pub fn as_str(self) -> &'static str {
        match self {
            HookEvent::TurnStart => "turn_start",
            HookEvent::PreToolUse => "pre_tool_use",
            HookEvent::PostToolUse => "post_tool_use",
            HookEvent::TurnEnd => "turn_end",
        }
    }

    /// Claude-Code-style name, sent as `hook_event_name`.
    pub fn claude_name(self) -> &'static str {
        match self {
            HookEvent::TurnStart => "UserPromptSubmit",
            HookEvent::PreToolUse => "PreToolUse",
            HookEvent::PostToolUse => "PostToolUse",
            HookEvent::TurnEnd => "Stop",
        }
    }

    pub fn is_tool_event(self) -> bool {
        matches!(self, HookEvent::PreToolUse | HookEvent::PostToolUse)
    }

    /// Parse an event name from config (ours or Claude-style,
    /// case/underscore-insensitive). `None` = unsupported event.
    pub fn parse(name: &str) -> Option<Self> {
        let key: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        match key.as_str() {
            "turnstart" | "userpromptsubmit" => Some(HookEvent::TurnStart),
            "pretooluse" => Some(HookEvent::PreToolUse),
            "posttooluse" | "posttoolusefailure" => Some(HookEvent::PostToolUse),
            "turnend" | "stop" => Some(HookEvent::TurnEnd),
            _ => None,
        }
    }
}

/// Where a hook was configured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookSource {
    User,
    Project,
}

impl HookSource {
    pub fn label(self) -> &'static str {
        match self {
            HookSource::User => "user",
            HookSource::Project => "project",
        }
    }
}

/// One configured hook command.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hook {
    pub event: HookEvent,
    /// Tool-name matcher (tool events only); `None` = every tool.
    pub matcher: Option<String>,
    pub command: String,
    pub timeout_secs: u64,
    pub source: HookSource,
    pub source_path: String,
    /// False only for project hooks before the explicit opt-in.
    pub enabled: bool,
    pub disabled_reason: Option<String>,
}

impl Hook {
    pub fn matches_tool(&self, tool_name: &str) -> bool {
        match &self.matcher {
            None => true,
            Some(matcher) => matcher
                .split('|')
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .any(|pattern| glob_match(pattern, tool_name)),
        }
    }
}

/// `*`-glob match (the only wildcard): `mcp__*`, `*_file`, `a*b`.
fn glob_match(pattern: &str, text: &str) -> bool {
    if pattern == "*" || pattern.is_empty() {
        return true;
    }
    // Iterative glob with backtracking on the last '*'.
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut star_ti) = (usize::MAX, 0usize);
    while ti < t.len() {
        if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = pi;
            star_ti = ti;
            pi += 1;
        } else if star != usize::MAX {
            pi = star + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// A config problem: a file or entry that was skipped.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HookLoadError {
    pub path: String,
    pub message: String,
}

/// Everything discovery found (enabled and disabled hooks).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct HookCatalog {
    pub hooks: Vec<Hook>,
    pub errors: Vec<HookLoadError>,
    /// Non-fatal notes (e.g. a matcher on a turn event).
    pub warnings: Vec<String>,
    pub project_hooks_enabled: bool,
}

impl HookCatalog {
    pub fn enabled_count(&self) -> usize {
        self.hooks.iter().filter(|h| h.enabled).count()
    }

    pub fn disabled_count(&self) -> usize {
        self.hooks.iter().filter(|h| !h.enabled).count()
    }

    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty()
    }
}

/// Resolve the project-hooks opt-in: the env var, when set to a
/// recognizable boolean, overrides the persisted config value.
pub fn project_hooks_enabled(config_value: bool, env_value: Option<&str>) -> bool {
    match env_value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "true" | "yes" | "on") => true,
        Some("0" | "false" | "no" | "off") => false,
        _ => config_value,
    }
}

/// Discover hooks from the user config dir and (listed, enabled
/// only when `project_enabled`) the project's `.boc/hooks.json`.
/// Missing files are normal, never an error.
pub fn discover_hooks(
    project_root: Option<&Path>,
    config_dir: &Path,
    project_enabled: bool,
) -> HookCatalog {
    let mut catalog = HookCatalog {
        project_hooks_enabled: project_enabled,
        ..Default::default()
    };
    load_hooks_file(
        &config_dir.join("hooks.json"),
        HookSource::User,
        true,
        &mut catalog,
    );
    if let Some(root) = project_root {
        load_hooks_file(
            &root.join(".boc").join("hooks.json"),
            HookSource::Project,
            project_enabled,
            &mut catalog,
        );
    }
    catalog
}

fn load_hooks_file(path: &Path, source: HookSource, enabled: bool, catalog: &mut HookCatalog) {
    let display = path.display().to_string();
    let Ok(meta) = path.symlink_metadata() else {
        return; // missing is normal
    };
    if meta.file_type().is_symlink() && source == HookSource::Project {
        catalog.errors.push(HookLoadError {
            path: display,
            message: "skipped: symlinked project hooks file is not loaded".to_string(),
        });
        return;
    }
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            catalog.errors.push(HookLoadError {
                path: display,
                message: format!("could not read: {err}"),
            });
            return;
        }
    };
    if text.trim().is_empty() {
        return;
    }
    let root: Value = match serde_json::from_str(&text) {
        Ok(root) => root,
        Err(err) => {
            catalog.errors.push(HookLoadError {
                path: display,
                message: format!("invalid JSON: {err}"),
            });
            return;
        }
    };
    let before = catalog.hooks.len();
    parse_hooks_value(&root, source, &display, enabled, catalog);
    // Canonical lifecycle order within one file (JSON object key
    // order is not meaningful): turn_start, pre, post, turn_end.
    // Stable, so config order within an event is preserved, and
    // the user file still precedes the project file overall.
    catalog.hooks[before..].sort_by_key(|h| match h.event {
        HookEvent::TurnStart => 0,
        HookEvent::PreToolUse => 1,
        HookEvent::PostToolUse => 2,
        HookEvent::TurnEnd => 3,
    });
}

/// Parse the hooks shapes documented at the top of this module.
fn parse_hooks_value(
    root: &Value,
    source: HookSource,
    source_path: &str,
    enabled: bool,
    catalog: &mut HookCatalog,
) {
    let hooks_node = root.get("hooks").unwrap_or(root);
    match hooks_node {
        Value::Object(events) => {
            // Sorted event names for deterministic order.
            let mut names: Vec<&String> = events.keys().collect();
            names.sort();
            for name in names {
                let Some(event) = HookEvent::parse(name) else {
                    catalog.errors.push(HookLoadError {
                        path: source_path.to_string(),
                        message: format!(
                            "unsupported hook event {name:?} (supported: turn_start/UserPromptSubmit, pre_tool_use/PreToolUse, post_tool_use/PostToolUse, turn_end/Stop; there is no SessionStart — the loop is per-turn)"
                        ),
                    });
                    continue;
                };
                parse_event_entries(&events[name], event, source, source_path, enabled, catalog);
            }
        }
        Value::Array(entries) => {
            // Flat list form: [{"event": "pre_tool_use", ...}].
            for entry in entries {
                let Some(event_name) = entry.get("event").and_then(Value::as_str) else {
                    catalog.errors.push(HookLoadError {
                        path: source_path.to_string(),
                        message: "hook entry without an \"event\" name; skipped".to_string(),
                    });
                    continue;
                };
                let Some(event) = HookEvent::parse(event_name) else {
                    catalog.errors.push(HookLoadError {
                        path: source_path.to_string(),
                        message: format!("unsupported hook event {event_name:?}; skipped"),
                    });
                    continue;
                };
                parse_event_entries(
                    &Value::Array(vec![entry.clone()]),
                    event,
                    source,
                    source_path,
                    enabled,
                    catalog,
                );
            }
        }
        _ => {
            catalog.errors.push(HookLoadError {
                path: source_path.to_string(),
                message: "hooks config must be an object mapping event names to hook lists"
                    .to_string(),
            });
        }
    }
}

fn parse_event_entries(
    node: &Value,
    event: HookEvent,
    source: HookSource,
    source_path: &str,
    enabled: bool,
    catalog: &mut HookCatalog,
) {
    let entries: Vec<&Value> = match node {
        Value::Array(items) => items.iter().collect(),
        single => vec![single],
    };
    for entry in entries {
        let matcher = entry
            .get("matcher")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|m| !m.is_empty() && *m != "*")
            .map(str::to_string);
        if matcher.is_some() && !event.is_tool_event() {
            catalog.warnings.push(format!(
                "{source_path}: matcher on {} is ignored (matchers apply to tool events only)",
                event.as_str()
            ));
        }
        // Nested Claude form {"matcher": …, "hooks": [{…}]}, or the
        // flat form where the entry itself carries the command.
        let commands: Vec<&Value> = match entry.get("hooks") {
            Some(Value::Array(items)) => items.iter().collect(),
            _ => vec![entry],
        };
        for command_node in commands {
            let hook_type = command_node
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("command");
            if hook_type != "command" {
                catalog.errors.push(HookLoadError {
                    path: source_path.to_string(),
                    message: format!(
                        "unsupported hook type {hook_type:?} for {} (only \"command\" hooks exist here); skipped",
                        event.as_str()
                    ),
                });
                continue;
            }
            let Some(command) = command_node
                .get("command")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| !c.is_empty())
            else {
                catalog.errors.push(HookLoadError {
                    path: source_path.to_string(),
                    message: format!(
                        "{} hook entry without a \"command\"; skipped",
                        event.as_str()
                    ),
                });
                continue;
            };
            let timeout_secs = command_node
                .get("timeout")
                .and_then(Value::as_u64)
                .unwrap_or(DEFAULT_TIMEOUT_SECS)
                .clamp(1, MAX_TIMEOUT_SECS);
            catalog.hooks.push(Hook {
                event,
                matcher: matcher.clone(),
                command: command.to_string(),
                timeout_secs,
                source,
                source_path: source_path.to_string(),
                enabled,
                disabled_reason: (!enabled).then(|| {
                    "project hooks are disabled until you enable them (Settings → Project context, or BOC_ENABLE_PROJECT_HOOKS=1)"
                        .to_string()
                }),
            });
        }
    }
}

/// Context handed to hooks (and serialized into their stdin).
#[derive(Debug, Clone, Default)]
pub struct HookContext {
    pub session_id: Option<String>,
    /// `"plan"` / `"build"` for the running turn.
    pub mode: Option<String>,
    /// `"parent"` or `"subagent"`.
    pub agent: String,
    /// The user's prompt (turn_start only; truncated in payload).
    pub prompt: Option<String>,
}

/// How one hook execution ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookStatus {
    Ok,
    Blocked,
    Error,
    Timeout,
}

/// One hook execution, for UI/CLI reporting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HookExecution {
    pub event: HookEvent,
    pub tool_name: Option<String>,
    pub command: String,
    pub source: HookSource,
    pub status: HookStatus,
    /// Block reason / error detail / short note. May be empty.
    pub message: String,
}

/// Aggregate result of running every matching hook for an event.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HookOutcome {
    /// Set when a hook blocked (reason for the model/user).
    pub blocked: Option<String>,
    /// Context strings hooks contributed (stdout/additionalContext).
    pub context: Vec<String>,
    pub executions: Vec<HookExecution>,
}

impl HookOutcome {
    /// Context rendered for appending to a tool result / prompt.
    pub fn render_context(&self) -> Option<String> {
        if self.context.is_empty() {
            return None;
        }
        Some(self.context.join("\n"))
    }
}

/// The enabled hooks for one project, ready to run. Cheap to
/// clone into subagents (shared hook list).
#[derive(Debug, Clone)]
pub struct HookSet {
    hooks: std::sync::Arc<Vec<Hook>>,
    project_root: PathBuf,
    context: HookContext,
}

impl HookSet {
    /// Enabled hooks from a catalog, bound to a project root.
    pub fn from_catalog(catalog: &HookCatalog, project_root: impl Into<PathBuf>) -> Self {
        Self {
            hooks: std::sync::Arc::new(
                catalog
                    .hooks
                    .iter()
                    .filter(|h| h.enabled)
                    .cloned()
                    .collect(),
            ),
            project_root: project_root.into(),
            context: HookContext {
                agent: "parent".to_string(),
                ..Default::default()
            },
        }
    }

    pub fn with_context(mut self, context: HookContext) -> Self {
        self.context = context;
        self
    }

    /// Same hooks, re-labelled for a subagent's tool calls.
    pub fn for_subagent(&self) -> Self {
        let mut set = self.clone();
        set.context.agent = "subagent".to_string();
        set
    }

    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty()
    }

    pub fn has_event(&self, event: HookEvent) -> bool {
        self.hooks.iter().any(|h| h.event == event)
    }

    /// Run the turn_start hooks. `prompt` is the user's message
    /// as typed (truncated in the payload).
    pub async fn run_turn_start(&self, prompt: &str) -> HookOutcome {
        let payload = json!({
            "hook_event_name": HookEvent::TurnStart.claude_name(),
            "event": HookEvent::TurnStart.as_str(),
            "cwd": self.project_root.display().to_string(),
            "session_id": self.context.session_id,
            "mode": self.context.mode,
            "agent": self.context.agent,
            "prompt": truncate_chars(prompt, 4_000),
        });
        self.run(HookEvent::TurnStart, None, payload).await
    }

    /// Run the turn_end hooks. Observe-only: a block is reported
    /// in the outcome but cannot un-send the finished turn.
    pub async fn run_turn_end(&self, error: Option<&str>) -> HookOutcome {
        let payload = json!({
            "hook_event_name": HookEvent::TurnEnd.claude_name(),
            "event": HookEvent::TurnEnd.as_str(),
            "cwd": self.project_root.display().to_string(),
            "session_id": self.context.session_id,
            "mode": self.context.mode,
            "agent": self.context.agent,
            "error": error,
        });
        self.run(HookEvent::TurnEnd, None, payload).await
    }

    /// Run pre_tool_use hooks for one proposed call. A block in
    /// the outcome means: do not execute the tool.
    pub async fn run_pre_tool(&self, tool_name: &str, tool_input: &Value) -> HookOutcome {
        let payload = json!({
            "hook_event_name": HookEvent::PreToolUse.claude_name(),
            "event": HookEvent::PreToolUse.as_str(),
            "tool_name": tool_name,
            "tool_input": tool_input,
            "cwd": self.project_root.display().to_string(),
            "session_id": self.context.session_id,
            "mode": self.context.mode,
            "agent": self.context.agent,
        });
        self.run(HookEvent::PreToolUse, Some(tool_name), payload)
            .await
    }

    /// Run post_tool_use hooks after a call executed (success or
    /// failure — `is_error` says which). Context/block feedback
    /// is appended to the tool result by the caller.
    pub async fn run_post_tool(
        &self,
        tool_name: &str,
        tool_input: &Value,
        tool_output: &str,
        is_error: bool,
    ) -> HookOutcome {
        let payload = json!({
            "hook_event_name": HookEvent::PostToolUse.claude_name(),
            "event": HookEvent::PostToolUse.as_str(),
            "tool_name": tool_name,
            "tool_input": tool_input,
            "tool_output": truncate_chars(tool_output, 4_000),
            "is_error": is_error,
            "cwd": self.project_root.display().to_string(),
            "session_id": self.context.session_id,
            "mode": self.context.mode,
            "agent": self.context.agent,
        });
        self.run(HookEvent::PostToolUse, Some(tool_name), payload)
            .await
    }

    async fn run(&self, event: HookEvent, tool_name: Option<&str>, payload: Value) -> HookOutcome {
        let mut outcome = HookOutcome::default();
        for hook in self.hooks.iter().filter(|h| h.event == event) {
            if let Some(tool) = tool_name {
                if !hook.matches_tool(tool) {
                    continue;
                }
            }
            let execution = self.execute_one(hook, tool_name, &payload).await;
            match execution.status {
                HookStatus::Blocked => {
                    outcome.blocked = Some(if execution.message.is_empty() {
                        format!("blocked by {} hook: {}", event.as_str(), hook.command)
                    } else {
                        execution.message.clone()
                    });
                    outcome.executions.push(execution);
                    break; // first block stops the chain
                }
                HookStatus::Ok => {
                    if !execution.message.is_empty() {
                        outcome.context.push(execution.message.clone());
                    }
                    outcome.executions.push(execution);
                }
                HookStatus::Error | HookStatus::Timeout => {
                    outcome.executions.push(execution);
                }
            }
        }
        outcome
    }

    async fn execute_one(
        &self,
        hook: &Hook,
        tool_name: Option<&str>,
        payload: &Value,
    ) -> HookExecution {
        let base = HookExecution {
            event: hook.event,
            tool_name: tool_name.map(str::to_string),
            command: hook.command.clone(),
            source: hook.source,
            status: HookStatus::Ok,
            message: String::new(),
        };
        let mut cmd = if cfg!(windows) {
            let mut c = tokio::process::Command::new("cmd");
            c.arg("/C").arg(&hook.command);
            c
        } else {
            let mut c = tokio::process::Command::new("sh");
            c.arg("-c").arg(&hook.command);
            c
        };
        cmd.current_dir(&self.project_root)
            .env("BOC_HOOK_EVENT", hook.event.as_str())
            .env("BOC_PROJECT_ROOT", &self.project_root)
            .env("CLAUDE_PROJECT_DIR", &self.project_root)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        if let Some(tool) = tool_name {
            cmd.env("BOC_TOOL_NAME", tool);
        }
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => {
                return HookExecution {
                    status: HookStatus::Error,
                    message: format!("could not start hook: {err}"),
                    ..base
                }
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            use tokio::io::AsyncWriteExt;
            let _ = stdin.write_all(payload.to_string().as_bytes()).await;
            let _ = stdin.shutdown().await;
        }
        let output = match tokio::time::timeout(
            Duration::from_secs(hook.timeout_secs),
            child.wait_with_output(),
        )
        .await
        {
            Ok(Ok(output)) => output,
            Ok(Err(err)) => {
                return HookExecution {
                    status: HookStatus::Error,
                    message: format!("hook failed to run: {err}"),
                    ..base
                }
            }
            Err(_) => {
                return HookExecution {
                    status: HookStatus::Timeout,
                    message: format!("hook timed out after {}s and was killed", hook.timeout_secs),
                    ..base
                }
            }
        };
        let stdout = truncate_chars(
            &String::from_utf8_lossy(&output.stdout),
            MAX_HOOK_OUTPUT_CHARS,
        );
        let stderr = truncate_chars(
            &String::from_utf8_lossy(&output.stderr),
            MAX_HOOK_OUTPUT_CHARS,
        );
        let code = output.status.code();
        if code == Some(2) {
            let reason = first_non_empty(&[stderr.trim(), stdout.trim()]);
            return HookExecution {
                status: HookStatus::Blocked,
                message: reason.to_string(),
                ..base
            };
        }
        // Structured decision on stdout, when it parses as JSON.
        if let Ok(decision) = serde_json::from_str::<Value>(stdout.trim()) {
            if decision.is_object() {
                if let Some(reason) = json_block_reason(&decision) {
                    return HookExecution {
                        status: HookStatus::Blocked,
                        message: reason,
                        ..base
                    };
                }
                let context = json_context(&decision);
                if code != Some(0) {
                    return HookExecution {
                        status: HookStatus::Error,
                        message: error_message(code, &stderr, &stdout),
                        ..base
                    };
                }
                return HookExecution {
                    status: HookStatus::Ok,
                    message: context.unwrap_or_default(),
                    ..base
                };
            }
        }
        if code != Some(0) {
            return HookExecution {
                status: HookStatus::Error,
                message: error_message(code, &stderr, &stdout),
                ..base
            };
        }
        HookExecution {
            status: HookStatus::Ok,
            message: stdout.trim().to_string(),
            ..base
        }
    }
}

fn first_non_empty<'a>(candidates: &[&'a str]) -> &'a str {
    candidates
        .iter()
        .copied()
        .find(|c| !c.is_empty())
        .unwrap_or("")
}

fn error_message(code: Option<i32>, stderr: &str, stdout: &str) -> String {
    let detail = first_non_empty(&[stderr.trim(), stdout.trim()]);
    match (code, detail.is_empty()) {
        (Some(code), true) => format!("hook exited with code {code}"),
        (Some(code), false) => format!("hook exited with code {code}: {detail}"),
        (None, true) => "hook was killed by a signal".to_string(),
        (None, false) => format!("hook was killed by a signal: {detail}"),
    }
}

/// Block reason from a hook's JSON stdout, if it decided to block.
fn json_block_reason(decision: &Value) -> Option<String> {
    let specific = decision.get("hookSpecificOutput");
    let permission = specific
        .and_then(|s| s.get("permissionDecision"))
        .or_else(|| decision.get("permissionDecision"))
        .and_then(Value::as_str);
    if permission == Some("deny") {
        let reason = specific
            .and_then(|s| s.get("permissionDecisionReason"))
            .or_else(|| decision.get("reason"))
            .and_then(Value::as_str)
            .unwrap_or("denied by hook");
        return Some(reason.to_string());
    }
    if decision.get("decision").and_then(Value::as_str) == Some("block") {
        return Some(
            decision
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("blocked by hook")
                .to_string(),
        );
    }
    if decision.get("continue").and_then(Value::as_bool) == Some(false) {
        return Some(
            decision
                .get("stopReason")
                .or_else(|| decision.get("reason"))
                .and_then(Value::as_str)
                .unwrap_or("stopped by hook")
                .to_string(),
        );
    }
    None
}

/// `additionalContext` from a hook's JSON stdout, if present.
fn json_context(decision: &Value) -> Option<String> {
    decision
        .get("hookSpecificOutput")
        .and_then(|s| s.get("additionalContext"))
        .or_else(|| decision.get("additionalContext"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| truncate_chars(s, MAX_HOOK_OUTPUT_CHARS))
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str("\n…[hook output truncated]");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-hooks-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn event_aliases_and_unsupported() {
        assert_eq!(HookEvent::parse("PreToolUse"), Some(HookEvent::PreToolUse));
        assert_eq!(
            HookEvent::parse("pre_tool_use"),
            Some(HookEvent::PreToolUse)
        );
        assert_eq!(
            HookEvent::parse("UserPromptSubmit"),
            Some(HookEvent::TurnStart)
        );
        assert_eq!(HookEvent::parse("Stop"), Some(HookEvent::TurnEnd));
        assert_eq!(HookEvent::parse("SessionStart"), None);
        assert_eq!(HookEvent::parse("Notification"), None);
    }

    #[test]
    fn matcher_globs_and_alternatives() {
        let hook = |matcher: Option<&str>| Hook {
            event: HookEvent::PreToolUse,
            matcher: matcher.map(str::to_string),
            command: "true".into(),
            timeout_secs: 10,
            source: HookSource::User,
            source_path: "hooks.json".into(),
            enabled: true,
            disabled_reason: None,
        };
        assert!(hook(None).matches_tool("bash"));
        assert!(hook(Some("write_file|edit_file")).matches_tool("edit_file"));
        assert!(!hook(Some("write_file|edit_file")).matches_tool("bash"));
        assert!(hook(Some("mcp__github__*")).matches_tool("mcp__github__search"));
        assert!(!hook(Some("mcp__github__*")).matches_tool("mcp__notion__search"));
        assert!(hook(Some("*_file")).matches_tool("read_file"));
    }

    #[test]
    fn parse_claude_and_flat_shapes() {
        let root = temp_dir("parse");
        let config = temp_dir("parse-cfg");
        write(
            &config.join("hooks.json"),
            r#"{"hooks":{
                "PreToolUse":[{"matcher":"write_file|edit_file","hooks":[{"type":"command","command":"./guard.sh","timeout":5}]}],
                "PostToolUse":[{"matcher":"edit_file","command":"cargo fmt"}],
                "UserPromptSubmit":[{"command":"git status --short"}],
                "SessionStart":[{"command":"echo hi"}],
                "Stop":[{"hooks":[{"type":"prompt","prompt":"check"}]}]
            }}"#,
        );
        write(
            &root.join(".boc/hooks.json"),
            r#"{"pre_tool_use":[{"matcher":"bash","command":"./check-bash.sh"}]}"#,
        );

        // Project hooks disabled by default.
        let catalog = discover_hooks(Some(&root), &config, false);
        assert_eq!(catalog.hooks.len(), 4, "{:?}", catalog.errors);
        assert_eq!(catalog.enabled_count(), 3);
        assert_eq!(catalog.disabled_count(), 1);
        let project = catalog
            .hooks
            .iter()
            .find(|h| h.source == HookSource::Project)
            .unwrap();
        assert!(!project.enabled);
        assert!(project
            .disabled_reason
            .as_ref()
            .unwrap()
            .contains("disabled"));
        // Canonical lifecycle order within the user file.
        assert_eq!(catalog.hooks[0].event, HookEvent::TurnStart);
        let guard = catalog
            .hooks
            .iter()
            .find(|h| h.command == "./guard.sh")
            .unwrap();
        assert_eq!(guard.event, HookEvent::PreToolUse);
        assert_eq!(guard.timeout_secs, 5);
        // SessionStart + prompt-type are reported, not faked.
        assert_eq!(catalog.errors.len(), 2, "{:?}", catalog.errors);
        assert!(catalog
            .errors
            .iter()
            .any(|e| e.message.contains("SessionStart")));
        assert!(catalog.errors.iter().any(|e| e.message.contains("prompt")));

        let catalog = discover_hooks(Some(&root), &config, true);
        assert_eq!(catalog.enabled_count(), 4);
        assert!(catalog.project_hooks_enabled);

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn invalid_json_is_an_error_not_a_crash() {
        let config = temp_dir("badjson");
        write(&config.join("hooks.json"), "{not json");
        let catalog = discover_hooks(None, &config, false);
        assert!(catalog.hooks.is_empty());
        assert_eq!(catalog.errors.len(), 1);
        assert!(catalog.errors[0].message.contains("invalid JSON"));
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn project_enable_resolution_env_overrides_config() {
        assert!(project_hooks_enabled(true, None));
        assert!(!project_hooks_enabled(false, None));
        assert!(project_hooks_enabled(false, Some("1")));
        assert!(!project_hooks_enabled(true, Some("0")));
        assert!(project_hooks_enabled(true, Some("garbage")));
    }

    #[cfg(unix)]
    fn hook_set(root: &Path, config_json: &str) -> HookSet {
        let config = temp_dir("run-cfg");
        write(&config.join("hooks.json"), config_json);
        let catalog = discover_hooks(Some(root), &config, true);
        assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);
        let set = HookSet::from_catalog(&catalog, root);
        let _ = std::fs::remove_dir_all(&config);
        set
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn pre_tool_block_exit2_and_json() {
        let root = temp_dir("block");
        let set = hook_set(
            &root,
            r#"{"hooks":{"PreToolUse":[
                {"matcher":"bash","hooks":[{"type":"command","command":"echo 'no shell today' >&2; exit 2"}]},
                {"matcher":"write_file","hooks":[{"type":"command","command":"echo '{\"decision\":\"block\",\"reason\":\"generated file\"}'"}]}
            ]}}"#,
        );
        let outcome = set.run_pre_tool("bash", &json!({"command": "ls"})).await;
        assert_eq!(outcome.blocked.as_deref(), Some("no shell today"));
        let outcome = set
            .run_pre_tool("write_file", &json!({"path": "gen.rs"}))
            .await;
        assert_eq!(outcome.blocked.as_deref(), Some("generated file"));
        // Non-matching tool: no hooks run, no block.
        let outcome = set.run_pre_tool("read_file", &json!({"path": "x"})).await;
        assert!(outcome.blocked.is_none() && outcome.executions.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn context_payload_and_nonblocking_errors() {
        let root = temp_dir("ctx");
        let set = hook_set(
            &root,
            r#"{"hooks":{
                "UserPromptSubmit":[{"command":"cat >/dev/null; echo 'branch: main'"}],
                "PostToolUse":[{"matcher":"edit_file","command":"echo formatted; echo warn >&2; exit 1"}]
            }}"#,
        );
        let outcome = set.run_turn_start("hello").await;
        assert!(outcome.blocked.is_none());
        assert_eq!(outcome.context, vec!["branch: main".to_string()]);

        // Exit 1 is a non-blocking error: reported, no context,
        // no block.
        let outcome = set
            .run_post_tool("edit_file", &json!({"path": "a.rs"}), "ok", false)
            .await;
        assert!(outcome.blocked.is_none());
        assert_eq!(outcome.executions.len(), 1);
        assert_eq!(outcome.executions[0].status, HookStatus::Error);
        assert!(outcome.executions[0].message.contains("warn"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn payload_reaches_stdin_and_timeout_kills() {
        let root = temp_dir("stdin");
        let set = hook_set(
            &root,
            r#"{"hooks":{
                "PreToolUse":[{"matcher":"bash","command":"grep -q '\"tool_name\":\"bash\"' && echo saw-bash"}],
                "Stop":[{"command":"sleep 5","timeout":1}]
            }}"#,
        );
        let outcome = set.run_pre_tool("bash", &json!({"command": "ls"})).await;
        assert_eq!(outcome.context, vec!["saw-bash".to_string()]);
        let outcome = set.run_turn_end(None).await;
        assert_eq!(outcome.executions[0].status, HookStatus::Timeout);
        let _ = std::fs::remove_dir_all(&root);
    }
}
