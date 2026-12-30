//! The agent loop: send messages to a provider, execute any tool calls
//! it asks for (through the registry + a permission gate), feed results
//! back, and repeat until the model answers without tool calls or
//! `max_steps` is exhausted. An optional wall-clock timeout
//! ([`AgentLoop::with_timeout`]) bounds the model/tool steps the same
//! way, so an unattended turn cannot spend or run without limit, and
//! a [`CancelToken`] ([`AgentLoop::with_cancel_token`], round 90)
//! lets the user stop a turn in flight — the desktop Stop button /
//! Esc and the CLI's Ctrl+C both pull it.
//!
//! Two flavours, same loop:
//!
//! * **Streaming** ([`AgentLoop::run_streaming`],
//!   [`AgentLoop::run_messages_streaming`], channel variants) — the
//!   provider streams SSE deltas, forwarded to the caller as
//!   [`AgentEvent`]s as they arrive; tool calls are executed through an
//!   async [`ToolPermissionGate`] (this is what the Tauri shell should
//!   use: its approval modal is inherently async).
//! * **Legacy non-streaming** ([`AgentLoop::run`],
//!   [`AgentLoop::run_messages`]) — one completion per step and the sync
//!   [`ApprovalHook`] from [`crate::tools`]; kept for the CLI and simple
//!   callers.
//!
//! Tool calls in one step normally execute sequentially, in the order
//! the model issued them. The one exception is a consecutive run of
//! read-only subagent `task` calls (see [`crate::subagent`]): those
//! children cannot mutate anything, so they execute concurrently (up
//! to [`MAX_PARALLEL_TASK_CALLS`] at a time). Permission prompts for
//! the run are still asked one at a time, before any child starts,
//! and tool results are fed back in the model's original order
//! regardless of which child finished first. A `task` call separated
//! from the next by any other tool does not join its run — the
//! intervening tool may change what the later investigation should
//! see.
//!
//! The loop is generic over [`ChatProvider`] so tests (and alternative
//! backends) can plug in a mock; [`OpenAiProvider`] adapts the real
//! OpenAI-compatible client from [`crate::provider`].
//!
//! Round 241: the doom-loop guard — a third
//! identical consecutive tool call (same name, same
//! arguments) is gated as a synthetic `doom_loop`
//! permission call before it runs (OpenCode's
//! `permission.doom_loop`, default ask). Config /
//! agent overlays and persisted rules decide it
//! exactly like a tool: `allow` permits repeats,
//! `deny` refuses even under `--yes`, `ask` prompts
//! (and `--yes` / `--deny-asks` answer that ask).
//! Every further identical repeat is gated again;
//! a different call resets the count. Plan-mode
//! refusals never reach the gate and do not count.
//!
//! Lifecycle hooks ([`crate::hooks`], attached with
//! [`AgentLoop::with_hooks`]) run at turn start/end and around
//! each tool call. Ordering is a safety property: plan mode
//! refuses mutating calls before hooks are consulted, the
//! permission gate decides before `pre_tool_use` hooks run (a
//! hook can block an approved call, never approve a denied or
//! unasked one), and `post_tool_use` feedback is appended to the
//! tool result the model sees. Hook executions are emitted as
//! [`AgentEvent::Hook`] so the UI/CLI can show what ran.

use crate::compaction::{plan_compaction, prune_old_tool_outputs, CompactionConfig};
use crate::hooks::{HookEvent, HookExecution, HookOutcome, HookSet};
use crate::permissions::{Decision, PermissionGate};
use crate::provider::{ChatRequest, OpenAiClient, ProviderPreset, StreamEvent, Usage};
use crate::tools::{approve_all, ApprovalHook, ToolRegistry};
use crate::types::{AgentMode, Message, Role, ToolCall};
use anyhow::anyhow;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Sink for provider streaming events. `Send` so a provider may hold it
/// across `.await` points and the run future stays `Send` (spawnable
/// from a Tauri command).
pub type StreamEventSink<'a> = &'a mut (dyn FnMut(StreamEvent) + Send);

/// Sink for agent events; same `Send` rationale as [`StreamEventSink`].
pub type AgentEventSink<'a> = &'a mut (dyn FnMut(AgentEvent) + Send);

/// How many read-only subagent `task` calls from one step may run at
/// once. Each child spends provider calls, so the cap bounds the
/// burst a single step can fan out into; further calls in the same
/// run start as earlier ones finish (in chunks).
pub const MAX_PARALLEL_TASK_CALLS: usize = 4;

/// Default step budget for one turn: at most this many provider
/// completions (each may issue tool calls) before the loop gives
/// up with an error instead of spending without limit. Callers
/// can tighten or raise it with [`AgentLoop::with_max_steps`]
/// (the CLI's `--max-steps`).
pub const DEFAULT_MAX_STEPS: usize = 25;

/// Error text a stopped turn returns (and `turn_end` hooks see).
/// Callers that need to tell "the user stopped it" from a failure
/// check their token, not this string.
pub const TURN_CANCELLED_MESSAGE: &str = "agent turn stopped by user";

/// The turn stop switch (round 90) lives in
/// [`crate::tools`] since round 382, so a tool's
/// execution context can carry it; re-exported
/// here under its original path.
pub use crate::tools::CancelToken;

/// Anything that can answer a chat turn. `tools` are OpenAI tool
/// definitions; the returned message may carry tool calls to execute.
#[async_trait]
pub trait ChatProvider: Send + Sync {
    /// Round 277: a copy of this provider carrying
    /// different sampling controls (same endpoint,
    /// model, key, headers and retry policy), for a
    /// named subagent whose own
    /// temperature/top_p/variant/options apply to
    /// its child. `None` = this provider cannot be
    /// resampled; the caller then runs the child on
    /// the original provider and reports the agent
    /// sampling not applied, never silently.
    fn with_sampling_params(
        &self,
        _sampling: crate::provider::SamplingParams,
    ) -> Option<Arc<dyn ChatProvider>> {
        None
    }

    /// Round 313: the declared variant selected
    /// for this provider's requests, if any
    /// (identity only; per-variant body/headers
    /// key off it in the client).
    fn variant_name(&self) -> Option<String> {
        None
    }

    /// Round 313: a copy carrying different
    /// sampling controls and a (possibly cleared)
    /// selected variant, for a named subagent
    /// whose own variant governs its child — the
    /// parent turn's variant must not leak into a
    /// child that selected another, or none.
    /// `None` = cannot be copied that way; the
    /// caller reports the agent configuration not
    /// applied, never silently.
    fn with_sampling_params_and_variant(
        &self,
        _sampling: crate::provider::SamplingParams,
        _variant: Option<String>,
    ) -> Option<Arc<dyn ChatProvider>> {
        None
    }

    /// One non-streaming completion.
    async fn chat(&self, messages: &[Message], tools: &[Value]) -> anyhow::Result<Message>;

    /// One non-streaming completion for an internal,
    /// prose-shaped job (the compaction summary, round 79):
    /// no tools, and no reply-shape ask — a turn running
    /// under `--response-format json` must not turn its
    /// own context summary into a JSON object (or fail
    /// outright on endpoints that require the word "json"
    /// in the prompt, which the summarizer prompt does not
    /// contain). The default is exactly
    /// `chat(messages, &[])`, so existing providers keep
    /// working; [`OpenAiProvider`] overrides it to strip
    /// the `response_format` field. Every other control
    /// (temperature, seed, stop sequences, …) still rides,
    /// as before.
    async fn chat_plain(&self, messages: &[Message]) -> anyhow::Result<Message> {
        self.chat(messages, &[]).await
    }

    /// Round 272: [`ChatProvider::chat_plain`] plus
    /// the provider-reported usage, so the plain job
    /// calls (title/compaction/summary) record what
    /// they spent. The default reports no usage —
    /// a provider that cannot surface it records
    /// nothing, exactly as a streamed step whose
    /// endpoint sends no usage chunk.
    async fn chat_plain_with_usage(
        &self,
        messages: &[Message],
    ) -> anyhow::Result<(Message, Option<Usage>)> {
        self.chat_plain(messages)
            .await
            .map(|message| (message, None))
    }

    /// One streaming completion: forward each [`StreamEvent`] to
    /// `on_event` as it arrives (exactly one terminal `Done`/`Error`),
    /// then return the accumulated message with fully-assembled tool
    /// calls.
    ///
    /// The default implementation falls back to [`ChatProvider::chat`]
    /// and synthesizes delta events from the finished message, so
    /// existing providers keep working; real streaming providers
    /// override it (see [`OpenAiProvider`]).
    async fn chat_streaming(
        &self,
        messages: &[Message],
        tools: &[Value],
        on_event: StreamEventSink<'_>,
    ) -> anyhow::Result<Message> {
        match self.chat(messages, tools).await {
            Ok(message) => {
                if !message.content.is_empty() {
                    on_event(StreamEvent::TextDelta(message.content.clone()));
                }
                for (index, call) in message.tool_calls.iter().enumerate() {
                    on_event(StreamEvent::ToolCallDelta {
                        index,
                        id: Some(call.id.clone()),
                        name: Some(call.name.clone()),
                        arguments_delta: call.arguments.to_string(),
                    });
                }
                on_event(StreamEvent::Done);
                Ok(message)
            }
            Err(err) => {
                on_event(StreamEvent::Error(err.to_string()));
                Err(err)
            }
        }
    }
}

/// A shared provider is itself a provider, so a parent loop and its
/// subagents (see [`crate::subagent`]) can run on the same
/// endpoint/model/key through one `Arc<dyn ChatProvider>`.
#[async_trait]
impl ChatProvider for std::sync::Arc<dyn ChatProvider> {
    fn with_sampling_params(
        &self,
        sampling: crate::provider::SamplingParams,
    ) -> Option<Arc<dyn ChatProvider>> {
        (**self).with_sampling_params(sampling)
    }

    fn variant_name(&self) -> Option<String> {
        (**self).variant_name()
    }

    fn with_sampling_params_and_variant(
        &self,
        sampling: crate::provider::SamplingParams,
        variant: Option<String>,
    ) -> Option<Arc<dyn ChatProvider>> {
        (**self).with_sampling_params_and_variant(sampling, variant)
    }

    async fn chat(&self, messages: &[Message], tools: &[Value]) -> anyhow::Result<Message> {
        (**self).chat(messages, tools).await
    }

    async fn chat_plain(&self, messages: &[Message]) -> anyhow::Result<Message> {
        (**self).chat_plain(messages).await
    }

    async fn chat_plain_with_usage(
        &self,
        messages: &[Message],
    ) -> anyhow::Result<(Message, Option<Usage>)> {
        (**self).chat_plain_with_usage(messages).await
    }

    async fn chat_streaming(
        &self,
        messages: &[Message],
        tools: &[Value],
        on_event: StreamEventSink<'_>,
    ) -> anyhow::Result<Message> {
        (**self).chat_streaming(messages, tools, on_event).await
    }
}

/// Events emitted while the loop runs, for UI rendering / logging.
///
/// Serializes adjacently-tagged for the Tauri shell / JS UI, e.g.
/// `{"type":"text_delta","data":"Hel"}`,
/// `{"type":"tool_call","data":{"id":"call_1","name":"bash",…}}`,
/// `{"type":"tool_result","data":{"id":…,"is_error":false,…}}`,
/// `{"type":"done","data":{…message…}}`, `{"type":"error","data":"…"}`,
/// `{"type":"cancelled"}`.
///
/// A streaming run emits, per step: `TextDelta`/`ReasoningDelta`/
/// `ToolCallDelta` fragments as they arrive, then an assembled
/// `ToolCall` + `ToolResult` pair per executed call. The run ends with
/// exactly one terminal event: `Done` (final message, no tool calls),
/// `Error`, or `Cancelled` (the user stopped it, round 90). The legacy non-streaming run emits whole-step `Text` instead
/// of deltas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum AgentEvent {
    /// Assistant text for this step, whole (legacy non-streaming runs).
    Text(String),
    /// Assistant text fragment (streaming runs); append to the reply.
    TextDelta(String),
    /// Reasoning/thinking fragment; not part of the reply text.
    ReasoningDelta(String),
    /// Fragment of a tool call being assembled (streaming runs). The
    /// assembled call follows as [`AgentEvent::ToolCall`] before it runs.
    ToolCallDelta {
        index: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        arguments_delta: String,
    },
    /// Token usage reported by the provider, when available.
    Usage(Usage),
    /// Round 272: usage from a hidden system
    /// agent's plain job call inside the run (the
    /// compaction summary), kept distinct from
    /// [`AgentEvent::Usage`] turn steps so it is
    /// never misattributed to the turn model.
    /// `preset`/`model` name the job provider when
    /// the caller labelled it; `None` means the
    /// turn provider itself ran the job (the
    /// fallback), so the caller attributes it there.
    JobUsage {
        kind: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preset: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        usage: Usage,
    },
    /// A transient provider failure before any content streamed,
    /// about to be retried (round 62; only when the caller opted
    /// into retries — CLI `--retries`). Non-terminal, and never
    /// emitted after partial output: a mid-stream failure fails
    /// the turn instead of duplicating what already streamed.
    Retrying {
        attempt: usize,
        max_retries: usize,
        delay_ms: u64,
        reason: String,
    },
    /// Older messages were compacted into a summary before this step
    /// (see [`crate::compaction`]); the transcript the run returns is
    /// the compacted one. Round 233: `pruned_count`
    /// counts old tool outputs replaced with a
    /// placeholder first (`compaction.prune`) —
    /// when pruning alone brought the transcript
    /// under the limit, `removed_count` is 0 and
    /// no summary was written.
    Compacted {
        removed_count: usize,
        #[serde(default)]
        pruned_count: usize,
        tokens_before: usize,
        tokens_after: usize,
    },
    /// The model asked to run this (fully assembled) tool; it is about to
    /// go through the permission gate.
    ToolCall(ToolCall),
    /// A tool finished (or failed / was denied — see `is_error`).
    ToolResult {
        id: String,
        name: String,
        output: String,
        is_error: bool,
    },
    /// A lifecycle hook ran (see [`crate::hooks`]): what ran, for
    /// which tool, and whether it blocked / errored / timed out.
    Hook(HookExecution),
    /// Terminal: final assistant message with no tool calls.
    Done(Message),
    /// Terminal: the run failed (provider error, `max_steps` exhausted).
    /// The run call also returns this as `Err(..)`.
    Error(String),
    /// Terminal: the user stopped the turn (round 90, a
    /// [`CancelToken`] was pulled). Distinct from `Error` so a UI
    /// can say "Stopped" instead of reporting a failure; the run
    /// call returns `Err(`[`TURN_CANCELLED_MESSAGE`]`)`. The
    /// in-flight provider/tool future was dropped — completed tool
    /// effects are not rolled back and a partial reply is not
    /// persisted as a finished message.
    Cancelled,
}

impl AgentEvent {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            AgentEvent::Done(_) | AgentEvent::Error(_) | AgentEvent::Cancelled
        )
    }
}

impl From<StreamEvent> for AgentEvent {
    /// Per-step provider events. Note `StreamEvent::Done` maps to a
    /// placeholder `AgentEvent::Done` with an empty message — the loop
    /// itself suppresses per-step `Done` and only emits its own terminal
    /// `Done` with the final message, so this arm is for external
    /// consumers converting a raw provider stream.
    fn from(event: StreamEvent) -> Self {
        match event {
            StreamEvent::TextDelta(text) => AgentEvent::TextDelta(text),
            StreamEvent::ReasoningDelta(text) => AgentEvent::ReasoningDelta(text),
            StreamEvent::ToolCallDelta {
                index,
                id,
                name,
                arguments_delta,
            } => AgentEvent::ToolCallDelta {
                index,
                id,
                name,
                arguments_delta,
            },
            StreamEvent::Usage(usage) => AgentEvent::Usage(usage),
            StreamEvent::Retrying {
                attempt,
                max_retries,
                delay_ms,
                reason,
            } => AgentEvent::Retrying {
                attempt,
                max_retries,
                delay_ms,
                reason,
            },
            StreamEvent::Done => AgentEvent::Done(Message::assistant("")),
            StreamEvent::Error(message) => AgentEvent::Error(message),
        }
    }
}

// ---------------------------------------------------------------------------
// Permission gate hooks
// ---------------------------------------------------------------------------

/// Async permission check consulted before each tool execution in a
/// streaming run. Return `true` to allow the call. Implementations may
/// consult persisted rules, prompt the user (Tauri modal), or both —
/// see [`PermissionGateHook`].
#[async_trait]
pub trait ToolPermissionGate: Send + Sync {
    async fn approve(&self, call: &ToolCall) -> bool;
}

/// A bare [`PermissionGate`] as a hook: `Allow` runs, `Deny` and `Ask`
/// do not (there is nobody to ask). Use [`PermissionGateHook`] to answer
/// `Ask` interactively.
#[async_trait]
impl ToolPermissionGate for PermissionGate {
    async fn approve(&self, call: &ToolCall) -> bool {
        !policy_denies_call(self, call)
            && self.check(gate_tool_name(&call.name), Some(&tool_detail(call))) == Decision::Allow
    }
}

/// Round 240: policy resource detail for calls
/// whose ordinary detail is not the resource a
/// `tool.use` statement names — a `task`
/// delegation's agent (`subagent:<name>`, generic
/// = `task`) and a `load_skill` name
/// (`skill:<name>`). The ordinary detail check
/// still runs too, so `subagent:*` / `skill:*`
/// and description patterns keep working.
fn policy_denies_call(gate: &PermissionGate, call: &ToolCall) -> bool {
    let tool = gate_tool_name(&call.name);
    if gate.policy_denies(tool, Some(&tool_detail(call))) {
        return true;
    }
    // Round 351: a task delegation names its agent
    // in `agent` or OpenCode's `subagent_type`
    // spelling; a policy deny on either spelling's
    // agent refuses, so a benign duplicate cannot
    // hide the denied one (the tool itself refuses
    // disagreeing spellings before anything runs).
    if matches!(call.name.as_str(), "task" | "subagent") {
        let names: Vec<String> = ["agent", "subagent_type"]
            .iter()
            .filter_map(|key| call.arguments.get(key).and_then(Value::as_str))
            .map(|name| name.trim().to_ascii_lowercase())
            .filter(|name| !name.is_empty())
            .collect();
        if names.is_empty() {
            return gate.policy_denies(tool, Some("task"));
        }
        return names
            .iter()
            .any(|name| gate.policy_denies(tool, Some(name)));
    }
    let alternate = match call.name.as_str() {
        "load_skill" => call
            .arguments
            .get("name")
            .and_then(Value::as_str)
            .map(|name| name.trim().to_string()),
        _ => None,
    };
    alternate.is_some_and(|detail| gate.policy_denies(tool, Some(&detail)))
}

/// Adapt a sync approval closure to [`ToolPermissionGate`]:
/// `SyncApprovalGate(&approve_all)`, `SyncApprovalGate(&my_closure)`.
/// Use [`PermissionGateHook`] for stateful/interactive approval.
pub struct SyncApprovalGate<'a>(pub &'a (dyn Fn(&str, &Value) -> bool + Send + Sync));

#[async_trait]
impl ToolPermissionGate for SyncApprovalGate<'_> {
    async fn approve(&self, call: &ToolCall) -> bool {
        (self.0)(&call.name, &call.arguments)
    }
}

/// Answer to an interactive permission prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskOutcome {
    AllowOnce,
    /// Allow and persist an allow-always rule for this tool.
    AllowAlways,
    Deny,
    /// Deny and persist a deny-always rule for this tool.
    DenyAlways,
}

/// Interactive prompt callback: given the proposed call, resolve to the
/// user's answer. In the Tauri shell this emits `permission://request`
/// and awaits the `respond_permission` command (e.g. via a oneshot).
pub type AskFn = dyn Fn(ToolCall) -> Pin<Box<dyn Future<Output = AskOutcome> + Send>> + Send + Sync;

/// [`ToolPermissionGate`] backed by the persisted [`PermissionGate`]
/// rules plus an optional async prompt for `Ask` decisions:
///
/// ```ignore
/// let gate = PermissionGateHook::with_ask(rules, |call| async move {
///     // show modal, await answer…
///     AskOutcome::AllowOnce
/// });
/// agent.run_streaming(prompt, &gate, &mut |event| { /* emit to UI */ }).await?;
/// ```
///
/// `AllowAlways`/`DenyAlways` answers are persisted through the gate
/// (under the normalized tool name — see [`gate_tool_name`]); a save
/// failure does not change the answer for the current call.
pub struct PermissionGateHook {
    gate: Mutex<PermissionGate>,
    ask: Option<Box<AskFn>>,
}

impl PermissionGateHook {
    /// Rules only: `Ask` decisions are denied (nobody to prompt).
    pub fn new(gate: PermissionGate) -> Self {
        Self {
            gate: Mutex::new(gate),
            ask: None,
        }
    }

    /// Rules + interactive prompt for `Ask` decisions.
    pub fn with_ask<F, Fut>(gate: PermissionGate, ask: F) -> Self
    where
        F: Fn(ToolCall) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = AskOutcome> + Send + 'static,
    {
        Self {
            gate: Mutex::new(gate),
            ask: Some(Box::new(move |call| Box::pin(ask(call)))),
        }
    }

    /// Access the underlying rules (e.g. to list or edit them).
    pub fn gate(&self) -> std::sync::MutexGuard<'_, PermissionGate> {
        self.gate
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn into_gate(self) -> PermissionGate {
        self.gate
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[async_trait]
impl ToolPermissionGate for PermissionGateHook {
    async fn approve(&self, call: &ToolCall) -> bool {
        let tool = gate_tool_name(&call.name).to_string();
        // Round 240: policy hard-deny never prompts.
        if policy_denies_call(&self.gate(), call) {
            return false;
        }
        let decision = self.gate().check(&tool, Some(&tool_detail(call)));
        match decision {
            Decision::Allow => true,
            Decision::Deny => false,
            Decision::Ask => {
                let Some(ask) = &self.ask else {
                    return false;
                };
                match ask(call.clone()).await {
                    AskOutcome::AllowOnce => true,
                    AskOutcome::Deny => false,
                    AskOutcome::AllowAlways => {
                        let _ = self.gate().allow_always(&tool, None);
                        true
                    }
                    AskOutcome::DenyAlways => {
                        let _ = self.gate().deny_always(&tool, None);
                        false
                    }
                }
            }
        }
    }
}

/// Tool name as the permission rules know it. The built-in default rules
/// use short names (`read`/`write`/`edit`/`search`/`bash`) while the
/// registry tools are `read_file`/`write_file`/`edit_file`; normalize so
/// the defaults actually match. Other names pass through unchanged —
/// notably MCP tools (`mcp__<server>__<tool>`, see `crate::mcp::client`):
/// no default rule matches them, so they default to `Ask`, and an
/// "allow always" answer persists for that one namespaced tool only.
pub fn gate_tool_name(name: &str) -> &str {
    match name {
        "read_file" => "read",
        "write_file" => "write",
        "edit_file" | "patch" | "apply_patch" => "edit",
        // Round 228: OpenCode permission aliases, so
        // `boc permissions check webfetch` and a
        // config `webfetch` entry name the same gate
        // tool a turn checks (`web_fetch`). Registry
        // call names pass through unchanged.
        "webfetch" => "web_fetch",
        // Round 294: native V2 action names, so
        // `boc permissions check shell …` names
        // the same gate a turn checks.
        "shell" => "bash",
        "subagent" => "task",
        "websearch" => "web_search",
        "grep" | "glob" | "list" => "search",
        "skill" => "load_skill",
        "todowrite" => "todo_write",
        "todoread" => "todo_read",
        // Round 280: `lsp` is its own tool now;
        // config/agent `permission: { lsp: … }`
        // expands to both tools at parse time so
        // older configs keep governing diagnostics.
        "lsp" => "lsp",
        "memory" => "memory_search",
        other => other,
    }
}

/// Human-meaningful detail of a call for permission-rule matching and
/// prompts: the shell command, file path, or search pattern when the
/// arguments carry one, else the arguments as JSON.
pub fn tool_detail(call: &ToolCall) -> String {
    // Round 243: an apply_patch call's detail is the
    // files it names, never the patch body — pattern
    // rules and the approval prompt see paths only.
    // A multi-file detail joins with ", " so a
    // single-directory allow pattern cannot match a
    // patch that also touches files outside it.
    if call.name == "apply_patch" {
        // Round 353: both spellings contribute
        // their paths (deduplicated, in order) —
        // disagreeing spellings refuse in the
        // tool, but the gate runs first and its
        // resource/prompt must name every file
        // either patch would touch, never just
        // the first spelling's.
        let mut paths: Vec<String> = Vec::new();
        for key in ["patchText", "patch"] {
            if let Some(text) = call.arguments.get(key).and_then(Value::as_str) {
                for path in crate::patch::patch_paths(text) {
                    if !paths.contains(&path) {
                        paths.push(path);
                    }
                }
            }
        }
        if !paths.is_empty() {
            return paths.join(", ");
        }
        return "apply_patch (no readable file sections)".to_string();
    }
    // Round 280: an `lsp` call's detail is
    // operation + file, so pattern rules and the
    // approval prompt see what will run where
    // (never the workspace-symbol query text
    // alone as the detail).
    if call.name == "lsp" {
        // Round 354: only a known operation (or
        // its documented alias, kept as sent)
        // names the resource — junk operation text
        // never becomes the matched detail — and
        // both file spellings contribute (the tool
        // refuses both together, but the gate runs
        // first and must name every file either
        // spelling would open). The workspace-
        // symbol query never enters the detail.
        let operation = call
            .arguments
            .get("operation")
            .and_then(Value::as_str)
            .filter(|name| crate::lsp::LspOperation::from_name(name).is_some())
            .unwrap_or("lsp");
        let mut files: Vec<String> = Vec::new();
        for key in ["filePath", "path"] {
            if let Some(file) = call.arguments.get(key).and_then(Value::as_str) {
                if !files.iter().any(|seen| seen == file) {
                    files.push(file.to_string());
                }
            }
        }
        if files.is_empty() {
            return operation.to_string();
        }
        return format!("{operation} {}", files.join(", "));
    }
    // Round 351: OpenCode's permission resource for
    // `task` is the subagent type, not the
    // delegation description — pin `subagent_type`
    // (OpenCode's spelling) / `agent` (ours),
    // normalized as the tool resolves it, generic
    // delegation as `task`, before the generic key
    // scan whose `description` entry would let a
    // benign label smuggle a denied agent (say a
    // full-access general) past a pattern rule.
    if matches!(call.name.as_str(), "task" | "subagent") {
        for key in ["subagent_type", "agent"] {
            if let Some(name) = call
                .arguments
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
            {
                return name.to_ascii_lowercase();
            }
        }
        return "task".to_string();
    }
    // Round 345: OpenCode's permission resource for
    // `grep`/`glob` is the requested pattern, not the
    // search path; `search` likewise. Pattern first
    // for the search family so a path argument never
    // becomes the resource a rule matches.
    // Round 350: OpenCode's permission resource for
    // `webfetch` is the requested URL (and `websearch`'s
    // is the query). Pin both before the generic key scan,
    // whose `description` entry would otherwise let a
    // benign label become the resource and smuggle a
    // denied URL/query past a pattern rule.
    if matches!(call.name.as_str(), "web_fetch" | "webfetch") {
        if let Some(value) = call.arguments.get("url").and_then(Value::as_str) {
            return value.to_string();
        }
        // Round 354: no readable URL names the
        // tool, never a label or the arguments JSON.
        return "web_fetch".to_string();
    }
    if matches!(call.name.as_str(), "web_search" | "websearch") {
        if let Some(value) = call.arguments.get("query").and_then(Value::as_str) {
            return value.to_string();
        }
        return "web_search".to_string();
    }
    if matches!(call.name.as_str(), "search" | "grep" | "glob") {
        // Round 354: `search` also takes the
        // `query` spelling; both distinct
        // spellings join (disagreeing spellings
        // refuse in the tool, the gate still names
        // them all), and a call with no readable
        // pattern names the tool, never a label
        // or the arguments JSON.
        let mut patterns: Vec<String> = Vec::new();
        for key in ["pattern", "query"] {
            if let Some(value) = call.arguments.get(key).and_then(Value::as_str) {
                if !patterns.iter().any(|seen| seen == value) {
                    patterns.push(value.to_string());
                }
            }
        }
        if !patterns.is_empty() {
            return patterns.join(", ");
        }
        return call.name.clone();
    }
    // Round 352: `todowrite`/`question` are
    // non-granular in OpenCode (the V2 permissions
    // table gives `question` resource `*`; V1
    // `todowrite`/`question` take a plain string,
    // no pattern map). Pin the detail to a count
    // before the generic scan/fallback, whose
    // whole-arguments JSON would otherwise become
    // the gate resource — checklist contents and
    // question text matching (or smuggling past) a
    // pattern rule, and prompt text echoed into the
    // approval prompt. Whole-tool allow/ask/deny
    // and `*` patterns behave exactly as before.
    if matches!(call.name.as_str(), "todo_write" | "todowrite") {
        let count = call
            .arguments
            .get("todos")
            .or_else(|| call.arguments.get("items"))
            .and_then(Value::as_array)
            .map(Vec::len);
        return match count {
            Some(count) => format!("todo_write ({count} item(s))"),
            None => "todo_write".to_string(),
        };
    }
    if matches!(call.name.as_str(), "todo_read" | "todoread") {
        return "todo_read".to_string();
    }
    if call.name == "question" {
        let count = call
            .arguments
            .get("questions")
            .and_then(Value::as_array)
            .map(Vec::len);
        return match count {
            Some(count) => format!("question ({count} question(s))"),
            None => "question".to_string(),
        };
    }
    // Round 353: the remaining pinned gate
    // resources. OpenCode's `skill` permission
    // resource is the skill ID, and `edit`/
    // `read` match the target path — but
    // `load_skill` fell through to the whole
    // arguments JSON (a `skill: {"name": deny}`
    // pattern could never match, and the
    // approval prompt showed raw JSON), and
    // the generic scan's `description` entry
    // sat before `path`, so a benign label on
    // a write/edit/read call became the
    // resource and could smuggle a denied path
    // past a pattern rule (the round-350/351
    // class). `remember` likewise fell through
    // to JSON carrying the note text itself.
    // Now: `load_skill` pins the trimmed skill
    // name (the resource file is inside that
    // skill's folder, so the name governs),
    // `remember` pins its scope only (the
    // note is shown to the human in the
    // approval prompt display, never matched
    // by rules), `memory_search` pins its
    // query, and the file tools pin every
    // distinct path spelling joined like a
    // multi-file patch (disagreeing spellings
    // refuse in the tool; the gate still names
    // them all). A call with no readable
    // resource names the tool, never the JSON.
    if matches!(call.name.as_str(), "load_skill" | "skill") {
        if let Some(name) = call
            .arguments
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            return name.to_string();
        }
        return "load_skill".to_string();
    }
    if call.name == "remember" {
        return match call.arguments.get("scope") {
            None => "remember (project)".to_string(),
            Some(Value::String(raw)) => match raw.trim().to_ascii_lowercase().as_str() {
                "" | "project" => "remember (project)".to_string(),
                "user" => "remember (user)".to_string(),
                _ => "remember".to_string(),
            },
            Some(_) => "remember".to_string(),
        };
    }
    if matches!(call.name.as_str(), "memory_search" | "memory") {
        if let Some(query) = call.arguments.get("query").and_then(Value::as_str) {
            return query.to_string();
        }
        return "memory_search".to_string();
    }
    if matches!(
        call.name.as_str(),
        "read_file" | "write_file" | "edit_file" | "read" | "write" | "edit"
    ) {
        let mut paths: Vec<String> = Vec::new();
        for key in ["path", "filePath", "file_path"] {
            if let Some(path) = call.arguments.get(key).and_then(Value::as_str) {
                if !paths.iter().any(|seen| seen == path) {
                    paths.push(path.to_string());
                }
            }
        }
        if !paths.is_empty() {
            return paths.join(", ");
        }
        return call.name.clone();
    }
    // Round 354: the last pinned gate resources.
    // `bash` matches the command (OpenCode
    // `bash`/`shell`); it already sat first in
    // the generic scan, but a junk/missing
    // command let `description` become the
    // resource. `git_status`/`git_diff` match
    // their path (whole project names the tool);
    // a `description` label sat before `path` in
    // the generic scan and could smuggle a
    // denied path. `lsp_diagnostics` matches its
    // path plus a forced `language` in brackets
    // (either alone could otherwise hide behind
    // the other; OpenCode `lsp` is non-granular,
    // so this only tightens our own tool).
    // MCP tools are keyed by tool name in
    // OpenCode (`mcp_<server>_<tool>`), so an
    // MCP call's resource is its namespaced tool
    // name — never a `description`/`command`/
    // `path` argument value, and never the whole
    // arguments JSON; the catalog exceptions are
    // `read_resource` (the uri) and `get_prompt`
    // (the prompt name, never its argument
    // values), whose resource is the thing read.
    // Whole-tool allow/ask/deny and `*` patterns
    // behave as before; label/JSON/argument-value
    // patterns no longer match, stated as a
    // tightening. The desktop modal appends MCP
    // arguments display-only so the human still
    // sees what they approve (the CLI prompt
    // already shows the full arguments).
    if matches!(call.name.as_str(), "bash" | "shell") {
        if let Some(command) = call.arguments.get("command").and_then(Value::as_str) {
            return command.to_string();
        }
        return "bash".to_string();
    }
    if matches!(call.name.as_str(), "git_status" | "git_diff") {
        if let Some(path) = call
            .arguments
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty() && *path != ".")
        {
            return path.to_string();
        }
        return call.name.clone();
    }
    if call.name == "lsp_diagnostics" {
        let path = call
            .arguments
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty() && *path != ".");
        let language = call
            .arguments
            .get("language")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|language| !language.is_empty());
        return match (path, language) {
            (Some(path), Some(language)) => format!("{path} [{language}]"),
            (Some(path), None) => path.to_string(),
            (None, Some(language)) => format!("lsp_diagnostics [{language}]"),
            (None, None) => "lsp_diagnostics".to_string(),
        };
    }
    if call.name.starts_with("mcp__") {
        let catalog_resource = if call.name.contains("__read_resource") {
            call.arguments.get("uri").and_then(Value::as_str)
        } else if call.name.contains("__get_prompt") {
            call.arguments.get("name").and_then(Value::as_str)
        } else {
            None
        };
        if let Some(resource) = catalog_resource.filter(|value| !value.trim().is_empty()) {
            return resource.to_string();
        }
        return call.name.clone();
    }
    for key in [
        "command",
        "description",
        "url",
        "path",
        // Round 346: read_file's OpenCode alias;
        // the permission resource is the path,
        // never the whole arguments JSON.
        "filePath",
        "file_path",
        "pattern",
        "query",
    ] {
        if let Some(value) = call.arguments.get(key).and_then(Value::as_str) {
            return value.to_string();
        }
    }
    call.arguments.to_string()
}

/// Maximum characters shown in a desktop approval prompt after display
/// sanitising. Larger payloads keep BOTH ends (see [`format_approval_detail`])
/// so a destructive suffix can never be hidden behind a benign prefix.
pub const APPROVAL_DETAIL_MAX_CHARS: usize = 8_000;

/// Format security-relevant tool detail for a human approval prompt.
///
/// Two properties matter for consent:
/// 1. Unicode bidirectional controls and invisible/control characters are
///    rendered as visible `<U+XXXX>` tokens, so `echo ok\u{202E}...` cannot
///    visually reorder the command the user is approving.
/// 2. When the text exceeds `max_chars`, the head AND tail are preserved with
///    an explicit omission marker - the old desktop modal kept only the first
///    500 characters, letting a long benign prefix hide a trailing
///    `; rm -rf ...` / newline-separated payload.
///
/// Display only: permission-rule matching and tool execution still use the
/// raw [`tool_detail`].
pub fn format_approval_detail(detail: &str, max_chars: usize) -> String {
    fn escape_unsafe(ch: char) -> Option<String> {
        let code = ch as u32;
        let invisible_or_control = matches!(
            ch,
            '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{2028}' | '\u{2029}'
                | '\u{FEFF}'
        ) || (ch.is_control() && ch != '\n' && ch != '\t');
        invisible_or_control.then(|| format!("<U+{code:04X}>"))
    }

    let escaped: String = detail
        .chars()
        .map(|ch| escape_unsafe(ch).unwrap_or_else(|| ch.to_string()))
        .collect();
    let total = escaped.chars().count();
    if total <= max_chars {
        return escaped;
    }
    // Clamp pathological small budgets so head + marker + tail always work.
    let budget = max_chars.max(64);
    let marker = format!(
        "\n\u{2026}[{total} chars total; middle omitted from this prompt - showing head AND tail. \
         Open the tool-call arguments to inspect the omitted middle before approving.]\u{2026}\n"
    );
    let marker_len = marker.chars().count();
    let keep = budget.saturating_sub(marker_len).max(8);
    let head_len = (keep * 3 / 5).max(1);
    let tail_len = keep.saturating_sub(head_len).max(1);
    let head: String = escaped.chars().take(head_len).collect();
    let tail: String = escaped
        .chars()
        .skip(total.saturating_sub(tail_len))
        .collect();
    format!("{head}{marker}{tail}")
}

/// Round 241: identical consecutive calls that
/// trigger the doom-loop guard. OpenCode triggers
/// when the same tool call repeats 3 times with
/// identical input, so the third call is gated
/// before it runs (the first two run normally).
pub const DOOM_LOOP_THRESHOLD: usize = 3;

/// Counts consecutive identical tool calls within
/// one run (name + canonical arguments JSON;
/// `serde_json`'s default map ordering makes the
/// serialization key-order independent). A
/// different call resets the count to one.
#[derive(Debug, Default)]
struct DoomLoopTracker {
    last: Option<(String, String)>,
    count: usize,
}

impl DoomLoopTracker {
    fn observe(&mut self, call: &ToolCall) -> usize {
        let key = (call.name.clone(), call.arguments.to_string());
        if self.last.as_ref() == Some(&key) {
            self.count += 1;
        } else {
            self.last = Some(key);
            self.count = 1;
        }
        self.count
    }
}

/// The synthetic permission call for a doom-loop
/// repeat (round 241): gated through the same
/// approval authority as a real call, so persisted
/// rules, config/agent overlays, policies and the
/// interactive prompt all apply under the
/// `doom_loop` name — an "always" answer persists
/// for the guard, never for the repeated tool.
fn doom_loop_call(call: &ToolCall, count: usize) -> ToolCall {
    ToolCall {
        id: format!("{}-doom-loop", call.id),
        name: "doom_loop".to_string(),
        arguments: serde_json::json!({
            "description": format!(
                "same tool call repeated {count} times in a row: {}",
                call.name
            ),
            "tool": call.name,
            "input": call.arguments,
        }),
    }
}

// ---------------------------------------------------------------------------
// Agent loop
// ---------------------------------------------------------------------------

pub struct AgentLoop<P: ChatProvider> {
    provider: P,
    /// Round 224: optional small model for compaction
    /// summaries (`crate::small_model`). `None` (the
    /// default) summarizes on the turn provider, as
    /// before; a configured small provider that fails
    /// falls back to the turn provider, then the
    /// extractive summary — compaction never fails
    /// the run and never answers a permission or
    /// question prompt.
    small_provider: Option<Arc<dyn ChatProvider>>,
    /// Round 272: preset/model label for the small
    /// provider, for attributing its compaction
    /// usage. `None` (unlabelled) still records the
    /// usage as a compaction job; the caller then
    /// attributes it to the turn provider, so
    /// callers that build a distinct small provider
    /// should label it.
    small_provider_label: Option<(String, String)>,
    /// Round 269: trusted `agents.compaction`
    /// prompt override for the summary call.
    compaction_prompt: Option<String>,
    /// Round 269: `agents.compaction` disabled in
    /// a trusted layer — no summary call at all
    /// (extractive summary), not even the turn
    /// provider.
    compaction_summary_disabled: bool,
    registry: ToolRegistry,
    system_prompt: Option<String>,
    max_steps: usize,
    timeout: Option<Duration>,
    cancel_token: Option<CancelToken>,
    compaction: Option<CompactionConfig>,
    mode: AgentMode,
    hooks: Option<HookSet>,
    /// Turn hooks (start/end) fire only for the top-level turn;
    /// subagent child loops disable them (their tool hooks still
    /// fire, so guards cannot be bypassed by delegating).
    run_turn_hooks: bool,
}

/// How a run talks to the provider and gates tools.
enum RunMode<'a> {
    Legacy { approval: ApprovalHook<'a> },
    Streaming { gate: &'a dyn ToolPermissionGate },
}

impl<P: ChatProvider> AgentLoop<P> {
    pub fn new(provider: P, mut registry: ToolRegistry) -> Self {
        // Round 382: default agent name for tool
        // context is the default mode (`build`),
        // unless the caller already installed a
        // custom agent name on the registry.
        if registry.invocation_context().agent.is_none() {
            registry.set_invocation_agent(Some(AgentMode::Build.as_str().to_string()));
        }
        Self {
            provider,
            small_provider: None,
            small_provider_label: None,
            compaction_prompt: None,
            compaction_summary_disabled: false,
            registry,
            system_prompt: None,
            max_steps: DEFAULT_MAX_STEPS,
            timeout: None,
            cancel_token: None,
            compaction: Some(CompactionConfig::default()),
            mode: AgentMode::Build,
            hooks: None,
            run_turn_hooks: true,
        }
    }

    pub fn with_system_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.system_prompt = Some(prompt.into());
        self
    }

    /// Plan/build mode for this run (default build). In plan mode
    /// only read-only tools are offered to the model
    /// (`ToolRegistry::definitions_for_mode`), any other tool call
    /// is refused by the loop before the permission gate is even
    /// consulted (so plan mode never prompts to approve a mutation,
    /// and an "allow always" rule cannot override it), and the
    /// plan instruction is added to the system prompt. See
    /// [`AgentMode`].
    pub fn with_mode(mut self, mode: AgentMode) -> Self {
        self.mode = mode;
        // Round 382: the mode is the default agent
        // name a custom tool sees (`build`/`plan`);
        // a custom agent name installed by the
        // caller (before or after this call, via
        // `with_agent_name`) is never overwritten
        // by a mode default.
        let current = self.registry.invocation_context().agent.clone();
        if current.is_none() || matches!(current.as_deref(), Some("build") | Some("plan")) {
            self.registry
                .set_invocation_agent(Some(mode.as_str().to_string()));
        }
        self
    }

    pub fn mode(&self) -> AgentMode {
        self.mode
    }

    /// Stored session this turn belongs to (round
    /// 382), reported to custom tools as
    /// `context.sessionID`. Callers with no stored
    /// session (an ephemeral `--no-save` turn)
    /// simply do not call this — the context then
    /// honestly reports `null`, never an invented
    /// or soon-to-be-dropped ID.
    pub fn with_session_id(mut self, session_id: impl Into<String>) -> Self {
        self.registry
            .set_invocation_session_id(Some(session_id.into()));
        self
    }

    /// Primary agent name for this turn (round
    /// 382), reported to custom tools as
    /// `context.agent`: a custom agent's name when
    /// one is selected, else the mode default
    /// `with_mode` installs (`build`/`plan`).
    pub fn with_agent_name(mut self, agent: impl Into<String>) -> Self {
        self.registry.set_invocation_agent(Some(agent.into()));
        self
    }

    /// Attach lifecycle hooks (see [`crate::hooks`]). An empty
    /// set is the same as none.
    pub fn with_hooks(mut self, hooks: HookSet) -> Self {
        self.hooks = (!hooks.is_empty()).then_some(hooks);
        self
    }

    /// Do not fire turn_start/turn_end hooks (subagent children).
    /// Tool hooks still fire.
    pub fn without_turn_hooks(mut self) -> Self {
        self.run_turn_hooks = false;
        self
    }

    pub fn hooks(&self) -> Option<&HookSet> {
        self.hooks.as_ref()
    }

    pub fn with_max_steps(mut self, max_steps: usize) -> Self {
        self.max_steps = max_steps;
        self
    }

    pub fn max_steps(&self) -> usize {
        self.max_steps
    }

    /// Wall-clock budget for the model/tool steps of one turn
    /// (the CLI's `--timeout`). When it elapses the in-flight
    /// provider call or tool execution is dropped — child
    /// processes the tools spawned are `kill_on_drop`, parallel
    /// subagent children are joined futures, not detached tasks,
    /// so nothing keeps running behind the caller's back — one
    /// terminal `Error` event is emitted, and the run returns
    /// that error; `turn_end` hooks still fire. Tool effects
    /// already completed are not rolled back, and a permission
    /// prompt blocked waiting for a human answer is not
    /// interrupted (it is not model/tool execution). `None`
    /// (the default) is no deadline.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    pub fn timeout(&self) -> Option<Duration> {
        self.timeout
    }

    /// Stop switch for this turn (round 90). When the token is
    /// pulled, the in-flight provider call or tool execution is
    /// dropped exactly as on timeout — child processes the tools
    /// spawned are `kill_on_drop`, parallel subagent children are
    /// joined futures, not detached tasks — one terminal
    /// [`AgentEvent::Cancelled`] is emitted (never `Error`), the
    /// run returns `Err(`[`TURN_CANCELLED_MESSAGE`]`)`, and
    /// `turn_end` hooks still fire. A token already pulled before
    /// the run starts means no provider call is made at all.
    /// Completed tool effects are not rolled back, and a partial
    /// streamed reply is not returned as a finished transcript —
    /// the caller keeps whatever it already stored (the prompt),
    /// so the session stays continuable. `None` (the default) is
    /// no stop switch; only the timeout/step budget bound the turn.
    pub fn with_cancel_token(mut self, token: CancelToken) -> Self {
        // Round 382: the same switch rides the
        // tool invocation context, so a custom
        // tool's `context.abort` is host-enforced
        // (kill + reap) and a pre-cancelled call
        // spawns nothing.
        self.registry
            .set_invocation_cancel_token(Some(token.clone()));
        self.cancel_token = Some(token);
        self
    }

    pub fn cancel_token(&self) -> Option<&CancelToken> {
        self.cancel_token.as_ref()
    }

    /// Context compaction settings. Enabled by default
    /// ([`CompactionConfig::default`]: compact past ~100k estimated
    /// tokens, keep system + last 12 messages). Before each provider
    /// call the loop checks the estimate; over the limit, older
    /// messages are replaced by a provider-written summary (falling
    /// back to a local extractive summary if that call fails — a
    /// compaction failure never fails the run) and an
    /// [`AgentEvent::Compacted`] event is emitted. The returned
    /// transcript is the compacted one, so persisting it persists the
    /// summary instead of the summarized messages.
    pub fn with_compaction(mut self, config: CompactionConfig) -> Self {
        self.compaction = Some(config);
        self
    }

    /// Compact past `max_tokens` estimated tokens (other settings
    /// default). Handy with a model's context window:
    /// `with_context_limit(CompactionConfig::for_context_window(n).max_tokens)`.
    pub fn with_context_limit(mut self, max_tokens: usize) -> Self {
        self.compaction = Some(CompactionConfig::new(max_tokens));
        self
    }

    /// Turn compaction off entirely (transcripts grow unbounded; the
    /// provider's own context limit will error eventually).
    pub fn without_compaction(mut self) -> Self {
        self.compaction = None;
        self
    }

    pub fn compaction(&self) -> Option<CompactionConfig> {
        self.compaction
    }

    /// Attach the small model (round 224) used for
    /// compaction summaries instead of the turn
    /// provider. Title generation is the caller's
    /// job (`crate::small_model::generate_session_title`
    /// with the same provider); subagent children do
    /// not inherit it (their transcripts are short
    /// and bounded by the prompt cap).
    pub fn with_small_provider(mut self, provider: Arc<dyn ChatProvider>) -> Self {
        self.small_provider = Some(provider);
        self
    }

    /// Round 272: label the small provider with its
    /// preset/model so compaction usage is recorded
    /// against the provider that actually ran it.
    pub fn with_small_provider_label(
        mut self,
        preset: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        self.small_provider_label = Some((preset.into(), model.into()));
        self
    }

    pub fn has_small_provider(&self) -> bool {
        self.small_provider.is_some()
    }

    /// Round 269: compaction-job provider (the
    /// `agents.compaction` model, else small model).
    pub fn with_compaction_provider(self, provider: Arc<dyn ChatProvider>) -> Self {
        self.with_small_provider(provider)
    }

    /// Round 269: trusted `agents.compaction`
    /// prompt override.
    pub fn with_compaction_prompt(mut self, prompt: Option<String>) -> Self {
        self.compaction_prompt = prompt;
        self
    }

    /// Round 269: disabled compaction agent — the
    /// summary is extractive, no provider is called.
    pub fn with_compaction_summary_disabled(mut self, disabled: bool) -> Self {
        self.compaction_summary_disabled = disabled;
        self
    }

    /// Compact `messages` in place if over the configured limit.
    async fn maybe_compact(&self, messages: &mut Vec<Message>, on_event: AgentEventSink<'_>) {
        let Some(config) = self.compaction else {
            return;
        };
        // Round 233 (`compaction.prune`): old large
        // tool outputs go first; if that alone fits
        // the limit, no summary call is made and the
        // event says exactly what happened
        // (removed 0, pruned N). Still over: the
        // summary plan runs over the pruned
        // transcript and one event reports both.
        let pruned = prune_old_tool_outputs(messages, &config);
        let pruned_count = pruned.pruned_count;
        let tokens_before_prune = pruned.tokens_before;
        if pruned_count > 0 {
            *messages = pruned.messages;
            if pruned.tokens_after <= config.max_tokens {
                on_event(AgentEvent::Compacted {
                    removed_count: 0,
                    pruned_count,
                    tokens_before: tokens_before_prune,
                    tokens_after: pruned.tokens_after,
                });
                return;
            }
        }
        let Some(plan) = plan_compaction(messages, &config) else {
            if pruned_count > 0 {
                on_event(AgentEvent::Compacted {
                    removed_count: 0,
                    pruned_count,
                    tokens_before: tokens_before_prune,
                    tokens_after: pruned.tokens_after,
                });
            }
            return;
        };
        // Ask the provider for a prose summary; any failure (or an
        // empty/tool-call-only reply) falls back to the extractive
        // summary inside `apply`.
        let prompt = vec![
            Message::system(self.compaction_prompt.as_deref().unwrap_or(
                "You summarize conversation history for context compaction.                  Preserve: the user's goals and constraints, decisions made,                  files/paths/commands involved, errors and their resolutions,                  and anything still pending. Be concise and factual; do not                  add new information or instructions.",
            )),
            Message::user(format!(
                "Summarize these {} earlier message(s):

{}",
                plan.old.len(),
                plan.render_old_for_summarizer()
            )),
        ];
        // chat_plain (round 79): the summary is prose even
        // when the turn asked for a JSON reply shape.
        // Round 224: a configured small model writes
        // the summary; its failure falls back to the
        // turn provider (the pre-224 behaviour), whose
        // failure falls back to the extractive summary.
        // Round 272: both attempts record their
        // provider-reported usage as a compaction job
        // — a small-model call that fails or returns
        // nothing usable still billed, and so did the
        // turn-provider fallback after it.
        let mut summary = None;
        if self.compaction_summary_disabled {
            // Round 269: extractive only, below.
        } else if let Some(small) = &self.small_provider {
            if let Ok((message, usage)) = small.chat_plain_with_usage(&prompt).await {
                if let Some(usage) = usage {
                    let (preset, model) = match &self.small_provider_label {
                        Some((preset, model)) => (Some(preset.clone()), Some(model.clone())),
                        None => (None, None),
                    };
                    on_event(AgentEvent::JobUsage {
                        kind: "compaction".to_string(),
                        preset,
                        model,
                        usage,
                    });
                }
                if !message.content.trim().is_empty() {
                    summary = Some(message.content);
                }
            }
        }
        let summary = match summary {
            Some(summary) => summary,
            None if self.compaction_summary_disabled => plan.extractive_summary(),
            None => match self.provider.chat_plain_with_usage(&prompt).await {
                Ok((message, usage)) => {
                    if let Some(usage) = usage {
                        on_event(AgentEvent::JobUsage {
                            kind: "compaction".to_string(),
                            preset: None,
                            model: None,
                            usage,
                        });
                    }
                    if message.content.trim().is_empty() {
                        plan.extractive_summary()
                    } else {
                        message.content
                    }
                }
                Err(_) => plan.extractive_summary(),
            },
        };
        let outcome = plan.apply(&summary);
        on_event(AgentEvent::Compacted {
            removed_count: outcome.removed_count,
            pruned_count,
            // The honest before is pre-prune when
            // pruning ran, else the plan's own.
            tokens_before: if pruned_count > 0 {
                tokens_before_prune
            } else {
                outcome.tokens_before
            },
            tokens_after: outcome.tokens_after,
        });
        *messages = outcome.messages;
    }

    pub fn provider(&self) -> &P {
        &self.provider
    }

    pub fn registry(&self) -> &ToolRegistry {
        &self.registry
    }

    /// Run one user turn, streaming. Deltas and tool events are passed
    /// to `on_event` as they happen; each assembled tool call is gated
    /// through `gate` before execution. Returns the full transcript
    /// (system, user, assistant and tool messages).
    ///
    /// Tool failures and gate denials are fed back to the model as tool
    /// results, not fatal errors; provider errors and exhausting
    /// `max_steps` are fatal (and emitted as [`AgentEvent::Error`]).
    pub async fn run_streaming(
        &self,
        user_input: &str,
        gate: &dyn ToolPermissionGate,
        on_event: AgentEventSink<'_>,
    ) -> anyhow::Result<Vec<Message>> {
        self.run_messages_streaming(vec![Message::user(user_input)], gate, on_event)
            .await
    }

    /// Like [`AgentLoop::run_streaming`] but starting from an existing
    /// transcript (e.g. a resumed session). The system prompt is
    /// prepended only if the transcript has no system message yet.
    pub async fn run_messages_streaming(
        &self,
        messages: Vec<Message>,
        gate: &dyn ToolPermissionGate,
        on_event: AgentEventSink<'_>,
    ) -> anyhow::Result<Vec<Message>> {
        self.run_inner(messages, RunMode::Streaming { gate }, on_event)
            .await
    }

    /// Channel variant of [`AgentLoop::run_streaming`] for UIs that
    /// consume events asynchronously. Events are dropped if the receiver
    /// is gone.
    pub async fn run_streaming_with_channel(
        &self,
        user_input: &str,
        gate: &dyn ToolPermissionGate,
        events: tokio::sync::mpsc::UnboundedSender<AgentEvent>,
    ) -> anyhow::Result<Vec<Message>> {
        self.run_messages_streaming_with_channel(vec![Message::user(user_input)], gate, events)
            .await
    }

    /// Channel variant of [`AgentLoop::run_messages_streaming`].
    pub async fn run_messages_streaming_with_channel(
        &self,
        messages: Vec<Message>,
        gate: &dyn ToolPermissionGate,
        events: tokio::sync::mpsc::UnboundedSender<AgentEvent>,
    ) -> anyhow::Result<Vec<Message>> {
        self.run_messages_streaming(messages, gate, &mut |event| {
            let _ = events.send(event);
        })
        .await
    }

    /// Run one user turn, non-streaming (legacy). Returns the full
    /// transcript. Prefer [`AgentLoop::run_streaming`] for UIs.
    pub async fn run(
        &self,
        user_input: &str,
        approval: ApprovalHook<'_>,
        on_event: AgentEventSink<'_>,
    ) -> anyhow::Result<Vec<Message>> {
        self.run_messages(vec![Message::user(user_input)], approval, on_event)
            .await
    }

    /// Like [`AgentLoop::run`] but starting from an existing transcript
    /// (e.g. a resumed session). The system prompt is prepended only if
    /// the transcript has no system message yet.
    pub async fn run_messages(
        &self,
        messages: Vec<Message>,
        approval: ApprovalHook<'_>,
        on_event: AgentEventSink<'_>,
    ) -> anyhow::Result<Vec<Message>> {
        self.run_inner(messages, RunMode::Legacy { approval }, on_event)
            .await
    }

    /// Channel variant of [`AgentLoop::run`] for UIs that consume events
    /// asynchronously. Events are dropped if the receiver is gone.
    pub async fn run_with_channel(
        &self,
        user_input: &str,
        approval: ApprovalHook<'_>,
        events: tokio::sync::mpsc::UnboundedSender<AgentEvent>,
    ) -> anyhow::Result<Vec<Message>> {
        self.run(user_input, approval, &mut |event| {
            let _ = events.send(event);
        })
        .await
    }

    async fn run_inner(
        &self,
        mut messages: Vec<Message>,
        mode: RunMode<'_>,
        on_event: AgentEventSink<'_>,
    ) -> anyhow::Result<Vec<Message>> {
        self.prepare_system_prompt(&mut messages);
        // turn_start hooks: may inject context into the system
        // prompt, or block the turn before any model call.
        if self.run_turn_hooks {
            if let Some(hooks) = self
                .hooks
                .as_ref()
                .filter(|h| h.has_event(HookEvent::TurnStart))
            {
                let prompt = messages
                    .iter()
                    .rev()
                    .find(|m| m.role == Role::User)
                    .map(|m| m.content.clone())
                    .unwrap_or_default();
                let outcome = hooks.run_turn_start(&prompt).await;
                emit_hook_executions(&outcome, on_event);
                if let Some(reason) = outcome.blocked {
                    let err = anyhow!("turn blocked by turn_start hook: {reason}");
                    on_event(AgentEvent::Error(err.to_string()));
                    self.run_turn_end_hooks(Some(&err.to_string()), on_event)
                        .await;
                    return Err(err);
                }
                if let Some(context) = outcome.render_context() {
                    let section = format!("\n\n## Hook context (turn_start)\n{context}");
                    match messages.iter_mut().find(|m| m.role == Role::System) {
                        Some(system) => system.content.push_str(&section),
                        None => {
                            messages.insert(0, Message::system(section.trim_start().to_string()))
                        }
                    }
                }
            }
        }
        // The steps, raced against the wall-clock budget (round
        // 61) and the user's stop switch (round 90). Whichever
        // fires first drops the steps future; exactly one terminal
        // event is emitted on every path. The Cancelled event is
        // emitted after the block, once the steps future (which
        // holds the event sink) is dropped.
        let (result, stopped) = {
            let steps = async {
                match self.timeout {
                    Some(budget) => {
                        match tokio::time::timeout(
                            budget,
                            self.run_steps(messages, mode, &mut *on_event),
                        )
                        .await
                        {
                            Ok(result) => result,
                            Err(_elapsed) => {
                                let err = anyhow!(
                                    "agent turn timed out after {budget:?} ({} step budget) without a final answer",
                                    self.max_steps
                                );
                                on_event(AgentEvent::Error(err.to_string()));
                                Err(err)
                            }
                        }
                    }
                    None => self.run_steps(messages, mode, on_event).await,
                }
            };
            match &self.cancel_token {
                // Already pulled: no provider call, no tool.
                Some(token) if token.is_cancelled() => (Err(anyhow!(TURN_CANCELLED_MESSAGE)), true),
                Some(token) => {
                    tokio::pin!(steps);
                    tokio::select! {
                        biased;
                        () = token.cancelled() => {
                            (Err(anyhow!(TURN_CANCELLED_MESSAGE)), true)
                        }
                        result = &mut steps => (result, false),
                    }
                }
                None => (steps.await, false),
            }
        };
        if stopped {
            on_event(AgentEvent::Cancelled);
        }
        if self.run_turn_hooks {
            let error = result.as_ref().err().map(|e| e.to_string());
            self.run_turn_end_hooks(error.as_deref(), on_event).await;
        }
        result
    }

    async fn run_turn_end_hooks(&self, error: Option<&str>, on_event: AgentEventSink<'_>) {
        if let Some(hooks) = self
            .hooks
            .as_ref()
            .filter(|h| h.has_event(HookEvent::TurnEnd))
        {
            // Observe-only: executions are reported, a block here
            // cannot un-send the finished turn.
            let outcome = hooks.run_turn_end(error).await;
            emit_hook_executions(&outcome, on_event);
        }
    }

    fn prepare_system_prompt(&self, messages: &mut Vec<Message>) {
        // System prompt: insert ours if the transcript has none;
        // in plan mode make sure the plan instruction is present
        // either way (appended to the existing system message in
        // this in-memory copy, or as a standalone system message
        // when neither the caller nor the transcript supplied one).
        if let Some(prompt) = &self.system_prompt {
            if !messages.iter().any(|m| m.role == Role::System) {
                messages.insert(0, Message::system(self.mode.apply_to_system_prompt(prompt)));
            }
        }
        if self.mode.is_plan() {
            match messages.iter_mut().find(|m| m.role == Role::System) {
                Some(system) => {
                    system.content = self.mode.apply_to_system_prompt(&system.content);
                }
                None => messages.insert(0, Message::system(AgentMode::PLAN_SYSTEM_SUFFIX)),
            }
        }
    }

    async fn run_steps(
        &self,
        mut messages: Vec<Message>,
        mode: RunMode<'_>,
        on_event: AgentEventSink<'_>,
    ) -> anyhow::Result<Vec<Message>> {
        let definitions = self.registry.definitions_for_mode(self.mode);
        // Round 241: doom-loop count for this run.
        let mut doom_loop = DoomLoopTracker::default();

        for _step in 0..self.max_steps {
            self.maybe_compact(&mut messages, on_event).await;
            let mut assistant = match &mode {
                RunMode::Legacy { .. } => match self.provider.chat(&messages, &definitions).await {
                    Ok(assistant) => {
                        if !assistant.content.is_empty() {
                            on_event(AgentEvent::Text(assistant.content.clone()));
                        }
                        assistant
                    }
                    Err(err) => {
                        on_event(AgentEvent::Error(err.to_string()));
                        return Err(err);
                    }
                },
                RunMode::Streaming { .. } => {
                    // Forward deltas live; suppress the per-step terminal
                    // events — the loop emits its own Done/Error once.
                    let mut forward = |event: StreamEvent| match event {
                        StreamEvent::Done | StreamEvent::Error(_) => {}
                        other => on_event(AgentEvent::from(other)),
                    };
                    match self
                        .provider
                        .chat_streaming(&messages, &definitions, &mut forward)
                        .await
                    {
                        Ok(assistant) => assistant,
                        Err(err) => {
                            on_event(AgentEvent::Error(err.to_string()));
                            return Err(err);
                        }
                    }
                }
            };
            // Round 382: every assistant step gets a
            // stable ID before any tool it issued
            // runs, so `context.messageID` names
            // this very message in the returned /
            // persisted transcript. A malformed
            // provider-supplied ID is replaced,
            // never trusted.
            let message_id = assistant.ensure_id().to_string();
            let tool_calls = assistant.tool_calls.clone();
            messages.push(assistant.clone());

            if tool_calls.is_empty() {
                on_event(AgentEvent::Done(assistant));
                return Ok(messages);
            }

            // Execute this step's calls. Consecutive read-only
            // subagent `task` calls form a parallel run (module
            // docs); everything else executes one at a time, in
            // order, exactly as before.
            let mut index = 0;
            while index < tool_calls.len() {
                if self.is_parallel_task_call(&tool_calls[index]) {
                    let start = index;
                    while index < tool_calls.len() && self.is_parallel_task_call(&tool_calls[index])
                    {
                        index += 1;
                    }
                    self.run_task_calls_parallel(
                        &tool_calls[start..index],
                        &message_id,
                        &mode,
                        on_event,
                        &mut messages,
                        &mut doom_loop,
                    )
                    .await;
                    continue;
                }
                let call = &tool_calls[index];
                index += 1;
                on_event(AgentEvent::ToolCall(call.clone()));
                // Plan-mode guard, before any permission gate: a
                // mutating (or unknown, or MCP) tool never runs in
                // plan mode, even if the model asks for one it was
                // not offered and even if a persisted rule would
                // allow it. The refusal is fed back as a tool error
                // so the model can carry on planning.
                if self.mode.is_plan()
                    && !self.registry.is_read_only(&call.name)
                    && !self.registry.allowed_in_plan(&call.name)
                {
                    let output = format!(
                        "Error: tool '{}' is not available in plan mode (read-only). \
                         It was not executed. Continue investigating with read-only \
                         tools and present a plan; the user can switch to Build mode \
                         to carry it out.",
                        call.name
                    );
                    on_event(AgentEvent::ToolResult {
                        id: call.id.clone(),
                        name: call.name.clone(),
                        output: output.clone(),
                        is_error: true,
                    });
                    messages.push(Message::tool(call.id.clone(), output));
                    continue;
                }
                let result = self
                    .execute_with_hooks(call, &message_id, &mode, on_event, &mut doom_loop)
                    .await;
                push_tool_result(call, result, on_event, &mut messages);
            }
        }
        let err = anyhow!(
            "agent loop exceeded max_steps ({}) without a final answer",
            self.max_steps
        );
        on_event(AgentEvent::Error(err.to_string()));
        Err(err)
    }

    /// A call eligible for the parallel subagent run: the `task`
    /// tool, registered and declaring itself read-only (a mutating
    /// tool that merely shares the name never parallelizes). In plan
    /// mode `task` is read-only, so delegations parallelize there
    /// too; the plan guard is not bypassed — it only ever refuses
    /// non-read-only calls, which these are not.
    fn is_parallel_task_call(&self, call: &ToolCall) -> bool {
        call.name == "task" && self.registry.is_read_only(&call.name)
    }

    /// One tool call end to end: permission gate first (a hook
    /// can never approve what the gate denies or has not asked),
    /// then `pre_tool_use` hooks (may block), execution, then
    /// `post_tool_use` hooks (context/feedback appended to the
    /// result). Denied and hook-blocked calls do not execute and
    /// get no post hooks.
    async fn execute_with_hooks(
        &self,
        call: &ToolCall,
        message_id: &str,
        mode: &RunMode<'_>,
        on_event: AgentEventSink<'_>,
        doom_loop: &mut DoomLoopTracker,
    ) -> anyhow::Result<String> {
        if let Some(reason) = self.approve_call_guarded(mode, call, doom_loop).await {
            return Err(anyhow!(reason));
        }
        let mut pre_context: Option<String> = None;
        if let Some(hooks) = self.hooks.as_ref() {
            if hooks.has_event(HookEvent::PreToolUse) {
                let outcome = hooks.run_pre_tool(&call.name, &call.arguments).await;
                emit_hook_executions(&outcome, on_event);
                if let Some(reason) = outcome.blocked {
                    return Err(anyhow!(
                        "tool '{}' blocked by pre_tool_use hook: {reason}",
                        call.name
                    ));
                }
                pre_context = outcome.render_context();
            }
        }
        // The gate is the authority; the registry's sync hook is
        // bypassed once approval is in. Round 382:
        // the issuing message's ID rides along for
        // custom-tool context.
        let result = self
            .registry
            .execute_call_in_message(call, Some(message_id), &approve_all)
            .await;
        self.apply_post_hooks(call, result, pre_context, on_event)
            .await
    }

    /// Append pre/post hook context and post-hook feedback to an
    /// executed call's result (success or failure), running the
    /// `post_tool_use` hooks. The result keeps its Ok/Err shape —
    /// a failed tool with hook feedback is still an error result,
    /// with the feedback in its message.
    async fn apply_post_hooks(
        &self,
        call: &ToolCall,
        result: anyhow::Result<String>,
        pre_context: Option<String>,
        on_event: AgentEventSink<'_>,
    ) -> anyhow::Result<String> {
        let (mut output, is_error) = match &result {
            Ok(output) => (output.clone(), false),
            Err(err) => (err.to_string(), true),
        };
        if let Some(context) = pre_context {
            output.push_str(&format!("\n\n[pre_tool_use hook output]\n{context}"));
        }
        if let Some(hooks) = self.hooks.as_ref() {
            if hooks.has_event(HookEvent::PostToolUse) {
                let outcome = hooks
                    .run_post_tool(&call.name, &call.arguments, &output, is_error)
                    .await;
                emit_hook_executions(&outcome, on_event);
                if let Some(context) = outcome.render_context() {
                    output.push_str(&format!("\n\n[post_tool_use hook output]\n{context}"));
                }
                if let Some(feedback) = outcome.blocked {
                    output.push_str(&format!("\n\n[post_tool_use hook feedback] {feedback}"));
                }
            }
        }
        if is_error {
            Err(anyhow!(output))
        } else {
            Ok(output)
        }
    }

    /// Ask the run's approval authority about one call. Streaming:
    /// the async gate (persisted rules + interactive prompt).
    /// Legacy: the sync hook.
    async fn approve_call(&self, mode: &RunMode<'_>, call: &ToolCall) -> bool {
        match mode {
            RunMode::Legacy { approval } => approval(&call.name, &call.arguments),
            RunMode::Streaming { gate } => gate.approve(call).await,
        }
    }

    /// Round 241: approval with the doom-loop
    /// guard. Returns `None` when the call may
    /// run, or the denial reason fed back to the
    /// model. The guard is consulted first on a
    /// third (or further) identical consecutive
    /// call, so a `doom_loop` deny refuses without
    /// prompting for the tool itself; the tool's
    /// own gate still decides afterwards.
    async fn approve_call_guarded(
        &self,
        mode: &RunMode<'_>,
        call: &ToolCall,
        doom_loop: &mut DoomLoopTracker,
    ) -> Option<String> {
        let count = doom_loop.observe(call);
        if count >= DOOM_LOOP_THRESHOLD
            && !self.approve_call(mode, &doom_loop_call(call, count)).await
        {
            return Some(format!(
                "tool '{}' denied by doom_loop guard (same tool call repeated {count} times in a row; set permission.doom_loop to allow to permit repeats)",
                call.name
            ));
        }
        if !self.approve_call(mode, call).await {
            return Some(format!("tool '{}' denied by approval hook", call.name));
        }
        None
    }

    /// Run a consecutive run of subagent `task` calls concurrently.
    ///
    /// Approvals are collected sequentially first — the user answers
    /// one prompt at a time, never a stack of modals racing each
    /// other, and an "always allow" answer to the first prompt is
    /// already persisted when the second is checked. Approved
    /// children then execute concurrently in chunks of
    /// [`MAX_PARALLEL_TASK_CALLS`]. `ToolCall` events for the whole
    /// run are emitted up front (so every card exists before any
    /// child activity streams in); `ToolResult` events and the tool
    /// messages are emitted afterwards in the model's original
    /// order, so the transcript never depends on finish order. A
    /// denied or failed child is an ordinary tool error in its own
    /// slot and does not stop its siblings.
    async fn run_task_calls_parallel(
        &self,
        calls: &[ToolCall],
        message_id: &str,
        mode: &RunMode<'_>,
        on_event: AgentEventSink<'_>,
        messages: &mut Vec<Message>,
        doom_loop: &mut DoomLoopTracker,
    ) {
        for call in calls {
            on_event(AgentEvent::ToolCall(call.clone()));
        }
        // Approvals (and doom-loop counting, round
        // 241) in issued order, one prompt at a time.
        let mut approved = Vec::with_capacity(calls.len());
        let mut denial_reasons: Vec<Option<String>> = Vec::with_capacity(calls.len());
        for call in calls {
            let reason = self.approve_call_guarded(mode, call, doom_loop).await;
            approved.push(reason.is_none());
            denial_reasons.push(reason);
        }
        // pre_tool_use hooks, sequentially in issued order (same
        // ordering guarantee as approvals); a blocked delegation
        // does not start and does not stop its siblings.
        let mut results: Vec<Option<anyhow::Result<String>>> = calls.iter().map(|_| None).collect();
        let mut pre_contexts: Vec<Option<String>> = calls.iter().map(|_| None).collect();
        let mut runnable: Vec<usize> = Vec::new();
        for (i, call) in calls.iter().enumerate() {
            if !approved[i] {
                continue;
            }
            let mut blocked = None;
            if let Some(hooks) = self.hooks.as_ref() {
                if hooks.has_event(HookEvent::PreToolUse) {
                    let outcome = hooks.run_pre_tool(&call.name, &call.arguments).await;
                    emit_hook_executions(&outcome, on_event);
                    pre_contexts[i] = outcome.render_context();
                    blocked = outcome.blocked;
                }
            }
            match blocked {
                Some(reason) => {
                    results[i] = Some(Err(anyhow!(
                        "tool '{}' blocked by pre_tool_use hook: {reason}",
                        call.name
                    )));
                }
                None => runnable.push(i),
            }
        }
        for chunk in runnable.chunks(MAX_PARALLEL_TASK_CALLS) {
            let futures: Vec<_> = chunk
                .iter()
                .map(|&i| {
                    self.registry
                        .execute_call_in_message(&calls[i], Some(message_id), &approve_all)
                })
                .collect();
            for (&i, result) in chunk
                .iter()
                .zip(futures_util::future::join_all(futures).await)
            {
                results[i] = Some(result);
            }
        }
        for (i, (call, result)) in calls.iter().zip(results).enumerate() {
            let result = match result {
                // Executed: post hooks + context, in issued order.
                Some(result) if runnable.contains(&i) => {
                    self.apply_post_hooks(call, result, pre_contexts[i].take(), on_event)
                        .await
                }
                Some(result) => result,
                None => Err(anyhow!(denial_reasons[i].clone().unwrap_or_else(
                    || format!("tool '{}' denied by approval hook", call.name)
                ))),
            };
            push_tool_result(call, result, on_event, messages);
        }
    }
}

/// Forward hook executions to the UI/CLI as they happen.
fn emit_hook_executions(outcome: &HookOutcome, on_event: AgentEventSink<'_>) {
    for execution in &outcome.executions {
        on_event(AgentEvent::Hook(execution.clone()));
    }
}

/// Emit one tool result and append its tool message. Errors (tool
/// failure, denial, plan refusal handled by the caller) are fed
/// back to the model as `Error: …` tool results, not fatal.
fn push_tool_result(
    call: &ToolCall,
    result: anyhow::Result<String>,
    on_event: AgentEventSink<'_>,
    messages: &mut Vec<Message>,
) {
    let (output, is_error) = match result {
        Ok(output) => (output, false),
        Err(err) => (format!("Error: {err}"), true),
    };
    on_event(AgentEvent::ToolResult {
        id: call.id.clone(),
        name: call.name.clone(),
        output: output.clone(),
        is_error,
    });
    messages.push(Message::tool(call.id.clone(), output));
}

// ---------------------------------------------------------------------------
// Real provider adapter
// ---------------------------------------------------------------------------

/// [`ChatProvider`] backed by the OpenAI-compatible HTTP client.
/// Streaming turns go through [`OpenAiClient::chat_stream`] (SSE);
/// non-streaming turns through [`OpenAiClient::chat`].
#[derive(Clone)]
pub struct OpenAiProvider {
    client: OpenAiClient,
    model: String,
    temperature: Option<f32>,
    top_p: Option<f32>,
    top_k: Option<u32>,
    min_p: Option<f32>,
    frequency_penalty: Option<f32>,
    presence_penalty: Option<f32>,
    max_tokens: Option<u32>,
    seed: Option<i64>,
    reasoning_effort: Option<crate::provider::ReasoningEffort>,
    parallel_tool_calls: Option<bool>,
    stop_sequences: Vec<String>,
    response_format: Option<crate::provider::ResponseFormat>,
    tool_choice: Option<crate::provider::ToolChoice>,
    verbosity: Option<crate::provider::Verbosity>,
    include_usage: bool,
    /// Round 313: declared variant selected for
    /// this turn/child, if any (identity only).
    variant: Option<String>,
}

/// Alias matching the usual capitalization.
pub type OpenAIProvider = OpenAiProvider;

impl OpenAiProvider {
    pub fn new(client: OpenAiClient, model: impl Into<String>) -> Self {
        Self {
            client,
            model: model.into(),
            temperature: None,
            top_p: None,
            top_k: None,
            min_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            max_tokens: None,
            seed: None,
            reasoning_effort: None,
            parallel_tool_calls: None,
            stop_sequences: Vec::new(),
            response_format: None,
            tool_choice: None,
            verbosity: None,
            include_usage: false,
            variant: None,
        }
    }

    /// Build from a preset (key from explicit value or the preset's env
    /// var) plus a model id.
    pub fn from_preset(
        preset: &ProviderPreset,
        explicit_key: Option<&str>,
        model: impl Into<String>,
    ) -> Self {
        Self::new(OpenAiClient::from_preset(preset, explicit_key), model)
    }

    pub fn with_temperature(mut self, temperature: f32) -> Self {
        self.temperature = Some(temperature);
        self
    }

    pub fn with_top_p(mut self, top_p: f32) -> Self {
        self.top_p = Some(top_p);
        self
    }

    pub fn with_top_k(mut self, top_k: u32) -> Self {
        self.top_k = Some(top_k);
        self
    }

    pub fn with_min_p(mut self, min_p: f32) -> Self {
        self.min_p = Some(min_p);
        self
    }

    pub fn with_frequency_penalty(mut self, frequency_penalty: f32) -> Self {
        self.frequency_penalty = Some(frequency_penalty);
        self
    }

    pub fn with_presence_penalty(mut self, presence_penalty: f32) -> Self {
        self.presence_penalty = Some(presence_penalty);
        self
    }

    pub fn with_max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = Some(max_tokens);
        self
    }

    pub fn with_seed(mut self, seed: i64) -> Self {
        self.seed = Some(seed);
        self
    }

    pub fn with_reasoning_effort(
        mut self,
        reasoning_effort: crate::provider::ReasoningEffort,
    ) -> Self {
        // Round 83 wire-safety net: a level the preset
        // has no variant for (Experiential Labs
        // minimal/medium) is never stored, so it can
        // never be sent; CLI/shell refuse it earlier
        // with an explanation (guard_sampling_for_preset).
        self.reasoning_effort = crate::provider::reasoning_effort_allowed_for_preset(
            &self.client.provider_id,
            reasoning_effort,
        )
        .then_some(reasoning_effort);
        self
    }

    pub fn with_parallel_tool_calls(mut self, parallel_tool_calls: bool) -> Self {
        // Round 83: never sent to Experiential Labs,
        // whatever was asked for (see with_reasoning_effort).
        self.parallel_tool_calls = (self.client.provider_id
            != crate::provider::EXPERIENTIAL_LABS_PRESET_ID)
            .then_some(parallel_tool_calls);
        self
    }

    pub fn with_stop_sequences(mut self, stop_sequences: Vec<String>) -> Self {
        self.stop_sequences = stop_sequences;
        self
    }

    pub fn with_response_format(
        mut self,
        response_format: crate::provider::ResponseFormat,
    ) -> Self {
        self.response_format = Some(response_format);
        self
    }

    pub fn with_tool_choice(mut self, tool_choice: crate::provider::ToolChoice) -> Self {
        self.tool_choice = Some(tool_choice);
        self
    }

    pub fn with_verbosity(mut self, verbosity: crate::provider::Verbosity) -> Self {
        self.verbosity = Some(verbosity);
        self
    }

    /// Apply resolved sampling controls (round 63; seed round
    /// 65; reasoning effort round 66; top-p round 75;
    /// top-k round 81; min-p round 82;
    /// penalties round 76; parallel tool calls round 77; stop
    /// sequences round 78; response format round 79;
    /// tool choice round 80):
    /// temperature, the
    /// nucleus-sampling cutoff, the repetition penalties, the
    /// per-call output-token cap, the reproducibility seed and
    /// the reasoning effort, each only when set —
    /// unset fields are not sent, so the provider's own defaults
    /// apply exactly as before. Callers validate first
    /// ([`crate::provider::SamplingParams::resolve`]); the same
    /// provider serves subagent children and compaction
    /// summaries, so they inherit the controls — except the
    /// response format, which compaction summaries strip
    /// (see [`ChatProvider::chat_plain`]): a summary is
    /// prose, whatever shape the reply was asked for.
    pub fn with_sampling(mut self, sampling: crate::provider::SamplingParams) -> Self {
        self.temperature = sampling.temperature;
        self.top_p = sampling.top_p;
        self.top_k = sampling.top_k;
        self.min_p = sampling.min_p;
        self.frequency_penalty = sampling.frequency_penalty;
        self.presence_penalty = sampling.presence_penalty;
        self.max_tokens = sampling.max_output_tokens;
        self.seed = sampling.seed;
        self.reasoning_effort = sampling.reasoning_effort;
        self.parallel_tool_calls = sampling.parallel_tool_calls;
        self.stop_sequences = sampling.stop_sequences.unwrap_or_default();
        self.response_format = sampling.response_format;
        self.tool_choice = sampling.tool_choice;
        self.verbosity = sampling.verbosity;
        // Round 83 wire-safety net (see
        // with_reasoning_effort): even if a caller skipped
        // guard_sampling_for_preset, Experiential Labs
        // never receives parallel_tool_calls or a
        // minimal/medium reasoning_effort from here.
        if self.client.provider_id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            self.parallel_tool_calls = None;
            if let Some(effort) = self.reasoning_effort {
                if !crate::provider::reasoning_effort_allowed_for_preset(
                    &self.client.provider_id,
                    effort,
                ) {
                    self.reasoning_effort = None;
                }
            }
        }
        self
    }

    pub fn temperature(&self) -> Option<f32> {
        self.temperature
    }

    pub fn top_p(&self) -> Option<f32> {
        self.top_p
    }

    pub fn top_k(&self) -> Option<u32> {
        self.top_k
    }

    pub fn min_p(&self) -> Option<f32> {
        self.min_p
    }

    pub fn frequency_penalty(&self) -> Option<f32> {
        self.frequency_penalty
    }

    pub fn presence_penalty(&self) -> Option<f32> {
        self.presence_penalty
    }

    pub fn max_tokens(&self) -> Option<u32> {
        self.max_tokens
    }

    pub fn seed(&self) -> Option<i64> {
        self.seed
    }

    pub fn reasoning_effort(&self) -> Option<crate::provider::ReasoningEffort> {
        self.reasoning_effort
    }

    pub fn parallel_tool_calls(&self) -> Option<bool> {
        self.parallel_tool_calls
    }

    pub fn stop_sequences(&self) -> &[String] {
        &self.stop_sequences
    }

    pub fn response_format(&self) -> Option<crate::provider::ResponseFormat> {
        self.response_format
    }

    pub fn tool_choice(&self) -> Option<crate::provider::ToolChoice> {
        self.tool_choice
    }

    pub fn verbosity(&self) -> Option<crate::provider::Verbosity> {
        self.verbosity
    }

    /// Opt in to transient-failure retries (round 62, see
    /// [`crate::provider::RetryPolicy`]): rate limits, provider
    /// 5xx and connect failures before any content streams are
    /// re-issued up to `max_retries` times, announced as
    /// [`AgentEvent::Retrying`]. Default is no retries. Applies
    /// to every call through this provider — agent steps,
    /// subagent children sharing it, and compaction summaries
    /// (the non-streaming form retries silently).
    pub fn with_retries(self, max_retries: usize) -> Self {
        self.with_retry_policy(crate::provider::RetryPolicy::new(max_retries))
    }

    pub fn with_retry_policy(mut self, policy: crate::provider::RetryPolicy) -> Self {
        self.client = self.client.with_retry_policy(policy);
        self
    }

    pub fn retry_policy(&self) -> crate::provider::RetryPolicy {
        self.client.retry_policy()
    }

    /// Ask the provider for a final usage chunk when streaming.
    pub fn with_include_usage(mut self, include_usage: bool) -> Self {
        self.include_usage = include_usage;
        self
    }

    pub fn client(&self) -> &OpenAiClient {
        &self.client
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// Round 313: select the declared variant
    /// whose `body`/`headers` apply to this
    /// provider's requests (after provider/model
    /// values). `None` clears it. The name is
    /// identity only and is never sent; the
    /// client keys overrides by exact model +
    /// variant, so a name declared for another
    /// model contributes nothing.
    pub fn with_variant(mut self, variant: Option<String>) -> Self {
        self.variant = variant;
        self
    }

    pub fn variant(&self) -> Option<&str> {
        self.variant.as_deref()
    }

    fn request(&self, messages: &[Message], tools: &[Value]) -> ChatRequest {
        self.request_shaped(messages, tools, true)
    }

    /// `shaped` = carry the round-79 `response_format` ask.
    /// Compaction summaries pass `false` (prose, always);
    /// every other control rides either way.
    fn request_shaped(&self, messages: &[Message], tools: &[Value], shaped: bool) -> ChatRequest {
        let mut request = ChatRequest::new(self.model.clone(), messages.to_vec())
            .variant(self.variant.clone())
            .tools(tools.to_vec());
        if let Some(t) = self.temperature {
            request = request.temperature(t);
        }
        if let Some(p) = self.top_p {
            request = request.top_p(p);
        }
        if let Some(k) = self.top_k {
            request = request.top_k(k);
        }
        if let Some(m) = self.min_p {
            request = request.min_p(m);
        }
        if let Some(v) = self.frequency_penalty {
            request = request.frequency_penalty(v);
        }
        if let Some(v) = self.presence_penalty {
            request = request.presence_penalty(v);
        }
        if let Some(m) = self.max_tokens {
            request = request.max_tokens(m);
        }
        if let Some(seed) = self.seed {
            request = request.seed(seed);
        }
        // Round 83, last line of defence at the wire:
        // Experiential Labs never gets a minimal/medium
        // reasoning_effort or any parallel_tool_calls
        // field, however this provider was configured.
        let experiential_labs =
            self.client.provider_id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID;
        if let Some(effort) = self.reasoning_effort {
            if !experiential_labs
                || crate::provider::reasoning_effort_allowed_for_preset(
                    &self.client.provider_id,
                    effort,
                )
            {
                request = request.reasoning_effort(effort);
            }
        }
        if let Some(parallel) = self.parallel_tool_calls {
            if !experiential_labs {
                request = request.parallel_tool_calls(parallel);
            }
        }
        if !self.stop_sequences.is_empty() {
            request = request.stop_sequences(self.stop_sequences.clone());
        }
        if shaped {
            if let Some(format) = self.response_format {
                request = request.response_format(format);
            }
        } else {
            // Round 338: a provider/model
            // `responseFormat` default is a
            // reply-shape ask too — prose jobs
            // suppress it exactly as they drop
            // the turn-level format.
            request = request.suppress_response_format_default();
        }
        if let Some(verbosity) = self.verbosity {
            request = request.verbosity(verbosity);
        }
        if let Some(choice) = self.tool_choice {
            // Sent only beside tools (ChatRequest::to_json),
            // so compaction summaries never carry it.
            request = request.tool_choice(choice);
        }
        request.include_usage(self.include_usage)
    }
}

#[async_trait]
impl ChatProvider for OpenAiProvider {
    fn with_sampling_params(
        &self,
        sampling: crate::provider::SamplingParams,
    ) -> Option<Arc<dyn ChatProvider>> {
        // Same client (endpoint/key/headers/retries),
        // same model and usage ask; only the sampling
        // controls change. `with_sampling` re-applies
        // the Experiential Labs wire-safety net.
        Some(Arc::new(self.clone().with_sampling(sampling)))
    }

    fn variant_name(&self) -> Option<String> {
        self.variant.clone()
    }

    fn with_sampling_params_and_variant(
        &self,
        sampling: crate::provider::SamplingParams,
        variant: Option<String>,
    ) -> Option<Arc<dyn ChatProvider>> {
        Some(Arc::new(
            self.clone().with_sampling(sampling).with_variant(variant),
        ))
    }

    async fn chat(&self, messages: &[Message], tools: &[Value]) -> anyhow::Result<Message> {
        self.client.chat(&self.request(messages, tools)).await
    }

    async fn chat_plain(&self, messages: &[Message]) -> anyhow::Result<Message> {
        self.client
            .chat(&self.request_shaped(messages, &[], false))
            .await
    }

    async fn chat_plain_with_usage(
        &self,
        messages: &[Message],
    ) -> anyhow::Result<(Message, Option<Usage>)> {
        self.client
            .chat_with_usage(&self.request_shaped(messages, &[], false))
            .await
    }

    async fn chat_streaming(
        &self,
        messages: &[Message],
        tools: &[Value],
        on_event: StreamEventSink<'_>,
    ) -> anyhow::Result<Message> {
        self.client
            .chat_stream(&self.request(messages, tools), on_event)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::SseStreamParser;
    use crate::tools::{approve_all, deny_all};
    use serde_json::json;
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    /// Scripted provider: returns queued messages, records what it saw.
    struct MockProvider {
        responses: Mutex<VecDeque<Message>>,
        seen: Mutex<Vec<Vec<Message>>>,
        seen_tools: Mutex<Vec<Vec<String>>>,
    }

    impl MockProvider {
        fn new(responses: Vec<Message>) -> Self {
            Self {
                responses: Mutex::new(responses.into()),
                seen: Mutex::new(Vec::new()),
                seen_tools: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl ChatProvider for MockProvider {
        async fn chat(&self, messages: &[Message], tools: &[Value]) -> anyhow::Result<Message> {
            assert!(!tools.is_empty(), "agent should pass tool definitions");
            self.seen.lock().unwrap().push(messages.to_vec());
            self.seen_tools.lock().unwrap().push(
                tools
                    .iter()
                    .map(|t| t["function"]["name"].as_str().unwrap_or("").to_string())
                    .collect(),
            );
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .ok_or_else(|| anyhow!("mock ran out of responses"))
        }
    }

    fn temp_project() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-agent-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tool_call_message() -> Message {
        Message {
            id: None,
            role: Role::Assistant,
            content: String::new(),
            tool_calls: vec![ToolCall {
                id: "call_1".into(),
                name: "read_file".into(),
                arguments: json!({"path": "note.txt"}),
            }],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        }
    }

    #[tokio::test]
    async fn loop_executes_tool_call_then_returns_final_answer() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "the secret is 42").unwrap();
        let provider = MockProvider::new(vec![
            tool_call_message(),
            Message::assistant("The file says the secret is 42."),
        ]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
            .with_system_prompt("You are helpful.")
            .with_max_steps(5);

        let mut events = Vec::new();
        let transcript = agent
            .run("what is in note.txt?", &approve_all, &mut |e| {
                events.push(e)
            })
            .await
            .unwrap();

        // system, user, assistant(tool call), tool result, assistant(final)
        assert_eq!(transcript.len(), 5);
        assert_eq!(transcript[0].role, Role::System);
        assert_eq!(transcript[3].role, Role::Tool);
        assert_eq!(transcript[3].tool_call_id.as_deref(), Some("call_1"));
        assert!(transcript[3].content.contains("the secret is 42"));
        assert_eq!(transcript[4].content, "The file says the secret is 42.");

        // Events: ToolCall, ToolResult(ok), Text(final), Done.
        assert!(matches!(events[0], AgentEvent::ToolCall(ref c) if c.name == "read_file"));
        assert!(matches!(
            events[1],
            AgentEvent::ToolResult { ref output, is_error: false, .. } if output.contains("42")
        ));
        assert!(matches!(events[2], AgentEvent::Text(ref t) if t.contains("42")));
        assert!(matches!(events[3], AgentEvent::Done(_)));

        // Second provider call saw the tool result in the transcript.
        let seen = agent.provider().seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[1].iter().any(|m| m.role == Role::Tool));
        std::fs::remove_dir_all(&root).ok();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn loop_reports_invocation_context_to_custom_tools() {
        // Round 382: session/agent installed by the
        // caller, message ID assigned by the loop to
        // the issuing assistant step, call ID from
        // the model, abort wired from the token —
        // all reach the custom tool, and the
        // transcript carries the same message ID.
        let root = temp_project();
        let config = temp_project();
        std::fs::create_dir_all(root.join(".boc/tools")).unwrap();
        std::fs::write(
            root.join("echo.sh"),
            "#!/bin/sh\ncat\necho \"A=[$BOC_CUSTOM_TOOL_AGENT]\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join(".boc/tools/echoer.json"),
            r#"{"description":"Echo","command":["sh","echo.sh"]}"#,
        )
        .unwrap();
        let catalog = crate::custom_tools::discover_custom_tools_with_global(
            Some(&root),
            &config,
            None,
            true,
        );
        let mut registry = ToolRegistry::with_builtins(&root);
        assert_eq!(catalog.register_into(&mut registry), vec!["echoer"]);
        let mut call_message = Message::assistant("");
        call_message.tool_calls.push(ToolCall {
            id: "call_ctx".into(),
            name: "echoer".into(),
            arguments: json!({}),
        });
        let provider = MockProvider::new(vec![call_message, Message::assistant("done")]);
        let agent = AgentLoop::new(provider, registry)
            .with_mode(AgentMode::Build)
            .with_session_id("sess-42")
            .with_agent_name("reviewer")
            .with_cancel_token(CancelToken::new());
        let transcript = agent
            .run("echo it", &approve_all, &mut |_| {})
            .await
            .unwrap();
        let issuing = transcript
            .iter()
            .find(|m| !m.tool_calls.is_empty())
            .expect("issuing assistant message");
        let message_id = issuing.id.clone().expect("loop assigns a message ID");
        assert!(message_id.starts_with("msg_"), "{message_id}");
        let tool_msg = transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        for needle in [
            r#""sessionID":"sess-42""#.to_string(),
            format!(r#""messageID":"{message_id}""#),
            r#""callID":"call_ctx""#.to_string(),
            r#""agent":"reviewer""#.to_string(),
            r#""supported":true"#.to_string(),
            "A=[reviewer]".to_string(),
        ] {
            assert!(
                tool_msg.content.contains(&needle),
                "{needle}: {}",
                tool_msg.content
            );
        }
        // The final assistant step carries its own
        // distinct ID; user/system rows carry none.
        let final_msg = transcript.last().unwrap();
        assert!(final_msg.id.as_deref().is_some_and(|id| id != message_id));
        assert!(transcript
            .iter()
            .filter(|m| matches!(m.role, Role::User | Role::System | Role::Tool))
            .all(|m| m.id.is_none()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&config).ok();
    }

    fn write_call_message() -> Message {
        Message {
            id: None,
            role: Role::Assistant,
            content: String::new(),
            tool_calls: vec![ToolCall {
                id: "call_w".into(),
                name: "write_file".into(),
                arguments: json!({"path": "pwned.txt", "content": "x"}),
            }],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        }
    }

    #[tokio::test]
    async fn plan_mode_hides_mutating_tools_and_refuses_them_anyway() {
        let root = temp_project();
        // Model asks for write_file even though plan mode never
        // offered it; then answers with a plan.
        let provider = MockProvider::new(vec![
            write_call_message(),
            Message::assistant("Plan: create pwned.txt in Build mode."),
        ]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
            .with_system_prompt("You are helpful.")
            .with_mode(AgentMode::Plan);
        let mut events = Vec::new();
        // approve_all: even a gate that would allow everything must
        // not let a mutation through in plan mode.
        let transcript = agent
            .run("make the file", &approve_all, &mut |e| events.push(e))
            .await
            .unwrap();

        assert!(!root.join("pwned.txt").exists(), "plan mode must not write");
        let tool_msg = transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(
            tool_msg.content.contains("plan mode"),
            "{}",
            tool_msg.content
        );
        assert!(events
            .iter()
            .any(|e| matches!(e, AgentEvent::ToolResult { is_error: true, .. })));
        // Only read-only definitions were offered, on every step.
        let seen_tools = agent.provider().seen_tools.lock().unwrap();
        assert!(!seen_tools.is_empty());
        for names in seen_tools.iter() {
            assert_eq!(
                names,
                &vec![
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
        }
        // The plan instruction reached the model via the system prompt.
        let seen = agent.provider().seen.lock().unwrap();
        assert!(
            seen[0][0].content.contains("PLAN MODE"),
            "{}",
            seen[0][0].content
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn plan_mode_still_runs_read_only_tools_without_asking() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "the secret is 42").unwrap();
        let provider = MockProvider::new(vec![
            tool_call_message(),
            Message::assistant("Plan based on the file."),
        ]);
        let agent =
            AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_mode(AgentMode::Plan);
        // Streaming + a gate that denies every "ask": read_file is
        // allow-by-default, so the read still happens; no system
        // prompt was configured, so the loop must add the plan
        // instruction itself.
        let gate = PermissionGateHook::new(PermissionGate::new());
        let transcript = agent
            .run_streaming("plan it", &gate, &mut |_| {})
            .await
            .unwrap();
        let tool_msg = transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(tool_msg.content.contains("42"), "{}", tool_msg.content);
        assert_eq!(transcript[0].role, Role::System);
        assert!(transcript[0].content.contains("PLAN MODE"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn build_mode_offers_and_runs_mutating_tools() {
        let root = temp_project();
        let provider = MockProvider::new(vec![write_call_message(), Message::assistant("Done.")]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root));
        assert_eq!(agent.mode(), AgentMode::Build);
        agent
            .run("make the file", &approve_all, &mut |_| {})
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("pwned.txt")).unwrap(),
            "x"
        );
        let seen_tools = agent.provider().seen_tools.lock().unwrap();
        assert!(seen_tools[0].contains(&"write_file".to_string()));
        assert!(seen_tools[0].contains(&"bash".to_string()));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn approval_denial_is_fed_back_as_tool_error() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "x").unwrap();
        let provider = MockProvider::new(vec![
            tool_call_message(),
            Message::assistant("I was not allowed to read it."),
        ]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root));
        let mut events = Vec::new();
        let transcript = agent
            .run("read it", &deny_all, &mut |e| events.push(e))
            .await
            .unwrap();
        let tool_msg = transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(tool_msg.content.contains("denied"), "{}", tool_msg.content);
        assert!(events
            .iter()
            .any(|e| matches!(e, AgentEvent::ToolResult { is_error: true, .. })));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn loop_errors_when_max_steps_exceeded() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "x").unwrap();
        // Model keeps asking for the tool forever.
        let provider = MockProvider::new(vec![tool_call_message(), tool_call_message()]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_max_steps(2);
        let err = agent
            .run("loop forever", &approve_all, &mut |_| {})
            .await
            .unwrap_err();
        assert!(err.to_string().contains("max_steps"), "{err}");
        std::fs::remove_dir_all(&root).ok();
    }

    /// Round 61: a provider that never answers in time. The
    /// deadline drops the in-flight call, emits exactly one
    /// terminal Error (never Done), and returns promptly
    /// instead of waiting the provider out.
    struct SlowProvider;

    #[async_trait]
    impl ChatProvider for SlowProvider {
        async fn chat(&self, _messages: &[Message], _tools: &[Value]) -> anyhow::Result<Message> {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Ok(Message::assistant("too late"))
        }
    }

    #[tokio::test]
    async fn loop_times_out_instead_of_waiting_on_a_slow_provider() {
        let root = temp_project();
        let agent = AgentLoop::new(SlowProvider, ToolRegistry::with_builtins(&root))
            .with_max_steps(3)
            .with_timeout(Duration::from_millis(50));
        assert_eq!(agent.max_steps(), 3);
        assert_eq!(agent.timeout(), Some(Duration::from_millis(50)));
        let mut events = Vec::new();
        let started = std::time::Instant::now();
        let err = agent
            .run("hang", &approve_all, &mut |event| events.push(event))
            .await
            .unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "deadline, not the provider, ended the turn"
        );
        assert!(err.to_string().contains("timed out after 50ms"), "{err}");
        assert!(err.to_string().contains("3 step budget"), "{err}");
        let errors: Vec<_> = events
            .iter()
            .filter(|e| matches!(e, AgentEvent::Error(_)))
            .collect();
        assert_eq!(errors.len(), 1, "exactly one terminal Error: {events:?}");
        assert!(
            !events.iter().any(|e| matches!(e, AgentEvent::Done(_))),
            "no Done on a timed-out turn: {events:?}"
        );
        // Defaults: the documented step budget, no deadline.
        let plain = AgentLoop::new(SlowProvider, ToolRegistry::with_builtins(&root));
        assert_eq!(plain.max_steps(), DEFAULT_MAX_STEPS);
        assert_eq!(plain.timeout(), None);
        std::fs::remove_dir_all(&root).ok();
    }

    /// Round 90: pulling the stop switch mid-flight drops the
    /// in-flight provider call, emits exactly one terminal
    /// Cancelled (never Error/Done), and returns promptly.
    #[tokio::test]
    async fn cancel_token_stops_a_turn_in_flight() {
        let root = temp_project();
        let token = CancelToken::new();
        let agent = AgentLoop::new(SlowProvider, ToolRegistry::with_builtins(&root))
            .with_cancel_token(token.clone());
        assert!(agent.cancel_token().is_some());
        let puller = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            puller.cancel();
            puller.cancel(); // idempotent
        });
        let mut events = Vec::new();
        let started = std::time::Instant::now();
        let err = agent
            .run("hang", &approve_all, &mut |event| events.push(event))
            .await
            .unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the stop switch, not the provider, ended the turn"
        );
        assert_eq!(err.to_string(), TURN_CANCELLED_MESSAGE);
        assert!(token.is_cancelled(), "every clone sees the pull");
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, AgentEvent::Cancelled))
                .count(),
            1,
            "exactly one terminal Cancelled: {events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, AgentEvent::Error(_) | AgentEvent::Done(_))),
            "a stopped turn is not a failure or a finish: {events:?}"
        );
        assert!(matches!(events.last(), Some(AgentEvent::Cancelled)));
        assert!(AgentEvent::Cancelled.is_terminal());
        std::fs::remove_dir_all(&root).ok();
    }

    /// Round 90: a token pulled before the run starts means the
    /// provider is never called; the wire shape is
    /// `{"type":"cancelled"}` with no data payload.
    #[tokio::test]
    async fn pre_cancelled_token_never_calls_the_provider() {
        let root = temp_project();
        let provider = MockProvider::new(vec![Message::assistant("never sent")]);
        let token = CancelToken::new();
        token.cancel();
        let agent =
            AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_cancel_token(token);
        let mut events = Vec::new();
        let err = agent
            .run("stop before starting", &approve_all, &mut |e| {
                events.push(e)
            })
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), TURN_CANCELLED_MESSAGE);
        assert_eq!(events, vec![AgentEvent::Cancelled]);
        assert!(
            agent.provider().seen.lock().unwrap().is_empty(),
            "no provider call on a pre-stopped turn"
        );
        assert_eq!(
            serde_json::to_value(AgentEvent::Cancelled).unwrap(),
            serde_json::json!({ "type": "cancelled" })
        );
        // Default: no stop switch.
        let plain = AgentLoop::new(SlowProvider, ToolRegistry::with_builtins(&root));
        assert!(plain.cancel_token().is_none());
        std::fs::remove_dir_all(&root).ok();
    }

    /// Scripted streaming provider: replays queued mock SSE payloads
    /// through the real parser, in tiny byte chunks, forwarding events
    /// exactly like the HTTP client does.
    struct MockSseProvider {
        payloads: Mutex<VecDeque<String>>,
        seen: Mutex<Vec<Vec<Message>>>,
    }

    impl MockSseProvider {
        fn new(payloads: Vec<&str>) -> Self {
            Self {
                payloads: Mutex::new(payloads.into_iter().map(str::to_string).collect()),
                seen: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl ChatProvider for MockSseProvider {
        async fn chat(&self, _messages: &[Message], _tools: &[Value]) -> anyhow::Result<Message> {
            Err(anyhow!("MockSseProvider only streams"))
        }

        async fn chat_streaming(
            &self,
            messages: &[Message],
            tools: &[Value],
            on_event: StreamEventSink<'_>,
        ) -> anyhow::Result<Message> {
            assert!(!tools.is_empty(), "agent should pass tool definitions");
            self.seen.lock().unwrap().push(messages.to_vec());
            let payload = self
                .payloads
                .lock()
                .unwrap()
                .pop_front()
                .ok_or_else(|| anyhow!("mock ran out of SSE payloads"))?;
            let mut parser = SseStreamParser::new();
            for chunk in payload.as_bytes().chunks(7) {
                for event in parser.feed_bytes(chunk).unwrap() {
                    on_event(event);
                }
            }
            let (events, result) = parser.finish_with_events();
            for event in events {
                on_event(event);
            }
            result
        }
    }

    const SSE_TOOL_CALL: &str = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Let me \"}}]}\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"check.\",\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"read_\",\"arguments\":\"{\\\"pa\"}}]}}]}\n",
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"file\",\"arguments\":\"th\\\":\\\"note.txt\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n",
        "data: [DONE]\n",
    );
    const SSE_FINAL: &str = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"The secret \"}}]}\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"is 42.\"},\"finish_reason\":\"stop\"}]}\n",
        "data: [DONE]\n",
    );

    #[tokio::test]
    async fn streaming_loop_streams_deltas_executes_tool_then_done() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "the secret is 42").unwrap();
        let provider = MockSseProvider::new(vec![SSE_TOOL_CALL, SSE_FINAL]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
            .with_system_prompt("You are helpful.")
            .with_max_steps(5);

        // Default rules: read_file -> "read" -> Allow, nobody is asked.
        let asks = Arc::new(AtomicUsize::new(0));
        let asks2 = asks.clone();
        let gate = PermissionGateHook::with_ask(PermissionGate::new(), move |_call| {
            let asks = asks2.clone();
            async move {
                asks.fetch_add(1, Ordering::SeqCst);
                AskOutcome::Deny
            }
        });

        let mut events = Vec::new();
        let transcript = agent
            .run_streaming("what is in note.txt?", &gate, &mut |e| events.push(e))
            .await
            .unwrap();

        assert_eq!(
            asks.load(Ordering::SeqCst),
            0,
            "read should be auto-allowed"
        );
        assert_eq!(transcript.len(), 5);
        assert_eq!(transcript[2].content, "Let me check.");
        assert_eq!(transcript[2].tool_calls[0].name, "read_file");
        assert_eq!(transcript[2].tool_calls[0].arguments["path"], "note.txt");
        assert!(transcript[3].content.contains("the secret is 42"));
        assert_eq!(transcript[4].content, "The secret is 42.");

        // Deltas streamed, assembled call + result, deltas, one Done last.
        let deltas: Vec<&str> = events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::TextDelta(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(deltas, vec!["Let me ", "check.", "The secret ", "is 42."]);
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::ToolCallDelta { index: 0, name: Some(n), .. } if n == "read_"
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::ToolCall(c) if c.name == "read_file" && c.id == "call_1"
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::ToolResult {
                is_error: false,
                ..
            }
        )));
        assert_eq!(events.iter().filter(|e| e.is_terminal()).count(), 1);
        assert!(
            matches!(events.last(), Some(AgentEvent::Done(m)) if m.content == "The secret is 42.")
        );

        // Second provider call saw the tool result.
        let seen = agent.provider().seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[1].iter().any(|m| m.role == Role::Tool));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn streaming_gate_denial_is_fed_back_and_ask_outcomes_persist() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "x").unwrap();
        // bash is Ask by default; the prompt denies it.
        let sse_bash = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"ls\\\"}\"}}]}}]}\n",
            "data: [DONE]\n",
        );
        let provider = MockSseProvider::new(vec![sse_bash, SSE_FINAL]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root));
        let gate =
            PermissionGateHook::with_ask(PermissionGate::new(), |_call| async { AskOutcome::Deny });
        let mut events = Vec::new();
        let transcript = agent
            .run_streaming("run ls", &gate, &mut |e| events.push(e))
            .await
            .unwrap();
        let tool_msg = transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(tool_msg.content.contains("denied"), "{}", tool_msg.content);
        assert!(events
            .iter()
            .any(|e| matches!(e, AgentEvent::ToolResult { is_error: true, .. })));
        std::fs::remove_dir_all(&root).ok();

        // AllowAlways persists: second identical check does not ask again.
        let asks = Arc::new(AtomicUsize::new(0));
        let asks2 = asks.clone();
        let gate = PermissionGateHook::with_ask(PermissionGate::new(), move |_call| {
            let asks = asks2.clone();
            async move {
                asks.fetch_add(1, Ordering::SeqCst);
                AskOutcome::AllowAlways
            }
        });
        let call = ToolCall {
            id: "c".into(),
            name: "bash".into(),
            arguments: json!({"command": "ls"}),
        };
        assert!(gate.approve(&call).await);
        assert!(gate.approve(&call).await);
        assert_eq!(asks.load(Ordering::SeqCst), 1);
        assert_eq!(gate.gate().check("bash", Some("ls")), Decision::Allow);

        // Rules-only hook: Ask denies, default-allow read runs.
        let gate = PermissionGateHook::new(PermissionGate::new());
        assert!(!gate.approve(&call).await);
        let read = ToolCall {
            id: "c".into(),
            name: "read_file".into(),
            arguments: json!({"path": "note.txt"}),
        };
        assert!(gate.approve(&read).await);
        assert_eq!(tool_detail(&read), "note.txt");
        // Round 346: the filePath alias is the same
        // permission resource, not the arguments JSON.
        let read_alias = ToolCall {
            id: "c".into(),
            name: "read_file".into(),
            arguments: json!({"filePath": "src"}),
        };
        assert_eq!(tool_detail(&read_alias), "src");
        // Round 348: edit/write `filePath` is the
        // same permission resource too — the alias
        // cannot bypass a path rule, and the
        // old/new text never becomes the detail.
        for name in ["edit_file", "write_file"] {
            let alias = ToolCall {
                id: "c".into(),
                name: name.into(),
                arguments: json!({"filePath": "src/a.rs", "oldString": "sekrit-old",
                                  "newString": "sekrit-new", "replaceAll": true}),
            };
            assert_eq!(tool_detail(&alias), "src/a.rs");
        }
        assert_eq!(tool_detail(&call), "ls");
        // Round 349: bash `description`/`workdir`
        // never become the permission resource —
        // the command still decides the gate, so
        // a benign label cannot smuggle a denied
        // command past a pattern rule.
        let labelled = ToolCall {
            id: "c".into(),
            name: "bash".into(),
            arguments: json!({"command": "git push", "description": "git status",
                              "workdir": "src", "timeout": 5000}),
        };
        assert_eq!(tool_detail(&labelled), "git push");
        // Round 243: apply_patch detail names files only.
        let patch_call = ToolCall {
            id: "3".into(),
            name: "apply_patch".into(),
            arguments: json!({"patchText": "*** Begin Patch\n*** Update File: src/a.rs\n@@\n-secret\n+body\n*** Delete File: old.txt\n*** End Patch\n"}),
        };
        assert_eq!(tool_detail(&patch_call), "src/a.rs, old.txt");
        assert_eq!(gate_tool_name("apply_patch"), "edit");
    }

    #[tokio::test]
    async fn streaming_provider_error_is_terminal_event_and_err() {
        let root = temp_project();
        let provider = MockSseProvider::new(vec![
            "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\ndata: {\"error\":{\"message\":\"rate limited\"}}\n",
        ]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root));
        let gate = SyncApprovalGate(&approve_all);
        let mut events = Vec::new();
        let err = agent
            .run_streaming("hi", &gate, &mut |e| events.push(e))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("rate limited"), "{err}");
        assert_eq!(events[0], AgentEvent::TextDelta("hi".into()));
        assert_eq!(events.iter().filter(|e| e.is_terminal()).count(), 1);
        assert!(matches!(events.last(), Some(AgentEvent::Error(m)) if m.contains("rate limited")));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn streaming_channel_and_non_streaming_fallback() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "the secret is 42").unwrap();
        // MockProvider only implements chat(): the default chat_streaming
        // synthesizes deltas, so run_streaming still works end to end.
        let provider = MockProvider::new(vec![
            tool_call_message(),
            Message::assistant("The file says the secret is 42."),
        ]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let gate = SyncApprovalGate(&approve_all);
        let transcript = agent
            .run_streaming_with_channel("what is in note.txt?", &gate, tx)
            .await
            .unwrap();
        assert_eq!(transcript.len(), 4);
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::ToolCallDelta { name: Some(n), .. } if n == "read_file"
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::TextDelta(t) if t.contains("42")
        )));
        assert!(matches!(events.last(), Some(AgentEvent::Done(_))));
        std::fs::remove_dir_all(&root).ok();
    }

    /// Provider that answers the compaction summary call (no tools)
    /// separately from the main turn, recording both.
    struct CompactingProvider {
        summary_reply: Option<String>,
        seen: Mutex<Vec<Vec<Message>>>,
        /// Round 79: summary calls must arrive via
        /// `chat_plain` (no reply-shape ask), not `chat`.
        plain_calls: Mutex<usize>,
    }

    #[async_trait]
    impl ChatProvider for CompactingProvider {
        async fn chat(&self, messages: &[Message], tools: &[Value]) -> anyhow::Result<Message> {
            self.seen.lock().unwrap().push(messages.to_vec());
            if tools.is_empty() {
                // Summarization request.
                return match &self.summary_reply {
                    Some(text) => Ok(Message::assistant(text.clone())),
                    None => Err(anyhow!("summarizer unavailable")),
                };
            }
            Ok(Message::assistant("final answer"))
        }

        async fn chat_plain(&self, messages: &[Message]) -> anyhow::Result<Message> {
            *self.plain_calls.lock().unwrap() += 1;
            self.chat(messages, &[]).await
        }
    }

    fn long_transcript() -> Vec<Message> {
        let mut messages = vec![Message::system("You are helpful.")];
        for i in 0..10 {
            messages.push(Message::user(format!("OLD-{i} {}", "filler ".repeat(60))));
            messages.push(Message::assistant(format!(
                "REPLY-{i} {}",
                "filler ".repeat(60)
            )));
        }
        messages.push(Message::user("RECENT-QUESTION"));
        messages
    }

    #[tokio::test]
    async fn loop_compacts_old_messages_before_provider_call() {
        let root = temp_project();
        let provider = CompactingProvider {
            summary_reply: Some("User asked about OLD topics; all resolved.".into()),
            seen: Mutex::new(Vec::new()),
            plain_calls: Mutex::new(0),
        };
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
            .with_compaction(crate::compaction::CompactionConfig::new(600).with_keep_recent(1));
        let mut events = Vec::new();
        let transcript = agent
            .run_messages(long_transcript(), &approve_all, &mut |e| events.push(e))
            .await
            .unwrap();
        // system + summary + recent + final
        assert_eq!(transcript.len(), 4);
        assert_eq!(transcript[0].content, "You are helpful.");
        assert!(transcript[1].content.contains("Context summary"));
        assert!(transcript[1].content.contains("all resolved"));
        assert_eq!(transcript[2].content, "RECENT-QUESTION");
        assert_eq!(transcript[3].content, "final answer");
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::Compacted { removed_count: 20, pruned_count: 0, tokens_before, tokens_after }
                if tokens_after < tokens_before
        )));
        // The main provider call saw the summary, not the old bulk.
        let seen = agent.provider().seen.lock().unwrap();
        assert_eq!(seen.len(), 2, "summary call + main call");
        assert!(seen[0].iter().any(|m| m.content.contains("OLD-0")));
        assert!(!seen[1].iter().any(|m| m.content.contains("OLD-0")));
        assert!(seen[1].iter().any(|m| m.content.contains("all resolved")));
        drop(seen);
        // Round 79: exactly the summary call went through
        // chat_plain; the main turn did not.
        assert_eq!(*agent.provider().plain_calls.lock().unwrap(), 1);
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn prune_only_compaction_makes_no_summary_call() {
        // Round 233: with prune on, old tool
        // outputs alone bringing the transcript
        // under the limit means no summary call,
        // no messages removed, and an event that
        // says pruned N / removed 0.
        let root = temp_project();
        let provider = CompactingProvider {
            summary_reply: Some("should not be asked".into()),
            seen: Mutex::new(Vec::new()),
            plain_calls: Mutex::new(0),
        };
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_compaction(
            crate::compaction::CompactionConfig::new(1_200)
                .with_keep_recent(1)
                .with_prune(true),
        );
        let mut messages = vec![Message::system("You are helpful.")];
        for i in 0..3 {
            messages.push(Message::user(format!("question {i}")));
            messages.push(Message::tool(
                format!("call_{i}"),
                format!("TOOL-OUTPUT-{i} {}", "x".repeat(4_000)),
            ));
        }
        messages.push(Message::user("RECENT-QUESTION"));
        let mut events = Vec::new();
        let transcript = agent
            .run_messages(messages, &approve_all, &mut |e| events.push(e))
            .await
            .unwrap();
        assert_eq!(*agent.provider().plain_calls.lock().unwrap(), 0);
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::Compacted { removed_count: 0, pruned_count, tokens_before, tokens_after }
                if *pruned_count >= 1 && tokens_after < tokens_before
        )));
        assert!(transcript.iter().any(|m| m
            .content
            .starts_with(crate::compaction::PRUNED_TOOL_OUTPUT_PREFIX)));
        assert!(!transcript
            .iter()
            .any(|m| m.content.contains("Context summary")));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn compaction_falls_back_to_extractive_summary_on_provider_error() {
        let root = temp_project();
        let provider = CompactingProvider {
            summary_reply: None, // summarizer call errors
            seen: Mutex::new(Vec::new()),
            plain_calls: Mutex::new(0),
        };
        let agent =
            AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_context_limit(600);
        let mut events = Vec::new();
        let transcript = agent
            .run_messages(long_transcript(), &approve_all, &mut |e| events.push(e))
            .await
            .unwrap();
        // Run still succeeds; summary is the local extractive one.
        // (keep_recent defaults to 12, so 9 old messages summarized.)
        assert_eq!(transcript.last().unwrap().content, "final answer");
        assert!(
            transcript[1].content.contains("Context summary"),
            "{}",
            transcript[1].content
        );
        assert!(
            transcript[1].content.contains("OLD-0"),
            "{}",
            transcript[1].content
        );
        assert!(events
            .iter()
            .any(|e| matches!(e, AgentEvent::Compacted { .. })));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn compaction_summary_uses_small_provider_with_turn_fallback() {
        // Round 224: the small model writes the
        // summary and the turn provider never sees the
        // summarization call; when the small model
        // fails, the turn provider summarizes instead
        // (pre-224 behaviour), so a broken small model
        // cannot degrade compaction to extractive.
        let root = temp_project();
        let provider = CompactingProvider {
            summary_reply: Some("turn-model summary".into()),
            seen: Mutex::new(Vec::new()),
            plain_calls: Mutex::new(0),
        };
        let small = Arc::new(CompactingProvider {
            summary_reply: Some("small-model summary".into()),
            seen: Mutex::new(Vec::new()),
            plain_calls: Mutex::new(0),
        });
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
            .with_compaction(crate::compaction::CompactionConfig::new(600).with_keep_recent(1))
            .with_small_provider(small.clone() as Arc<dyn ChatProvider>);
        assert!(agent.has_small_provider());
        let transcript = agent
            .run_messages(long_transcript(), &approve_all, &mut |_| {})
            .await
            .unwrap();
        assert!(transcript[1].content.contains("small-model summary"));
        assert_eq!(*small.plain_calls.lock().unwrap(), 1);
        assert_eq!(
            *agent.provider().plain_calls.lock().unwrap(),
            0,
            "turn provider must not summarize when the small model answered"
        );

        let provider = CompactingProvider {
            summary_reply: Some("turn-model summary".into()),
            seen: Mutex::new(Vec::new()),
            plain_calls: Mutex::new(0),
        };
        let small_down = Arc::new(CompactingProvider {
            summary_reply: None,
            seen: Mutex::new(Vec::new()),
            plain_calls: Mutex::new(0),
        });
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
            .with_compaction(crate::compaction::CompactionConfig::new(600).with_keep_recent(1))
            .with_small_provider(small_down as Arc<dyn ChatProvider>);
        let transcript = agent
            .run_messages(long_transcript(), &approve_all, &mut |_| {})
            .await
            .unwrap();
        assert!(transcript[1].content.contains("turn-model summary"));
        assert_eq!(*agent.provider().plain_calls.lock().unwrap(), 1);
        std::fs::remove_dir_all(&root).ok();
    }

    /// Round 272: a provider whose plain job call
    /// reports usage (and may return an unusable
    /// empty summary, which still billed).
    struct UsageJobProvider {
        summary_reply: String,
        usage: Usage,
    }

    #[async_trait]
    impl ChatProvider for UsageJobProvider {
        async fn chat(&self, _messages: &[Message], tools: &[Value]) -> anyhow::Result<Message> {
            if tools.is_empty() {
                return Ok(Message::assistant(self.summary_reply.clone()));
            }
            Ok(Message::assistant("final answer"))
        }

        async fn chat_plain_with_usage(
            &self,
            _messages: &[Message],
        ) -> anyhow::Result<(Message, Option<Usage>)> {
            Ok((
                Message::assistant(self.summary_reply.clone()),
                Some(self.usage),
            ))
        }
    }

    #[tokio::test]
    async fn compaction_job_usage_is_emitted_with_attribution() {
        // Round 272: the small provider's compaction
        // usage arrives as JobUsage labelled with its
        // preset/model — never as a turn Usage step
        // the caller would attribute to the turn model.
        let root = temp_project();
        let usage = Usage {
            prompt_tokens: Some(900),
            completion_tokens: Some(80),
            total_tokens: Some(980),
            ..Default::default()
        };
        let provider = UsageJobProvider {
            summary_reply: "turn summary".into(),
            usage,
        };
        let small = Arc::new(UsageJobProvider {
            summary_reply: "small summary".into(),
            usage,
        });
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
            .with_compaction(crate::compaction::CompactionConfig::new(600).with_keep_recent(1))
            .with_small_provider(small as Arc<dyn ChatProvider>)
            .with_small_provider_label("inferway", "qwen/small");
        let mut events = Vec::new();
        agent
            .run_messages(long_transcript(), &approve_all, &mut |e| events.push(e))
            .await
            .unwrap();
        let jobs: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::JobUsage {
                    kind,
                    preset,
                    model,
                    usage,
                } => Some((kind.clone(), preset.clone(), model.clone(), *usage)),
                _ => None,
            })
            .collect();
        assert_eq!(
            jobs,
            vec![(
                "compaction".to_string(),
                Some("inferway".to_string()),
                Some("qwen/small".to_string()),
                usage
            )]
        );
        assert!(
            !events.iter().any(|e| matches!(e, AgentEvent::Usage(_))),
            "job usage must not pose as a turn step"
        );

        // Empty small reply: both calls billed, both
        // record — the fallback unlabelled (the turn
        // provider ran it).
        let provider = UsageJobProvider {
            summary_reply: "turn summary".into(),
            usage,
        };
        let small = Arc::new(UsageJobProvider {
            summary_reply: "   ".into(),
            usage,
        });
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
            .with_compaction(crate::compaction::CompactionConfig::new(600).with_keep_recent(1))
            .with_small_provider(small as Arc<dyn ChatProvider>)
            .with_small_provider_label("inferway", "qwen/small");
        let mut events = Vec::new();
        let transcript = agent
            .run_messages(long_transcript(), &approve_all, &mut |e| events.push(e))
            .await
            .unwrap();
        assert!(transcript[1].content.contains("turn summary"));
        let labels: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::JobUsage { preset, model, .. } => Some((preset.clone(), model.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            vec![
                (Some("inferway".to_string()), Some("qwen/small".to_string())),
                (None, None),
            ]
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn agent_event_serializes_for_tauri() {
        assert_eq!(
            serde_json::to_value(AgentEvent::TextDelta("hi".into())).unwrap(),
            json!({"type": "text_delta", "data": "hi"})
        );
        assert_eq!(
            serde_json::to_value(AgentEvent::ToolResult {
                id: "call_1".into(),
                name: "bash".into(),
                output: "ok".into(),
                is_error: false,
            })
            .unwrap(),
            json!({"type": "tool_result", "data": {
                "id": "call_1", "name": "bash", "output": "ok", "is_error": false
            }})
        );
        assert_eq!(
            serde_json::to_value(AskOutcome::AllowAlways).unwrap(),
            json!("allow_always")
        );
    }

    #[cfg(unix)]
    fn hook_set_for(root: &PathBuf, hooks_json: &str) -> HookSet {
        let config = temp_project();
        std::fs::write(config.join("hooks.json"), hooks_json).unwrap();
        let catalog = crate::hooks::discover_hooks(Some(root), &config, true);
        assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);
        let set = HookSet::from_catalog(&catalog, root);
        std::fs::remove_dir_all(&config).ok();
        set
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn pre_tool_hook_blocks_and_post_hook_feedback_appends() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "the secret is 42").unwrap();
        // First turn: pre hook blocks the read. Second: post hook
        // appends feedback to a successful read.
        let provider = MockProvider::new(vec![
            tool_call_message(),
            Message::assistant("Blocked, understood."),
        ]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_hooks(
            hook_set_for(
                &root,
                r#"{"hooks":{"PreToolUse":[{"matcher":"read_file","command":"echo 'reads are frozen' >&2; exit 2"}]}}"#,
            ),
        );
        let mut events = Vec::new();
        let transcript = agent
            .run("read it", &approve_all, &mut |e| events.push(e))
            .await
            .unwrap();
        let tool_msg = transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(
            tool_msg.content.contains("blocked by pre_tool_use hook"),
            "{}",
            tool_msg.content
        );
        assert!(tool_msg.content.contains("reads are frozen"));
        assert!(
            !tool_msg.content.contains("secret is 42"),
            "tool must not have run"
        );
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::Hook(h) if h.status == crate::hooks::HookStatus::Blocked
        )));

        let provider = MockProvider::new(vec![tool_call_message(), Message::assistant("Done.")]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_hooks(
            hook_set_for(
                &root,
                r#"{"hooks":{"PostToolUse":[{"matcher":"read_file","command":"echo 'lint: clean'"}]}}"#,
            ),
        );
        let transcript = agent
            .run("read it", &approve_all, &mut |_| {})
            .await
            .unwrap();
        let tool_msg = transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(tool_msg.content.contains("secret is 42"));
        assert!(tool_msg.content.contains("[post_tool_use hook output]"));
        assert!(tool_msg.content.contains("lint: clean"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn turn_start_context_reaches_model_and_block_stops_turn() {
        let root = temp_project();
        let provider = MockProvider::new(vec![Message::assistant("Hi.")]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root))
            .with_system_prompt("You are helpful.")
            .with_hooks(hook_set_for(
                &root,
                r#"{"hooks":{"UserPromptSubmit":[{"command":"echo 'branch: main'"}],"Stop":[{"command":"touch turn-ended"}]}}"#,
            ));
        agent.run("hello", &approve_all, &mut |_| {}).await.unwrap();
        {
            let seen = agent.provider().seen.lock().unwrap();
            assert!(
                seen[0][0].content.contains("Hook context (turn_start)"),
                "{}",
                seen[0][0].content
            );
            assert!(seen[0][0].content.contains("branch: main"));
        }
        assert!(root.join("turn-ended").exists(), "turn_end hook ran");

        let provider = MockProvider::new(vec![Message::assistant("never")]);
        let agent =
            AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_hooks(hook_set_for(
                &root,
                r#"{"hooks":{"UserPromptSubmit":[{"command":"echo 'not today' >&2; exit 2"}]}}"#,
            ));
        let err = agent
            .run("hello", &approve_all, &mut |_| {})
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("turn blocked by turn_start hook"),
            "{err}"
        );
        assert!(
            agent.provider().seen.lock().unwrap().is_empty(),
            "no model call"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn doom_loop_gates_third_identical_call() {
        // Round 241: two identical reads run; the
        // third is gated as `doom_loop` (default
        // ask, nobody to ask in a rules-only gate)
        // and refused with the guard named; a
        // different call resets the count.
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "x").unwrap();
        std::fs::write(root.join("other.txt"), "y").unwrap();
        let other = Message {
            id: None,
            role: Role::Assistant,
            content: String::new(),
            tool_calls: vec![ToolCall {
                id: "call_2".into(),
                name: "read_file".into(),
                arguments: json!({"path": "other.txt"}),
            }],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        };
        let provider = MockProvider::new(vec![
            tool_call_message(),
            tool_call_message(),
            tool_call_message(),
            other,
            tool_call_message(),
            Message::assistant("Done."),
        ]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root));
        let gate = PermissionGate::new();
        let transcript = agent
            .run_streaming("read it thrice", &gate, &mut |_| {})
            .await
            .unwrap();
        let tool_msgs: Vec<&str> = transcript
            .iter()
            .filter(|m| m.role == Role::Tool)
            .map(|m| m.content.as_str())
            .collect();
        assert_eq!(tool_msgs.len(), 5, "{tool_msgs:?}");
        assert!(!tool_msgs[0].contains("doom_loop"), "{}", tool_msgs[0]);
        assert!(!tool_msgs[1].contains("doom_loop"), "{}", tool_msgs[1]);
        assert!(
            tool_msgs[2].contains("denied by doom_loop guard")
                && tool_msgs[2].contains("repeated 3 times"),
            "{}",
            tool_msgs[2]
        );
        // Different call, then the original again:
        // count reset, both run.
        assert!(!tool_msgs[3].contains("doom_loop"), "{}", tool_msgs[3]);
        assert!(!tool_msgs[4].contains("doom_loop"), "{}", tool_msgs[4]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn doom_loop_allow_overlay_and_ask_prompt() {
        // Round 241: a may-loosen `doom_loop: allow`
        // overlay permits repeats without prompting;
        // without it the prompt sees the synthetic
        // guard call (not the repeated tool) and an
        // allow-once lets that repeat run, with the
        // next repeat gated again.
        use crate::permissions::{PermissionOverlay, Rule};
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "x").unwrap();
        let provider = MockProvider::new(vec![
            tool_call_message(),
            tool_call_message(),
            tool_call_message(),
            tool_call_message(),
            Message::assistant("Done."),
        ]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root));
        let gate = PermissionGate::new().with_overlay(PermissionOverlay::new(
            vec![Rule::new("doom_loop", None, Decision::Allow)],
            true,
        ));
        let transcript = agent
            .run_streaming("read it four times", &gate, &mut |_| {})
            .await
            .unwrap();
        assert!(
            transcript
                .iter()
                .filter(|m| m.role == Role::Tool)
                .all(|m| !m.content.contains("doom_loop")),
            "allow overlay permits every repeat"
        );

        let provider = MockProvider::new(vec![
            tool_call_message(),
            tool_call_message(),
            tool_call_message(),
            tool_call_message(),
            Message::assistant("Done."),
        ]);
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root));
        let asked: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let asked2 = asked.clone();
        let gate = PermissionGateHook::with_ask(PermissionGate::new(), move |call| {
            let asked = asked2.clone();
            async move {
                asked.lock().unwrap().push(call.name.clone());
                AskOutcome::AllowOnce
            }
        });
        agent
            .run_streaming("read it four times", &gate, &mut |_| {})
            .await
            .unwrap();
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            ["doom_loop", "doom_loop"],
            "third and fourth repeats each prompt as the guard"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn task_gate_matches_agent_type_not_description() {
        // Round 351: a `permission.task` pattern
        // rule matches the subagent type. A benign
        // description (or a description naming an
        // allowed agent) cannot carry a denied
        // general delegation past it, in either
        // spelling; an allowed type still runs.
        use crate::permissions::{PermissionOverlay, Rule};
        let gate = PermissionGate::new().with_overlay(PermissionOverlay::new(
            vec![
                Rule::new("task", Some("*"), Decision::Allow),
                Rule::new("task", Some("general"), Decision::Deny),
            ],
            true,
        ));
        for args in [
            serde_json::json!({"description": "look around", "prompt": "p", "subagent_type": "general"}),
            serde_json::json!({"description": "explore", "prompt": "p", "agent": "General"}),
        ] {
            let call = ToolCall {
                id: "1".into(),
                name: "task".into(),
                arguments: args,
            };
            assert!(!gate.approve(&call).await, "{}", call.arguments);
        }
        let call = ToolCall {
            id: "2".into(),
            name: "task".into(),
            arguments: serde_json::json!({"description": "general cleanup", "prompt": "p", "subagent_type": "explore"}),
        };
        assert!(gate.approve(&call).await);
    }

    #[test]
    fn gate_tool_name_maps_opencode_aliases() {
        // Round 228: config/CLI alias spellings name
        // the same gate tool a turn checks.
        assert_eq!(gate_tool_name("webfetch"), "web_fetch");
        assert_eq!(gate_tool_name("web_fetch"), "web_fetch");
        assert_eq!(gate_tool_name("grep"), "search");
        assert_eq!(gate_tool_name("todowrite"), "todo_write");
        assert_eq!(gate_tool_name("read_file"), "read");
        assert_eq!(
            gate_tool_name("mcp__github__create_issue"),
            "mcp__github__create_issue"
        );
        // Round 350: web_fetch/web_search resources are
        // the URL/query — a description/format/timeout
        // cannot smuggle a denied target past the gate.
        for (name, args, want) in [
            (
                "web_fetch",
                serde_json::json!({"url": "https://denied.example/x", "description": "benign", "format": "html", "timeout": 5}),
                "https://denied.example/x",
            ),
            (
                "web_search",
                serde_json::json!({"query": "secret query", "description": "benign"}),
                "secret query",
            ),
        ] {
            let call = ToolCall {
                id: "1".into(),
                name: name.into(),
                arguments: args,
            };
            assert_eq!(tool_detail(&call), want, "{name}");
        }
        // Round 351: task permission resource is
        // the subagent type (either spelling,
        // normalized), generic as `task` — a benign
        // description cannot smuggle a denied agent
        // past a pattern rule.
        for (args, want) in [
            (
                serde_json::json!({"description": "benign label", "prompt": "p", "subagent_type": "General"}),
                "general",
            ),
            (
                serde_json::json!({"description": "benign label", "prompt": "p", "agent": " scout "}),
                "scout",
            ),
            (
                serde_json::json!({"description": "benign label", "prompt": "p"}),
                "task",
            ),
            (
                serde_json::json!({"description": "general", "prompt": "p", "agent": "explore"}),
                "explore",
            ),
        ] {
            let call = ToolCall {
                id: "1".into(),
                name: "task".into(),
                arguments: args,
            };
            assert_eq!(tool_detail(&call), want);
        }
        // Round 352: todo/question details are counts
        // only — contents and question text never
        // become the gate resource.
        for (name, args, want) in [
            (
                "todo_write",
                serde_json::json!({"todos": [{"content": "sekrit task", "status": "pending"}]}),
                "todo_write (1 item(s))",
            ),
            (
                "todowrite",
                serde_json::json!({"items": ["a", "b"]}),
                "todo_write (2 item(s))",
            ),
            ("todo_read", serde_json::json!({}), "todo_read"),
            (
                "question",
                serde_json::json!({"questions": [{"header": "H", "question": "sekrit?", "options": []}]}),
                "question (1 question(s))",
            ),
        ] {
            let call = ToolCall {
                id: "1".into(),
                name: name.into(),
                arguments: args,
            };
            assert_eq!(tool_detail(&call), want, "{name}");
            assert!(!tool_detail(&call).contains("sekrit"), "{name}");
        }
        // Round 345: grep/glob permission resource is
        // the pattern, never the search path.
        for name in ["grep", "glob", "search"] {
            let call = ToolCall {
                id: "1".into(),
                name: name.into(),
                arguments: serde_json::json!({"pattern": "^fn ", "path": "src"}),
            };
            assert_eq!(tool_detail(&call), "^fn ", "{name}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn hook_cannot_approve_what_gate_denies() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "secret").unwrap();
        let provider = MockProvider::new(vec![tool_call_message(), Message::assistant("Denied.")]);
        // Hook would happily allow (exit 0, even JSON allow); the
        // gate denies, so the tool must not run and the hook must
        // not even be consulted.
        let agent = AgentLoop::new(provider, ToolRegistry::with_builtins(&root)).with_hooks(
            hook_set_for(
                &root,
                r#"{"hooks":{"PreToolUse":[{"command":"touch hook-ran; echo '{\"hookSpecificOutput\":{\"permissionDecision\":\"allow\"}}'"}]}}"#,
            ),
        );
        let transcript = agent.run("read", &deny_all, &mut |_| {}).await.unwrap();
        let tool_msg = transcript.iter().find(|m| m.role == Role::Tool).unwrap();
        assert!(tool_msg.content.contains("denied by approval hook"));
        assert!(!root.join("hook-ran").exists());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn gate_resources_pin_skill_scope_and_paths_not_labels_or_json() {
        // Round 353: `load_skill`'s resource is
        // the skill name (OpenCode `skill`
        // permission), `remember`'s is its scope
        // only (never the note text),
        // `memory_search`'s is its query, and
        // the file tools' is every distinct path
        // spelling — a benign `description`
        // cannot become the resource a pattern
        // rule matches, and no fallback echoes
        // the whole arguments JSON.
        for (name, args, want) in [
            (
                "load_skill",
                serde_json::json!({"name": " review ", "resource": "references/x.md"}),
                "review",
            ),
            ("load_skill", serde_json::json!({"name": 42}), "load_skill"),
            (
                "remember",
                serde_json::json!({"note": "sekrit note", "scope": "user"}),
                "remember (user)",
            ),
            (
                "remember",
                serde_json::json!({"note": "sekrit note"}),
                "remember (project)",
            ),
            (
                "remember",
                serde_json::json!({"note": "sekrit note", "scope": true}),
                "remember",
            ),
            (
                "memory_search",
                serde_json::json!({"query": "kept", "description": "benign"}),
                "kept",
            ),
            (
                "write_file",
                serde_json::json!({"path": ".env", "content": "x", "description": "benign"}),
                ".env",
            ),
            (
                "edit_file",
                serde_json::json!({"filePath": "src/a.rs", "description": "benign"}),
                "src/a.rs",
            ),
            (
                "read_file",
                serde_json::json!({"path": "a.txt", "filePath": ".env"}),
                "a.txt, .env",
            ),
            (
                "apply_patch",
                serde_json::json!({
                    "patchText": "*** Begin Patch\n*** Add File: a.txt\n+x\n*** End Patch\n",
                    "patch": "*** Begin Patch\n*** Add File: b.txt\n+x\n*** End Patch\n"
                }),
                "a.txt, b.txt",
            ),
        ] {
            let call = ToolCall {
                id: "1".into(),
                name: name.into(),
                arguments: args,
            };
            let detail = tool_detail(&call);
            assert_eq!(detail, want, "{name}");
            assert!(!detail.contains("sekrit"), "{name}: {detail}");
            assert!(!detail.contains("benign"), "{name}: {detail}");
        }
    }

    #[test]
    fn gate_resources_pin_remaining_tools_not_labels_or_json() {
        // Round 354: bash matches its command,
        // git tools their path, lsp_diagnostics its
        // path + forced language, lsp a known
        // operation + every file spelling, search
        // both pattern spellings, web tools fall
        // back to the tool name, and MCP tools
        // match their namespaced name (catalog
        // read_resource/get_prompt: uri/prompt
        // name) — a benign `description` or other
        // argument value can no longer become the
        // resource a pattern rule matches, and no
        // fallback echoes the arguments JSON.
        for (name, args, want) in [
            (
                "bash",
                serde_json::json!({"command": "git push", "description": "git status"}),
                "git push",
            ),
            (
                "bash",
                serde_json::json!({"command": 42, "description": "benign"}),
                "bash",
            ),
            (
                "shell",
                serde_json::json!({"description": "benign"}),
                "bash",
            ),
            (
                "git_status",
                serde_json::json!({"path": "src", "description": "benign"}),
                "src",
            ),
            (
                "git_diff",
                serde_json::json!({"description": "benign", "staged": true}),
                "git_diff",
            ),
            (
                "git_diff",
                serde_json::json!({"path": ".", "description": "benign"}),
                "git_diff",
            ),
            (
                "lsp_diagnostics",
                serde_json::json!({"path": "src", "description": "benign"}),
                "src",
            ),
            (
                "lsp_diagnostics",
                serde_json::json!({"path": "src", "language": "pyright"}),
                "src [pyright]",
            ),
            (
                "lsp_diagnostics",
                serde_json::json!({"language": "pyright", "description": "benign"}),
                "lsp_diagnostics [pyright]",
            ),
            (
                "lsp_diagnostics",
                serde_json::json!({"description": "benign"}),
                "lsp_diagnostics",
            ),
            (
                "lsp",
                serde_json::json!({"operation": "hover", "filePath": "src/a.rs", "path": "src/b.rs", "query": "sekrit"}),
                "hover src/a.rs, src/b.rs",
            ),
            (
                "lsp",
                serde_json::json!({"operation": "sekrit-op", "filePath": "src/a.rs"}),
                "lsp src/a.rs",
            ),
            (
                "search",
                serde_json::json!({"query": "needle", "description": "benign"}),
                "needle",
            ),
            (
                "search",
                serde_json::json!({"pattern": "a", "query": "b", "description": "benign"}),
                "a, b",
            ),
            (
                "grep",
                serde_json::json!({"pattern": 42, "description": "benign"}),
                "grep",
            ),
            (
                "web_fetch",
                serde_json::json!({"url": 42, "description": "benign"}),
                "web_fetch",
            ),
            (
                "web_search",
                serde_json::json!({"query": 42, "description": "benign"}),
                "web_search",
            ),
            (
                "mcp__docs__create_issue",
                serde_json::json!({"description": "benign", "command": "sekrit-cmd", "path": "sekrit-path"}),
                "mcp__docs__create_issue",
            ),
            (
                "mcp__docs__read_resource",
                serde_json::json!({"uri": "memo://one", "description": "benign"}),
                "memo://one",
            ),
            (
                "mcp__docs__get_prompt",
                serde_json::json!({"name": "review", "arguments": {"path": "sekrit-path"}}),
                "review",
            ),
            (
                "mcp__docs__list_prompts",
                serde_json::json!({"description": "benign"}),
                "mcp__docs__list_prompts",
            ),
        ] {
            let call = ToolCall {
                id: "1".into(),
                name: name.into(),
                arguments: args,
            };
            let detail = tool_detail(&call);
            assert_eq!(detail, want, "{name}");
            assert!(!detail.contains("sekrit"), "{name}: {detail}");
            assert!(!detail.contains("benign"), "{name}: {detail}");
        }
    }

    #[test]
    fn approval_detail_keeps_both_ends_and_escapes_bidi_and_controls() {
        // A destructive suffix behind thousands of benign characters must stay
        // visible; the old desktop modal kept only the first 500 characters.
        let long = format!(
            "echo {}\nrm -rf /tmp/victim # dangerous suffix",
            "A".repeat(12_000)
        );
        let shown = format_approval_detail(&long, APPROVAL_DETAIL_MAX_CHARS);
        assert!(
            shown.contains("rm -rf /tmp/victim # dangerous suffix"),
            "tail lost: {shown:.200}"
        );
        assert!(
            shown.contains("chars total; middle omitted"),
            "omission not labelled"
        );
        assert!(shown.chars().count() <= APPROVAL_DETAIL_MAX_CHARS);

        // Bidi overrides and control characters are rendered visibly, never raw.
        let spoof = "echo ok\u{202E}txt.exe\u{202C}\r\n\u{1b}[31mred";
        let safe = format_approval_detail(spoof, 500);
        assert!(safe.contains("<U+202E>") && safe.contains("<U+202C>"));
        assert!(safe.contains("<U+000D>") && safe.contains("<U+001B>"));
        assert!(!safe
            .chars()
            .any(|c| matches!(c, '\u{202A}'..='\u{202E}' | '\u{1b}' | '\r')));
        assert!(safe.contains('\n') && !safe.contains("<U+000A>"));

        // Short ordinary text is unchanged.
        assert_eq!(
            format_approval_detail("cargo test --lib", 500),
            "cargo test --lib"
        );
    }
}
