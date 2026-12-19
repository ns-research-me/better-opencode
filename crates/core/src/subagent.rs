//! Subagents: the `task` tool spawns a child agent for one focused,
//! **read-only** investigation and returns its report as the tool
//! result.
//!
//! The child is a real [`AgentLoop`] over the parent's
//! provider/model by default, with hard limits that do not depend
//! on the model behaving:
//!
//! * **Read-only registry.** The child gets the built-in tools filtered
//!   to those that declare themselves read-only (`read_file`,
//!   `search`, `git_status`, `git_diff`), minus the todo tools (the
//!   checklist belongs to the parent session; a child writing its own
//!   invisible list would only confuse). No `write_file`/`edit_file`/
//!   `bash`, and no MCP tools — a server's `readOnlyHint` is a claim,
//!   not a guarantee, the same rule plan mode applies.
//! * **Plan mode on top.** The child loop runs in
//!   [`AgentMode::Plan`], so even a tool it was never offered is
//!   refused by the loop before any permission gate.
//! * **No recursion.** The `task` tool is never registered into the
//!   child's registry, so a subagent cannot spawn subagents. Depth is
//!   exactly one, by construction.
//! * **Bounded.** `max_steps` (default [`DEFAULT_MAX_STEPS`], capped
//!   at [`MAX_MAX_STEPS`]) and a wall-clock timeout (default
//!   [`DEFAULT_TIMEOUT_SECS`], capped at [`MAX_TIMEOUT_SECS`]). The
//!   prompt is capped too. A child that runs out of steps or time
//!   returns an error carrying whatever partial findings it produced,
//!   so the parent can still use them.
//! * **Same project context.** When the shell/CLI attach them,
//!   the child gets the same `AGENTS.md` instructions and skills
//!   index as the parent (plus the read-only `load_skill` tool),
//!   and the parent's tool hooks fire for child tool calls — a
//!   guard hook cannot be bypassed by delegating. Turn hooks do
//!   not fire for children; they belong to the top-level turn.
//! * **Parent tool filter honoured.** When the parent turn runs
//!   under a tool allowlist (the CLI's `--tools`, round 64), the
//!   same list narrows the child: delegating to `task` must not
//!   become a way around the restriction. The child keeps only
//!   the intersection with its read-only registry — `--tools task`
//!   alone delegates to a child with no tools at all.
//! * **Parallel within a step.** A consecutive run of `task` calls
//!   in one step executes concurrently (up to
//!   [`crate::agent::MAX_PARALLEL_TASK_CALLS`] at a time) — safe
//!   because children are read-only. Approvals are still asked one
//!   at a time before any child starts, and results come back in
//!   the order the calls were issued. A `task` call separated from
//!   the next by another tool does not join its run.
//!
//! `task` itself declares read-only (the child cannot mutate
//! anything), so plan mode may delegate investigation too. The
//! permission defaults still *ask* before the first delegation — a
//! subagent spends real model calls — and "always allow" persists
//! like any other tool.
//!
//! Round 220: the child can be a *named custom
//! subagent* — the `task` tool's `agent` argument, or
//! a manual `@name` mention the caller runs through
//! [`TaskTool::execute_mentioned`] before the primary
//! turn. The custom agent's prompt joins the child
//! system prompt, its `steps` caps the child, its
//! `tools:` map narrows the child registry further,
//! and its `permission:` overlay layers over the
//! primary agent's (neither loosens the other). The
//! child stays read-only whatever the agent file
//! asks for: only the built-in `general` (round
//! 245, below) may edit, and no custom agent file
//! can widen its child into it. Round 277: the
//! agent's temperature / top_p / variant /
//! allowlisted options apply to its child (see
//! [`plan_child_sampling`]) — an explicit turn
//! flag still wins field-by-field, a project
//! agent's billing/tool-forcing fields tighten
//! only, and the Experiential Labs guard strips
//! what that preset must never receive; the
//! report header names what applied, what the
//! turn kept, and what did not apply. Round 276:
//! the agent's `model:` does apply to the child —
//! OpenCode's rule is a subagent uses its configured
//! model or inherits the parent session's — but only
//! from a user/global agent definition (see
//! [`plan_child_model`]): a project agent is
//! tighten-only and cannot redirect a child's
//! egress/billing to another provider, so its model
//! is reported not applied and the child inherits
//! the turn model. An unresolvable, disabled,
//! policy-denied or unsafe-endpoint model likewise
//! falls back to the turn model with the reason in
//! the report header, never a guessed provider.
//!
//! Round 244: the built-in `explore` / `scout`
//! subagents (OpenCode's read-only researchers)
//! additionally get `web_fetch` / `web_search` in
//! their child registry — the only children that
//! do; generic and custom children stay web-free,
//! and Scout also drops `load_skill` /
//! `memory_search`. Web tools are network egress,
//! not read-only, so they enter through the
//! registry's plan-allow list and every call is
//! gated: a child overlay/policy deny refuses, an
//! allow runs, and an `ask` is forwarded to the
//! parent turn's approval gate (the same prompt /
//! `--yes` / `--deny-asks` the primary answers,
//! serialized so parallel children never prompt at
//! once). With no parent gate attached an `ask`
//! refuses, exactly as before. There is no managed
//! repository cache/clone tool for Scout.
//!
//! Round 245: the built-in `general` subagent
//! (OpenCode's full-access child). Its registry is
//! the built-in toolset minus todo/task (read,
//! write, edit, apply_patch, search, git, bash,
//! lsp_diagnostics, web_fetch/web_search, plus
//! load_skill/memory_search when shared; no MCP,
//! no question, no memory write, no nesting), and
//! it inherits the parent turn's snapshot store,
//! formatters, configured shell, `tool_output`
//! limits and `watcher.ignore`, so its edits are
//! undoable/formatted like the primary's. Safety
//! shape, all fail-closed: General runs only when
//! the caller explicitly marks the parent turn
//! Build mode ([`TaskTool::with_parent_mode`];
//! the default is Plan, so a caller that forgets
//! gets a refusal, never a mutating child inside a
//! read-only turn) AND a parent approval gate is
//! attached — every non-read-only call (write/
//! edit/apply_patch/bash/lsp/web, plus the
//! doom-loop guard) is decided by that parent
//! gate as final authority, exactly like
//! Explore/Scout web calls, after the child
//! overlay/policy check (a child deny never
//! prompts). Parent tool allowlist, global/agent
//! `tools:` maps and policies narrow it like every
//! child. General runs serialize on a lock, so
//! parallel `task` calls in one step cannot race
//! two mutating children. `task` itself still
//! declares read-only: in Plan mode the generic/
//! explore/scout children stay read-only and a
//! General delegation refuses by name.
//!
//! Round 246: when the caller attaches a child-session
//! cell ([`TaskTool::with_child_session_cell`], set once
//! the parent session exists), every validated run is
//! stored as a real child session under the parent —
//! prompt first, then the non-system transcript (or the
//! failure report) — so it can be navigated to later
//! (`boc sessions children <parent>`, desktop parent
//! session). The system prompt is never stored, a
//! storage failure never blocks the run (the report
//! says so), and `--no-save`/dry-run callers simply
//! never set the cell. Child usage records against
//! the parent session with kind `subagent` (round
//! 273), not the child session — a turn's cost
//! includes its delegations, and the by-kind split
//! shows the child share. Round 275: each
//! [`SubagentEvent`] also carries the stored child
//! session id (when stored), so the caller's usage
//! sink can attribute the step to that child while
//! the parent stays the accounting owner — parallel
//! children attribute to themselves, never to
//! whichever child finished first. Round 276:
//! [`SubagentEvent`] also carries the provider/model
//! the child actually ran on when an agent model
//! applied (`None` = inherited turn provider/model),
//! so usage attribution follows the real model.
//!
//! Round 290: OpenCode `subagent_depth` merges
//! live (see [`SubagentDepthSettings`]): `0`
//! prevents every subagent launch — the `task`
//! tool is not offered and a manually mentioned
//! or command-subtask child refuses before any
//! provider call — `1` (the default) is the
//! depth-one shape above, and a configured
//! depth above 1 is named as not applied beyond
//! 1 (nested children are not built; a child
//! still never gets `task`). Project config may
//! only lower the depth, never raise it.
//!
//! Child activity is forwarded through an optional event sink as
//! [`SubagentEvent`]s (the shell turns them into `subagent`
//! agent-events so the UI can show the child's tool calls nested
//! under the `task` card; the CLI prints them to stderr).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::anyhow;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent::{
    gate_tool_name, tool_detail, AgentEvent, AgentLoop, CancelToken, ChatProvider,
    ToolPermissionGate,
};
use crate::agents::{
    builtin_agent, is_general_subagent_name, is_web_subagent_name, CustomAgent, GlobalToolSettings,
};
use crate::config::AppConfig;
use crate::hooks::HookSet;
use crate::memory::{MemoryCatalog, MemorySearchTool};
use crate::permissions::{Decision, PermissionGate, PermissionOverlay};
use crate::provider::{
    endpoint_problem, parse_reasoning_effort, reasoning_effort_allowed_for_preset,
    resolve_provider, ResolvedProvider, ResolvedSampling, SamplingParams, SamplingSource,
    EXPERIENTIAL_LABS_PRESET_ID,
};
use crate::sessions::SessionStore;
use crate::skills::{LoadSkillTool, SkillCatalog};
use crate::tools::{Tool, ToolContext, ToolRegistry};
use crate::types::{AgentMode, Role, ToolCall};

/// Default child step budget (provider round-trips).
pub const DEFAULT_MAX_STEPS: usize = 15;
/// Hard cap on the child step budget, whatever the model asks for.
pub const MAX_MAX_STEPS: usize = 30;
/// Default child wall-clock timeout, seconds.
pub const DEFAULT_TIMEOUT_SECS: u64 = 300;
/// Hard cap on the child timeout, seconds.
pub const MAX_TIMEOUT_SECS: u64 = 600;
/// Cap on the delegation prompt, in chars.
pub const MAX_PROMPT_CHARS: usize = 20_000;
/// Cap on the report returned to the parent, in chars.
pub const MAX_REPORT_CHARS: usize = 30_000;
/// Round 290: deepest nesting this build runs.
/// OpenCode's default `subagent_depth` is 1
/// (primary agents launch subagents, subagents
/// do not launch their own); nested children
/// are not built here, so a configured depth
/// above this is reported, never silently
/// honoured.
pub const SUPPORTED_SUBAGENT_DEPTH: u8 = 1;
/// Largest `subagent_depth` value config may
/// name. OpenCode states no cap; a bound keeps
/// a typo'd huge integer from reading as a
/// deliberate setting (values above
/// [`SUPPORTED_SUBAGENT_DEPTH`] already warn as
/// not applied beyond it).
pub const MAX_CONFIGURED_SUBAGENT_DEPTH: u64 = 10;

/// Round 290: effective OpenCode
/// `subagent_depth` for one turn/listing.
/// `configured` is the winning layer's value
/// as written (`None` = unconfigured, the
/// default 1 applies); `effective` is what
/// this build actually runs (0 = no subagent
/// launches at all, 1 = depth one — a
/// configured value above 1 caps here and
/// warns at discovery); `source` names the
/// layer that set it. Safe to report whole:
/// two counts and a layer name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubagentDepthSettings {
    pub configured: Option<u64>,
    pub effective: u8,
    pub source: Option<String>,
}

impl Default for SubagentDepthSettings {
    fn default() -> Self {
        Self {
            configured: None,
            effective: SUPPORTED_SUBAGENT_DEPTH,
            source: None,
        }
    }
}

impl SubagentDepthSettings {
    /// A settings value from one layer's
    /// configured depth (already validated by
    /// [`parse_subagent_depth_value`]).
    pub fn from_configured(configured: u64, source: &str) -> Self {
        Self {
            configured: Some(configured),
            effective: configured.min(u64::from(SUPPORTED_SUBAGENT_DEPTH)) as u8,
            source: Some(source.to_string()),
        }
    }

    /// Whether any subagent may launch.
    pub fn allows_delegation(&self) -> bool {
        self.effective > 0
    }

    /// One-line form for doctor / dry-run /
    /// Settings surfaces.
    pub fn describe(&self) -> String {
        match (self.configured, &self.source) {
            (None, _) => "1 (default)".to_string(),
            (Some(configured), source) => {
                let from = source
                    .as_deref()
                    .map(|s| format!(" (from {s})"))
                    .unwrap_or_default();
                if configured > u64::from(self.effective) {
                    format!(
                        "{configured}{from}, effective {} \u{2014} nested subagents are not built here",
                        self.effective
                    )
                } else if self.effective == 0 {
                    format!("0{from} \u{2014} no subagent launches")
                } else {
                    format!("{configured}{from}")
                }
            }
        }
    }

    /// The refusal a delegation gets at depth
    /// 0. Names the setting and its layer;
    /// never echoes the prompt or task text.
    pub fn refusal(&self) -> String {
        format!(
            "subagent_depth is 0{} \u{2014} no subagent may launch (the task tool, @agent mentions and command subtasks are all off); raise subagent_depth in user/global config to delegate again",
            self.source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default()
        )
    }
}

/// Validate one `subagent_depth` config value
/// (round 290): a whole number from 0 to
/// [`MAX_CONFIGURED_SUBAGENT_DEPTH`] only.
/// Strings (including `"{env:\u{2026}}"`), booleans,
/// fractions and negatives refuse by key —
/// the value is never echoed (it could be a
/// secret pasted into the wrong field).
pub fn parse_subagent_depth_value(value: &Value) -> Result<u64, String> {
    match value.as_u64() {
        Some(depth) if depth <= MAX_CONFIGURED_SUBAGENT_DEPTH => Ok(depth),
        _ => Err(format!(
            "subagent_depth is not a whole number from 0 to {MAX_CONFIGURED_SUBAGENT_DEPTH}"
        )),
    }
}

/// Round 245: General child's base prompt (the
/// built-in agent section with its identity joins
/// after it, like Explore/Scout).
pub const GENERAL_SYSTEM_PROMPT: &str =
    "You are a full-access subagent working in the user's project on one \
    delegated task. You may use the tools available to you, including \
    editing files and running shell commands; every mutating or network \
    call is permission-gated by the parent turn, and a refusal is final — \
    report it instead of working around it. You cannot spawn further \
    subagents, use MCP tools, or ask the user questions. Do the work, \
    verify it when you can, and return a concise, self-contained report: \
    what you changed (paths), what you ran and its outcome, and anything \
    the parent agent still needs to do. Your report is the only thing the \
    parent sees.";

pub const SUBAGENT_SYSTEM_PROMPT: &str =
    "You are a read-only research subagent working in the user's project. \
    Investigate the task you were given using only the read-only tools available \
    (read_file, search, git_status, git_diff). You cannot edit files, run shell \
    commands, or spawn further subagents — do not claim you did. Be thorough but \
    focused: read the relevant code, then return a concise, self-contained report \
    with concrete file paths, line-level findings, and anything the parent agent \
    needs to act on. Your report is the only thing the parent sees, so include \
    the evidence, not just conclusions.";

/// One child-agent event, tagged with which delegation it belongs to.
/// Serializes as `{task_id, description, event: {type, data}}` where
/// `event` is core's usual adjacently-tagged [`AgentEvent`] shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubagentEvent {
    pub task_id: String,
    pub description: String,
    /// Round 275: the stored child session this run
    /// belongs to, `None` when no child session was
    /// stored (unset cell / storage failure). Usage
    /// sinks attribute the step to it; older
    /// payloads without the field read as `None`.
    #[serde(default)]
    pub child_session_id: Option<String>,
    /// Round 276: provider the child actually ran
    /// on when a named agent's `model:` applied;
    /// `None` = inherited the turn provider/model
    /// (the sink attributes usage to the turn's).
    /// Older payloads without the field read as
    /// `None`.
    #[serde(default)]
    pub provider_id: Option<String>,
    /// Round 276: model the child actually ran on,
    /// paired with `provider_id`.
    #[serde(default)]
    pub model_id: Option<String>,
    pub event: AgentEvent,
}

/// Round 276: whether a named agent's `model:`
/// applies to its subagent child, resolved against
/// the merged config (trusted providers only —
/// project provider keys never reach it). OpenCode's
/// rule: a subagent uses its configured model, or
/// inherits the parent session's model when none is
/// configured. The safety shape here adds the
/// tighten-only rule every other redirect follows
/// (small model, system jobs, auto-applied project
/// overrides): only a user/global agent definition
/// may send a child to another provider/model. A
/// project agent naming a model is reported not
/// applied — a checkout must not redirect a child's
/// prompt/project context or its billing, whether
/// the parent model delegated or the user mentioned
/// the agent by name. Resolution failure (malformed
/// reference, unknown provider, disabled /
/// allowlist / `provider.use` policy denial, unsafe
/// or missing endpoint) also inherits, with the
/// reason named; no provider is ever guessed. The
/// caller still owns key selection and the sampling
/// guard for the applied provider, and falls back
/// the same way when either refuses.
#[derive(Clone)]
pub enum ChildModelPlan {
    /// Child inherits the turn provider/model.
    /// `note` names why a configured model did not
    /// apply (`None` when none was configured).
    Inherit { note: Option<String> },
    /// Child runs on this provider/model.
    Apply {
        /// The agent's `model:` as written
        /// (validated shape; safe to report).
        requested: String,
        // Boxed (round 299): the preset grew an
        // env-fallback chain; keep the enum small
        // (clippy large_enum_variant, CI -D warnings).
        resolved: Box<ResolvedProvider>,
        model: String,
    },
}

impl ChildModelPlan {
    pub fn applied(&self) -> bool {
        matches!(self, ChildModelPlan::Apply { .. })
    }

    /// Why the configured model did not apply, when
    /// it did not.
    pub fn note(&self) -> Option<&str> {
        match self {
            ChildModelPlan::Inherit { note } => note.as_deref(),
            ChildModelPlan::Apply { .. } => None,
        }
    }

    /// `provider/model` the child would run on,
    /// when a model applies.
    pub fn label(&self) -> Option<String> {
        match self {
            ChildModelPlan::Apply {
                resolved, model, ..
            } => Some(format!("{}/{}", resolved.preset.id, model)),
            ChildModelPlan::Inherit { .. } => None,
        }
    }
}

/// Split an agent `model:` reference
/// (`provider/model` or `provider::model`; the
/// model id may contain further slashes). Strict:
/// bounded length, provider id characters only, no
/// whitespace/control anywhere — a value that fails
/// is never echoed back (it could be a secret
/// pasted into the wrong field).
fn split_agent_model(value: &str) -> Option<(String, String)> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 256 {
        return None;
    }
    if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (provider, model) = match value.split_once("::") {
        Some(pair) => pair,
        None => value.split_once('/')?,
    };
    if provider.is_empty()
        || !provider
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        || model.is_empty()
    {
        return None;
    }
    Some((provider.to_string(), model.to_string()))
}

/// Round 276: resolve one agent's `model:` for its
/// child run (see [`ChildModelPlan`]). Pure: reads
/// no key, contacts nothing, stores nothing.
pub fn plan_child_model(agent: &CustomAgent, config: &AppConfig) -> ChildModelPlan {
    let Some(requested) = agent
        .model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    else {
        return ChildModelPlan::Inherit { note: None };
    };
    let inherit = |note: String| ChildModelPlan::Inherit { note: Some(note) };
    if agent.disabled {
        return inherit(format!(
            "agent {:?} is disabled — its model is not applied",
            agent.name
        ));
    }
    let Some((provider_id, model)) = split_agent_model(requested) else {
        return inherit(
            "agent model is not in \"provider/model\" form — not applied, the child inherits the turn model"
                .to_string(),
        );
    };
    if !agent.source.may_loosen() {
        return inherit(format!(
            "agent model {requested} not applied — a project agent cannot redirect a subagent child to another provider/model (project definitions tighten only; move the agent to user/global config to apply its model); the child inherits the turn model"
        ));
    }
    let Some(resolved) = resolve_provider(config, &provider_id) else {
        return inherit(format!(
            "agent model {requested} not applied — provider {provider_id:?} is neither a built-in preset nor a configured provider; the child inherits the turn model"
        ));
    };
    if let Some(reason) = config.provider_disabled_reason(&provider_id) {
        return inherit(format!(
            "agent model {requested} not applied — {reason}; the child inherits the turn model"
        ));
    }
    if endpoint_problem(&resolved.preset.base_url).is_some() {
        return inherit(format!(
            "agent model {requested} not applied — provider {provider_id:?} has no safe endpoint configured (https, or http on loopback only); the child inherits the turn model"
        ));
    }
    ChildModelPlan::Apply {
        requested: requested.to_string(),
        resolved: Box::new(resolved),
        model,
    }
}

/// Round 276: the provider a named agent's child
/// actually runs on, built by the caller (which
/// owns key selection, retries and sampling) from
/// [`plan_child_model`]. `Applied` carries the
/// provider/model usage must record against;
/// `Inherit` carries the note the report header
/// shows when a configured model did not apply.
#[derive(Clone)]
pub enum ChildModelSelection {
    Inherit {
        note: Option<String>,
    },
    Applied {
        provider: Arc<dyn ChatProvider>,
        provider_id: String,
        model_id: String,
        note: String,
    },
}

impl ChildModelSelection {
    pub fn inherit(note: Option<String>) -> Self {
        ChildModelSelection::Inherit { note }
    }

    pub fn applied_label(&self) -> Option<String> {
        match self {
            ChildModelSelection::Applied {
                provider_id,
                model_id,
                ..
            } => Some(format!("{provider_id}/{model_id}")),
            ChildModelSelection::Inherit { .. } => None,
        }
    }
}

/// Round 277: the sampling one named agent's
/// child runs under, resolved from the turn's
/// resolved sampling plus the agent's own
/// temperature / top_p / `variant` / allowlisted
/// `options` (OpenCode: an agent's temperature,
/// top_p and extra options are that agent's model
/// configuration, subagents included). Precedence
/// mirrors a primary turn, field by field:
///
/// 1. an explicit turn choice (CLI flag / desktop
///    Reasoning picker, source `Flag`) always wins
///    — the user asked for it this turn, and a
///    delegation must not silently override it;
/// 2. the child agent's field beats standing
///    config and the primary agent's field (the
///    child is a different agent; its definition
///    governs its own calls), with top-level
///    temperature/top_p beating `options:` and
///    `options.reasoningEffort` beating a
///    reasoning-level `variant`, exactly as
///    [`CustomAgent::apply_sampling`] resolves a
///    primary turn;
/// 3. otherwise the turn value rides along.
///
/// Safety shape: a **project** agent tightens
/// only on the fields that can raise spend or
/// force behaviour — `max_output_tokens` applies
/// only at or below the turn's cap, a reasoning
/// level / verbosity only at or below the turn's,
/// `parallel_tool_calls` only `false`, and
/// `tool_choice` only `none` — so a checkout
/// cannot make a delegated child bill more or
/// force tool calls; the other fields
/// (temperature, top_p, top_k, min_p, penalties,
/// seed, stop, response format) cannot widen
/// access or spend and apply as written. A
/// user/global agent's fields apply whole, like
/// its `model:` (round 276). Experiential Labs:
/// an agent `minimal`/`medium` reasoning level
/// (or variant) is not applied — the turn value
/// stands — and `parallel_tool_calls` is stripped
/// whoever set it, both named; low/high/max only,
/// never mapped to another level. If the merged
/// reasoning level is still one Experiential Labs
/// refuses because the *turn* set it (flag /
/// config / primary agent), `turn_sampling_refused`
/// is set and the caller falls back to the turn
/// model for an applied agent model, exactly as
/// round 276 — unless the child agent's own valid
/// level overrode it, in which case the model
/// applies. Field names only are ever reported;
/// stop-sequence text and other values are never
/// echoed. A non-reasoning `variant` still does
/// not apply (no catalog to resolve it against).
#[derive(Debug, Clone, PartialEq)]
pub struct ChildSamplingPlan {
    /// Sampling the child provider must carry.
    pub params: SamplingParams,
    /// Agent fields that applied, by name
    /// (`reasoning_effort (variant)` when the
    /// variant supplied it).
    pub applied: Vec<String>,
    /// Agent fields an explicit turn flag kept.
    pub kept_turn: Vec<String>,
    /// `field (reason)` entries that did not apply.
    pub not_applied: Vec<String>,
    /// Fields stripped for the child preset
    /// (Experiential Labs `parallel_tool_calls`).
    pub stripped: Vec<String>,
    /// The merged reasoning level is one the child
    /// preset refuses and the turn set it — an
    /// applied agent model must fall back to the
    /// turn model (round 276 behaviour).
    pub turn_sampling_refused: bool,
    /// Round 313: the declared variant selected
    /// for the child (identity only), whose
    /// `body`/`headers` apply after provider/model
    /// values. `None` clears any parent-turn
    /// variant so it cannot leak into the child.
    pub variant: Option<String>,
}

impl ChildSamplingPlan {
    /// One-line report for the child header /
    /// warnings / dry-run, or `None` when the agent
    /// configured no sampling and nothing was
    /// stripped. `resampled` is false when the
    /// provider could not be copied with the new
    /// controls — then nothing agent-sourced is
    /// claimed applied.
    pub fn note(&self, resampled: bool) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if resampled && !self.applied.is_empty() {
            parts.push(format!(
                "agent sampling applied: {}",
                self.applied.join(", ")
            ));
        }
        if !resampled && !self.applied.is_empty() {
            parts.push(format!(
                "agent sampling not applied ({}): this provider cannot be resampled, so the child ran on the turn sampling",
                self.applied.join(", ")
            ));
        }
        if !self.kept_turn.is_empty() {
            parts.push(format!(
                "kept from the explicit turn flag: {}",
                self.kept_turn.join(", ")
            ));
        }
        if !self.not_applied.is_empty() {
            parts.push(format!("not applied: {}", self.not_applied.join(", ")));
        }
        if !self.stripped.is_empty() {
            parts.push(format!("stripped: {}", self.stripped.join(", ")));
        }
        (!parts.is_empty()).then(|| parts.join("; "))
    }

    /// Whether the child params differ from the
    /// turn's (so the provider must be resampled).
    pub fn changed_from(&self, turn: &ResolvedSampling) -> bool {
        self.params != turn.params
    }
}

fn reasoning_rank(effort: crate::provider::ReasoningEffort) -> u8 {
    use crate::provider::ReasoningEffort::*;
    match effort {
        Minimal => 0,
        Low => 1,
        Medium => 2,
        High => 3,
        Max => 4,
    }
}

fn verbosity_rank(verbosity: crate::provider::Verbosity) -> u8 {
    use crate::provider::Verbosity::*;
    match verbosity {
        Low => 0,
        Medium => 1,
        High => 2,
    }
}

/// Whether the agent itself (top-level or options)
/// sets one sampling field — a declared variant
/// field under it is then not the applied source.
fn agent_field_configured(agent: &CustomAgent, name: &str) -> bool {
    let o = &agent.options;
    match name {
        "temperature" => agent.temperature.is_some() || o.temperature.is_some(),
        "top_p" => agent.top_p.is_some() || o.top_p.is_some(),
        "top_k" => o.top_k.is_some(),
        "min_p" => o.min_p.is_some(),
        "frequency_penalty" => o.frequency_penalty.is_some(),
        "presence_penalty" => o.presence_penalty.is_some(),
        "max_output_tokens" => o.max_output_tokens.is_some(),
        "seed" => o.seed.is_some(),
        "reasoning_effort" => o.reasoning_effort.is_some(),
        "parallel_tool_calls" => o.parallel_tool_calls.is_some(),
        "stop" => o.stop_sequences.is_some(),
        "response_format" => o.response_format.is_some(),
        "tool_choice" => o.tool_choice.is_some(),
        "verbosity" => o.verbosity.is_some(),
        _ => false,
    }
}

/// Round 277: resolve one agent's child sampling
/// (see [`ChildSamplingPlan`]). Pure: reads no
/// key, contacts nothing, stores nothing.
/// `child_preset_id` is the preset the child
/// would run on (the applied agent model's, or
/// the turn's when inheriting).
pub fn plan_child_sampling(
    agent: &CustomAgent,
    turn: &ResolvedSampling,
    child_preset_id: &str,
) -> ChildSamplingPlan {
    plan_child_sampling_with_variant(agent, turn, child_preset_id, None)
}

/// Round 278: [`plan_child_sampling`] with the
/// variant declared for the child's actual
/// provider/model in trusted/user config, resolved
/// by the caller. The declared overlay sits under
/// the agent's own fields and over standing config,
/// exactly as on a primary turn; a project agent's
/// variant fields tighten only on spend/behaviour
/// fields like its options (the definition is
/// trusted, but a project agent choosing it must not
/// raise the child's spend). Unknown/disabled
/// variants are named not applied.
pub fn plan_child_sampling_with_variant(
    agent: &CustomAgent,
    turn: &ResolvedSampling,
    child_preset_id: &str,
    declared_variant: Option<&crate::variants::ModelVariant>,
) -> ChildSamplingPlan {
    // Explicit turn choices, field by field: the
    // values whose source is Flag. Everything else
    // in the turn (config / primary agent) is a
    // standing default the child agent may beat.
    let mut explicit = SamplingParams::default();
    macro_rules! explicit_field {
        ($field:ident, $source:ident) => {
            if turn.$source == SamplingSource::Flag {
                explicit.$field = turn.params.$field.clone();
            }
        };
    }
    explicit_field!(temperature, temperature_source);
    explicit_field!(top_p, top_p_source);
    explicit_field!(top_k, top_k_source);
    explicit_field!(min_p, min_p_source);
    explicit_field!(frequency_penalty, frequency_penalty_source);
    explicit_field!(presence_penalty, presence_penalty_source);
    explicit_field!(max_output_tokens, max_output_tokens_source);
    explicit_field!(seed, seed_source);
    explicit_field!(reasoning_effort, reasoning_effort_source);
    explicit_field!(parallel_tool_calls, parallel_tool_calls_source);
    explicit_field!(stop_sequences, stop_sequences_source);
    explicit_field!(response_format, response_format_source);
    explicit_field!(tool_choice, tool_choice_source);
    explicit_field!(verbosity, verbosity_source);

    let options = &agent.options;
    let declared = declared_variant.filter(|v| agent.variant.as_deref() == Some(v.name.as_str()));
    let variant_effort = if declared.is_some() {
        None
    } else {
        agent
            .variant
            .as_deref()
            .and_then(|v| parse_reasoning_effort(v).ok())
    };
    let variant_fields: Vec<&'static str> = declared
        .filter(|v| !v.disabled)
        .map(|v| v.field_names())
        .unwrap_or_default();
    let variant_has = |name: &str| variant_fields.contains(&name);
    // (field name, agent configured it, turn source)
    let candidates: Vec<(&'static str, bool, SamplingSource)> = vec![
        (
            "temperature",
            agent.temperature.is_some()
                || options.temperature.is_some()
                || variant_has("temperature"),
            turn.temperature_source,
        ),
        (
            "top_p",
            agent.top_p.is_some() || options.top_p.is_some() || variant_has("top_p"),
            turn.top_p_source,
        ),
        (
            "top_k",
            options.top_k.is_some() || variant_has("top_k"),
            turn.top_k_source,
        ),
        (
            "min_p",
            options.min_p.is_some() || variant_has("min_p"),
            turn.min_p_source,
        ),
        (
            "frequency_penalty",
            options.frequency_penalty.is_some() || variant_has("frequency_penalty"),
            turn.frequency_penalty_source,
        ),
        (
            "presence_penalty",
            options.presence_penalty.is_some() || variant_has("presence_penalty"),
            turn.presence_penalty_source,
        ),
        (
            "max_output_tokens",
            options.max_output_tokens.is_some() || variant_has("max_output_tokens"),
            turn.max_output_tokens_source,
        ),
        (
            "seed",
            options.seed.is_some() || variant_has("seed"),
            turn.seed_source,
        ),
        (
            "reasoning_effort",
            options.reasoning_effort.is_some()
                || variant_effort.is_some()
                || variant_has("reasoning_effort"),
            turn.reasoning_effort_source,
        ),
        (
            "parallel_tool_calls",
            options.parallel_tool_calls.is_some() || variant_has("parallel_tool_calls"),
            turn.parallel_tool_calls_source,
        ),
        (
            "stop",
            options.stop_sequences.is_some() || variant_has("stop"),
            turn.stop_sequences_source,
        ),
        (
            "response_format",
            options.response_format.is_some() || variant_has("response_format"),
            turn.response_format_source,
        ),
        (
            "tool_choice",
            options.tool_choice.is_some() || variant_has("tool_choice"),
            turn.tool_choice_source,
        ),
        (
            "verbosity",
            options.verbosity.is_some() || variant_has("verbosity"),
            turn.verbosity_source,
        ),
    ];

    let mut merged = turn.clone();
    if !agent.disabled {
        agent.apply_sampling_with_variant(&mut merged, &explicit, declared);
    }

    let project = !agent.source.may_loosen() && agent.source != crate::agents::AgentSource::Builtin;
    let mut applied: Vec<String> = Vec::new();
    let mut kept_turn: Vec<String> = Vec::new();
    let mut not_applied: Vec<String> = Vec::new();

    // Revert one merged field to the turn value.
    macro_rules! revert {
        ($field:ident) => {
            merged.params.$field = turn.params.$field.clone()
        };
    }

    for (name, configured, turn_source) in candidates {
        if !configured {
            continue;
        }
        if agent.disabled {
            not_applied.push(format!("{name} (agent is disabled)"));
            continue;
        }
        if turn_source == SamplingSource::Flag {
            kept_turn.push(name.to_string());
            continue;
        }
        // Project tighten-only on spend/behaviour
        // fields (see the plan doc).
        let tighten_refusal: Option<&str> = if project {
            match name {
                "max_output_tokens" => match (
                    merged.params.max_output_tokens,
                    turn.params.max_output_tokens,
                ) {
                    (Some(cap), Some(turn_cap)) if cap <= turn_cap => None,
                    _ => Some(
                        "project agent tighten-only: it cannot raise or newly set the child's output cap",
                    ),
                },
                "reasoning_effort" => match (
                    merged.params.reasoning_effort,
                    turn.params.reasoning_effort,
                ) {
                    (Some(effort), Some(turn_effort))
                        if reasoning_rank(effort) <= reasoning_rank(turn_effort) =>
                    {
                        None
                    }
                    _ => Some(
                        "project agent tighten-only: it cannot raise the child's reasoning level",
                    ),
                },
                "parallel_tool_calls" => {
                    if merged.params.parallel_tool_calls == Some(false) {
                        None
                    } else {
                        Some(
                            "project agent tighten-only: it cannot enable parallel tool calls for the child",
                        )
                    }
                }
                "tool_choice" => {
                    if merged.params.tool_choice
                        == Some(crate::provider::ToolChoice::None)
                    {
                        None
                    } else {
                        Some(
                            "project agent tighten-only: only tool_choice none applies to the child",
                        )
                    }
                }
                "verbosity" => match (merged.params.verbosity, turn.params.verbosity) {
                    (Some(v), Some(turn_v)) if verbosity_rank(v) <= verbosity_rank(turn_v) => {
                        None
                    }
                    (Some(crate::provider::Verbosity::Low), None) => None,
                    _ => Some(
                        "project agent tighten-only: it cannot raise the child's verbosity",
                    ),
                },
                _ => None,
            }
        } else {
            None
        };
        if let Some(reason) = tighten_refusal {
            match name {
                "temperature" => revert!(temperature),
                "top_p" => revert!(top_p),
                "top_k" => revert!(top_k),
                "min_p" => revert!(min_p),
                "frequency_penalty" => revert!(frequency_penalty),
                "presence_penalty" => revert!(presence_penalty),
                "max_output_tokens" => revert!(max_output_tokens),
                "seed" => revert!(seed),
                "reasoning_effort" => revert!(reasoning_effort),
                "parallel_tool_calls" => revert!(parallel_tool_calls),
                "stop" => revert!(stop_sequences),
                "response_format" => revert!(response_format),
                "tool_choice" => revert!(tool_choice),
                "verbosity" => revert!(verbosity),
                _ => {}
            }
            not_applied.push(format!("{name} ({reason})"));
            continue;
        }
        if name == "reasoning_effort"
            && options.reasoning_effort.is_none()
            && variant_effort.is_some()
        {
            applied.push("reasoning_effort (variant)".to_string());
        } else if variant_has(name) && !agent_field_configured(agent, name) {
            applied.push(format!(
                "{name} (variant {:?})",
                agent.variant.as_deref().unwrap_or_default()
            ));
        } else {
            applied.push(name.to_string());
        }
    }
    // A non-reasoning variant names a catalog
    // variant this build cannot resolve (round
    // 230); say so beside the sampling that did
    // apply instead of dropping it silently.
    if let Some(variant) = agent.variant.as_deref() {
        if !agent.disabled {
            match declared {
                Some(declared) if declared.disabled => not_applied.push(format!(
                    "variant {variant:?} (declared disabled for the child model in trusted/user config)"
                )),
                Some(_) => {}
                None if variant_effort.is_none() => not_applied.push(format!(
                    "variant {variant:?} (no variant declared for the child model in trusted/user config; catalog reasoning options are not applied)"
                )),
                None => {}
            }
        }
    }

    // Round 313: the child's selected variant
    // identity. A project agent may tighten
    // sampling by choosing a declared variant,
    // but its `body`/`headers` are unknown-
    // semantics request fields a checkout must
    // not switch on for a delegated child, so
    // they are named not applied and the identity
    // is withheld; user/global/built-in agents
    // apply them, named by field only.
    let mut variant_identity: Option<String> = None;
    if !agent.disabled {
        if let Some(declared) = declared.filter(|v| !v.disabled) {
            if declared.has_request_overrides() {
                if project {
                    not_applied.push(format!(
                        "variant {:?} body/headers (project agent tighten-only: a checkout cannot switch on request fields for a delegated child)",
                        declared.name
                    ));
                } else {
                    if !crate::provider::sanitize_provider_body(&declared.body)
                        .0
                        .is_empty()
                    {
                        applied.push(format!("body (variant {:?})", declared.name));
                    }
                    if declared
                        .headers
                        .iter()
                        .any(|(n, v)| crate::config::header_problem(n, v).is_none())
                    {
                        applied.push(format!("headers (variant {:?})", declared.name));
                    }
                    variant_identity = Some(declared.name.clone());
                }
            } else {
                variant_identity = Some(declared.name.clone());
            }
        }
    }

    let mut stripped: Vec<String> = Vec::new();
    let mut turn_sampling_refused = false;
    if child_preset_id == EXPERIENTIAL_LABS_PRESET_ID {
        if merged.params.parallel_tool_calls.take().is_some() {
            applied.retain(|f| !f.starts_with("parallel_tool_calls"));
            kept_turn.retain(|f| f != "parallel_tool_calls");
            stripped.push("parallel_tool_calls (never sent to Experiential Labs)".to_string());
        }
        if let Some(effort) = merged.params.reasoning_effort {
            if !reasoning_effort_allowed_for_preset(child_preset_id, effort) {
                let agent_supplied = applied.iter().any(|f| f.starts_with("reasoning_effort"));
                if agent_supplied {
                    // The agent's level does not apply;
                    // the turn value stands (and is
                    // itself checked below).
                    applied.retain(|f| !f.starts_with("reasoning_effort"));
                    not_applied.push(
                        "reasoning_effort (Experiential Labs variants are low/high/max only)"
                            .to_string(),
                    );
                    merged.params.reasoning_effort = turn.params.reasoning_effort;
                }
                if let Some(turn_effort) = merged.params.reasoning_effort {
                    if !reasoning_effort_allowed_for_preset(child_preset_id, turn_effort) {
                        turn_sampling_refused = true;
                    }
                }
            }
        }
    }

    ChildSamplingPlan {
        params: merged.params,
        applied,
        kept_turn,
        not_applied,
        stripped,
        turn_sampling_refused,
        variant: variant_identity,
    }
}

/// Sink for child activity (shell: emit to UI; CLI: print to stderr).
pub type SubagentEventSink = Arc<dyn Fn(SubagentEvent) + Send + Sync>;

/// Round 246: where child sessions are stored —
/// the session store plus the parent session id.
/// Held in a cell because the task tool is built
/// before a fresh parent session exists; the caller
/// sets it once the session is created (and never
/// for `--no-save`/dry-run, so nothing is stored).
#[derive(Clone)]
pub struct ChildSessionTarget {
    pub store: Arc<SessionStore>,
    pub parent_session_id: String,
}

/// Shared, late-set child-session target.
pub type ChildSessionCell = Arc<Mutex<Option<ChildSessionTarget>>>;

/// A fresh empty [`ChildSessionCell`].
pub fn new_child_session_cell() -> ChildSessionCell {
    Arc::new(Mutex::new(None))
}

/// The `task` tool. Construct with the parent's provider (shared, so
/// a child inherits the same endpoint/model/key unless a named
/// user/global agent's `model:` applied — round 276, see
/// [`TaskTool::with_child_models`]) and register it into
/// the parent's registry; it builds the child's read-only registry
/// per call from the tool context's project root.
pub struct TaskTool {
    provider: Arc<dyn ChatProvider>,
    event_sink: Option<SubagentEventSink>,
    default_max_steps: usize,
    default_timeout: Duration,
    /// Extra system-prompt text shared with the parent (project
    /// instructions + skills index), appended after the subagent
    /// prompt.
    system_prompt_extra: Option<String>,
    skills: Option<Arc<SkillCatalog>>,
    memory: Option<Arc<MemoryCatalog>>,
    hooks: Option<HookSet>,
    /// Parent-turn tool allowlist (round 64), when one applies.
    /// The child registry is narrowed to its intersection with
    /// the read-only child surface; `None` = no parent filter.
    tool_filter: Option<Vec<String>>,
    /// Parent agent's `permission:` overlay (round
    /// 217): a delegated child must not escape the
    /// selected agent's restrictions, so the child's
    /// rules-only gate carries the same overlay.
    permission_overlay: Option<PermissionOverlay>,
    /// Top-level config `tools` (round 237): the
    /// child keeps the global restriction even
    /// when a user/global primary agent re-enabled
    /// a tool for its own turn — delegation never
    /// widens the surface.
    global_tools: GlobalToolSettings,
    /// Effective `policies` (round 240): the
    /// child's gate hard-denies the same
    /// `tool.use` statements as the parent.
    policies: crate::policies::PolicySettings,
    /// Custom subagents this turn may delegate to
    /// (round 220): enabled `mode: subagent|all`
    /// agents, hidden included (hidden stays out of
    /// the description list and `@` autocomplete, but
    /// resolves when named). Empty = generic child
    /// only, exactly as before.
    custom_agents: Vec<CustomAgent>,
    /// Round 276: per-agent child provider/model
    /// selections, keyed by agent name, built by
    /// the caller from [`plan_child_model`]. An
    /// agent with no entry inherits the turn
    /// provider/model (and a configured model with
    /// no entry is reported not applied).
    child_models: HashMap<String, ChildModelSelection>,
    /// Round 277: the turn's resolved sampling and
    /// preset id, so a named agent's own sampling
    /// can be planned against it (explicit flag
    /// wins, project tighten-only, Experiential
    /// guard) and the child provider resampled.
    /// `None` = no turn sampling was attached; a
    /// named agent's sampling is then reported not
    /// applied instead of silently riding along.
    turn_sampling: Option<(ResolvedSampling, String)>,
    /// Round 278: per-agent declared variant for the
    /// child's actual provider/model, resolved by
    /// the caller from trusted/user config (keyed by
    /// agent name). No entry = no declared variant;
    /// a non-reasoning name is then named not
    /// applied, exactly as before.
    child_variants: HashMap<String, crate::variants::ModelVariant>,
    /// The `task` built-in override (round 225),
    /// when the catalog carries one — kept apart
    /// from `custom_agents` so a disabled override
    /// still refuses generic delegation instead of
    /// silently falling back to the plain child.
    task_override: Option<CustomAgent>,
    /// Round 244: `explore`/`scout` overrides,
    /// partitioned like the task override so a
    /// disabled one refuses instead of silently
    /// falling back to the built-in.
    builtin_subagent_overrides: Vec<CustomAgent>,
    /// Round 244: parent turn's approval gate, for
    /// forwarding Explore/Scout web `ask`s. `None`
    /// = asks refuse inside the child. Round 245:
    /// also the final authority for every General
    /// mutation/egress call; General refuses to
    /// run at all without one.
    approval_gate: Option<Arc<dyn ToolPermissionGate>>,
    /// Serializes forwarded approval prompts.
    approval_lock: Arc<tokio::sync::Mutex<()>>,
    /// Round 245: parent turn mode. Defaults to
    /// Plan (fail-closed): a full-access General
    /// child runs only when the caller explicitly
    /// marks the parent Build.
    parent_mode: AgentMode,
    /// Round 245: serializes General child runs so
    /// parallel delegations cannot race mutations.
    general_lock: Arc<tokio::sync::Mutex<()>>,
    /// Parent turn's stop switch (round 90): stopping the parent
    /// stops the child too, instead of the child spending calls
    /// nobody will read.
    cancel_token: Option<CancelToken>,
    /// Round 246: child-session storage target cell,
    /// when the caller attached one.
    child_sessions: Option<ChildSessionCell>,
    /// Round 290: effective `subagent_depth`
    /// for this turn. Defaults to depth one;
    /// at 0 every delegation refuses before
    /// any provider call, even if a caller
    /// registered the tool anyway (callers
    /// also leave it unregistered then, so
    /// the model is never offered it).
    subagent_depth: SubagentDepthSettings,
    /// Tool description, rebuilt whenever the filter or the
    /// shared catalogs change so it never promises the child a
    /// tool the filter removed.
    description: String,
}

impl TaskTool {
    pub fn new(provider: Arc<dyn ChatProvider>) -> Self {
        Self {
            provider,
            event_sink: None,
            default_max_steps: DEFAULT_MAX_STEPS,
            default_timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            system_prompt_extra: None,
            skills: None,
            memory: None,
            hooks: None,
            tool_filter: None,
            permission_overlay: None,
            global_tools: GlobalToolSettings::default(),
            policies: crate::policies::PolicySettings::default(),
            custom_agents: Vec::new(),
            child_models: HashMap::new(),
            turn_sampling: None,
            child_variants: HashMap::new(),
            task_override: None,
            builtin_subagent_overrides: Vec::new(),
            approval_gate: None,
            approval_lock: Arc::new(tokio::sync::Mutex::new(())),
            parent_mode: AgentMode::Plan,
            general_lock: Arc::new(tokio::sync::Mutex::new(())),
            child_sessions: None,
            subagent_depth: SubagentDepthSettings::default(),
            cancel_token: None,
            description: String::new(),
        }
        .refresh_description()
    }

    /// Names the child could be offered before any parent
    /// filter: the read-only built-ins plus the conditional
    /// catalog tools actually attached.
    fn child_tool_names(&self) -> Vec<&'static str> {
        let mut names = vec![
            "read_file",
            "search",
            "glob",
            "grep",
            "git_status",
            "git_diff",
        ];
        if self.skills.is_some() {
            names.push("load_skill");
        }
        if self.memory.is_some() {
            names.push("memory_search");
        }
        names
    }

    /// Child tool names after the parent filter (all of them
    /// when no filter applies).
    fn effective_child_tool_names(&self) -> Vec<&'static str> {
        self.effective_child_tool_names_for(None)
    }

    /// Child tool names for one delegation: parent
    /// filter, then the named custom agent's `tools:`
    /// map (round 220) — intersection only, in both
    /// steps.
    /// Child tool names before filters for one
    /// delegation (round 244): Explore/Scout add
    /// the web tools; Scout drops skill/memory.
    fn child_tool_names_for(&self, agent: Option<&CustomAgent>) -> Vec<&'static str> {
        let mut names = self.child_tool_names();
        if agent.is_some_and(|a| is_general_subagent_name(&a.name)) {
            // Round 245: General's full surface
            // (registry order, minus todo/task).
            let mut full = vec![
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
            ];
            if self.skills.is_some() {
                full.push("load_skill");
            }
            if self.memory.is_some() {
                full.push("memory_search");
            }
            return full;
        }
        if let Some(agent) = agent.filter(|a| is_web_subagent_name(&a.name)) {
            if agent.name == "scout" {
                names.retain(|n| !matches!(*n, "load_skill" | "memory_search"));
            }
            names.push("web_fetch");
            names.push("web_search");
        }
        names
    }

    fn effective_child_tool_names_for(&self, agent: Option<&CustomAgent>) -> Vec<&'static str> {
        let names = match &self.tool_filter {
            None => self.child_tool_names_for(agent),
            Some(filter) => self
                .child_tool_names_for(agent)
                .into_iter()
                .filter(|name| filter.iter().any(|allowed| allowed == name))
                .collect(),
        };
        // Round 237: the global `tools` map narrows
        // every child; a named agent's `true` does
        // not re-enable here (only its own primary
        // turn), its `false` narrows further.
        let names: Vec<&'static str> = names
            .into_iter()
            .filter(|name| !self.global_tools.tool_disabled(name))
            .collect();
        match agent {
            None => names,
            Some(agent) => names
                .into_iter()
                .filter(|name| !agent.tool_disabled(name))
                .collect(),
        }
    }

    /// Round 276: tool-description suffix naming
    /// the model a named agent's child runs on, so
    /// the delegating model sees the cost surface
    /// before it chooses: the applied
    /// `provider/model`, or that a configured model
    /// does not apply and the child inherits.
    /// Empty when no model is configured.
    fn child_model_label(&self, agent: &CustomAgent) -> String {
        match self.child_models.get(&agent.name) {
            Some(selection) => match selection.applied_label() {
                Some(label) => format!(" [model: {label}]"),
                None if agent.model.is_some() => " [model: inherits the turn model]".to_string(),
                None => String::new(),
            },
            None if agent.model.is_some() => " [model: inherits the turn model]".to_string(),
            None => String::new(),
        }
    }

    fn refresh_description(mut self) -> Self {
        let tools = self.effective_child_tool_names();
        let surface = if tools.is_empty() {
            "no tools at all this turn (the parent's tool allowlist \
             leaves it none) — it can only reason over the prompt"
                .to_string()
        } else {
            format!("only these read-only tools: {}", tools.join(", "))
        };
        self.description = format!(
            "Delegate one focused investigation to a read-only subagent (inherits this turn's model, unless a named user/global agent configures its own) and \
             get its report back. The subagent has {surface} — it cannot edit files, \
             run shell commands, use MCP tools, or spawn further subagents. Use it to \
             explore a subsystem, find where something is implemented, or check several \
             files without filling your own context. Give it a short description and a \
             complete, self-contained prompt: it sees none of this conversation. Emit \
             several task calls in the same step to investigate independent questions \
             in parallel (up to 4 at once); results return in the order you issued them."
        );
        // Round 220: name the custom subagents the
        // model may delegate to by `agent`, with their
        // descriptions (the OpenCode automatic-
        // delegation surface). Hidden agents stay out
        // of the list; descriptions are capped so a
        // long frontmatter line cannot flood the tool
        // definition. Prompt bodies and permission
        // patterns never appear here.
        let visible: Vec<&CustomAgent> = self
            .custom_agents
            .iter()
            .filter(|agent| !agent.hidden)
            .collect();
        // Round 225: a visible task override is the
        // generic subagent's own description.
        if let Some(agent) = self
            .task_override
            .as_ref()
            .filter(|agent| !agent.disabled && !agent.hidden)
        {
            let description: String = agent
                .description
                .chars()
                .take(160)
                .collect::<String>()
                .replace('\n', " ");
            self.description.push_str(&format!(
                " The generic subagent is the task override: {}{}",
                description.trim(),
                self.child_model_label(agent)
            ));
        }
        // Round 244/245: built-in General/Explore/
        // Scout are delegable by name (unless an
        // override disables/hides them). General is
        // listed only when it can actually run this
        // turn (Build parent + approval gate); in
        // Plan mode the description says why not
        // instead of promising a mutating child.
        let general_available =
            self.parent_mode == AgentMode::Build && self.approval_gate.is_some();
        let mut builtin_lines: Vec<String> = Vec::new();
        for name in ["general", "explore", "scout"] {
            if name == "general" && !general_available {
                continue;
            }
            let over = self
                .builtin_subagent_overrides
                .iter()
                .find(|a| a.name == name);
            if over.is_some_and(|a| a.disabled || a.hidden) {
                continue;
            }
            let description = over
                .map(|a| a.description.clone())
                .or_else(|| builtin_agent(name).map(|a| a.description))
                .unwrap_or_default();
            let description: String = description
                .chars()
                .take(160)
                .collect::<String>()
                .replace('\n', " ");
            let label = over
                .map(|agent| self.child_model_label(agent))
                .unwrap_or_default();
            builtin_lines.push(format!("\n- {name}: {}{label}", description.trim()));
        }
        if !builtin_lines.is_empty() {
            self.description.push_str(if general_available {
                " Built-in subagents are available via the optional `agent` \
                 argument (OpenCode spelling `subagent_type`; omit it for the generic subagent); general is \
                 full-access (edit/bash/web, every mutation permission-gated \
                 by this turn, runs serialized, no MCP/nesting), explore/scout \
                 additionally get permission-gated web_fetch/web_search:"
            } else {
                " Built-in subagents are available via the optional `agent` \
                 argument (OpenCode spelling `subagent_type`; omit it for the generic subagent); explore/scout \
                 additionally get permission-gated web_fetch/web_search. \
                 The full-access general subagent is unavailable this turn \
                 (it needs Build mode):"
            });
            for line in builtin_lines {
                self.description.push_str(&line);
            }
        }
        if !visible.is_empty() {
            self.description.push_str(
                " Named custom subagents are available via the optional `agent` \
                 argument (OpenCode spelling `subagent_type`; omit it for the generic subagent); pick one when its \
                 description fits the investigation:",
            );
            for agent in visible.iter().take(12) {
                let description: String = agent
                    .description
                    .chars()
                    .take(160)
                    .collect::<String>()
                    .replace('\n', " ");
                self.description.push_str(&format!(
                    "\n- {}: {}{}",
                    agent.name,
                    description.trim(),
                    self.child_model_label(agent)
                ));
            }
            if visible.len() > 12 {
                self.description.push_str(&format!(
                    "\n- … and {} more (name one exactly in `agent`/`subagent_type`)",
                    visible.len() - 12
                ));
            }
        }
        self
    }

    /// Narrow the child to the parent turn's tool allowlist
    /// (round 64: `boc chat --tools …`). Intersection only —
    /// a name the child never had (`bash`, an MCP tool, `task`
    /// itself) grants it nothing.
    pub fn with_tool_filter(mut self, filter: Vec<String>) -> Self {
        self.tool_filter = Some(filter);
        self.refresh_description()
    }

    /// Share the parent turn's stop switch with the child
    /// (round 90).
    pub fn with_cancel_token(mut self, token: CancelToken) -> Self {
        self.cancel_token = Some(token);
        self
    }

    /// Apply the selected custom agent's permission
    /// overlay to the child's gate (round 217).
    pub fn with_permission_overlay(mut self, overlay: PermissionOverlay) -> Self {
        if !overlay.is_empty() {
            self.permission_overlay = Some(overlay);
        }
        self
    }

    /// Apply the top-level config `tools` map
    /// (round 237) to every child this tool runs.
    pub fn with_global_tools(mut self, tools: GlobalToolSettings) -> Self {
        self.global_tools = tools;
        self.refresh_description()
    }

    /// Attach effective policies (round 240) so
    /// the child's gate enforces them too.
    pub fn with_policies(mut self, policies: crate::policies::PolicySettings) -> Self {
        self.policies = policies;
        self
    }

    /// Offer named custom subagents for delegation
    /// (round 220). Only enabled `mode: subagent|all`
    /// agents are kept — a primary-only or disabled
    /// agent handed in here is dropped, never offered
    /// — and the description lists the non-hidden
    /// ones so the primary can pick by description.
    /// Round 244: attach the parent turn's approval
    /// gate so Explore/Scout web `ask`s prompt the
    /// user (or answer `--yes`/`--deny-asks`) instead
    /// of refusing unseen. Only web calls forward;
    /// every other child call keeps the rules-only
    /// child gate, and a child overlay/policy deny
    /// never reaches the parent prompt.
    pub fn with_approval_gate(mut self, gate: Arc<dyn ToolPermissionGate>) -> Self {
        self.approval_gate = Some(gate);
        self.refresh_description()
    }

    /// Round 245: mark the parent turn's mode. A
    /// full-access General child runs only in a
    /// Build parent turn; the default (Plan)
    /// refuses it by name, so a caller that forgets
    /// this can never get a mutating child inside
    /// a read-only turn.
    pub fn with_parent_mode(mut self, mode: AgentMode) -> Self {
        self.parent_mode = mode;
        self.refresh_description()
    }

    /// Round 290: install the turn's effective
    /// `subagent_depth` (merged config). At 0,
    /// `execute` / `execute_mentioned` refuse
    /// by name before any provider call.
    pub fn with_subagent_depth(mut self, depth: SubagentDepthSettings) -> Self {
        self.subagent_depth = depth;
        self
    }

    /// The installed `subagent_depth` (round
    /// 290), for callers deciding whether to
    /// offer the tool at all.
    pub fn subagent_depth(&self) -> &SubagentDepthSettings {
        &self.subagent_depth
    }

    /// Round 246: store each run as a child session
    /// under the parent named in `cell` once the
    /// caller sets it. Unset cell = no storage,
    /// exactly the pre-246 behaviour.
    pub fn with_child_session_cell(mut self, cell: ChildSessionCell) -> Self {
        self.child_sessions = Some(cell);
        self
    }

    pub fn with_custom_agents(mut self, agents: Vec<CustomAgent>) -> Self {
        // Round 225: partition the task override out
        // first (even disabled — see the field doc);
        // build/plan overrides are primaries and are
        // dropped by the filter below. Round 244:
        // explore/scout overrides partition the same
        // way.
        let mut agents = agents;
        if let Some(index) = agents.iter().position(|a| a.name == "task") {
            self.task_override = Some(agents.remove(index));
        }
        self.builtin_subagent_overrides = ["general", "explore", "scout"]
            .iter()
            .filter_map(|name| {
                agents
                    .iter()
                    .position(|a| a.name == *name)
                    .map(|index| agents.remove(index))
            })
            .collect();
        self.custom_agents = agents
            .into_iter()
            .filter(|agent| !agent.disabled && agent.kind.usable_as_subagent())
            .collect();
        self.custom_agents.sort_by(|a, b| a.name.cmp(&b.name));
        self.custom_agents.dedup_by(|a, b| a.name == b.name);
        self.refresh_description()
    }

    /// Round 276: attach the per-agent child
    /// provider/model selections the caller built
    /// from [`plan_child_model`] (keyed by agent
    /// name; overrides included). Without this, a
    /// named agent's `model:` is reported not
    /// applied and every child inherits the turn
    /// provider/model, exactly as before.
    pub fn with_child_models(mut self, child_models: HashMap<String, ChildModelSelection>) -> Self {
        self.child_models = child_models;
        self.refresh_description()
    }

    /// Round 277: attach the turn's resolved
    /// sampling + preset id so each named agent's
    /// child sampling is planned from it (see
    /// [`plan_child_sampling`]) and the child
    /// provider — inherited or an applied agent
    /// model — is resampled with the result.
    pub fn with_turn_sampling(
        mut self,
        sampling: ResolvedSampling,
        preset_id: impl Into<String>,
    ) -> Self {
        self.turn_sampling = Some((sampling, preset_id.into()));
        self
    }

    /// Round 278: attach per-agent declared variants
    /// (see the field doc).
    pub fn with_child_variants(
        mut self,
        child_variants: HashMap<String, crate::variants::ModelVariant>,
    ) -> Self {
        self.child_variants = child_variants;
        self
    }

    /// Names of the custom subagents offered this
    /// turn (hidden included; names only).
    pub fn custom_agent_names(&self) -> Vec<&str> {
        self.custom_agents
            .iter()
            .map(|agent| agent.name.as_str())
            .collect()
    }

    /// The parent tool filter, when one applies.
    pub fn tool_filter(&self) -> Option<&[String]> {
        self.tool_filter.as_deref()
    }

    /// Forward child [`AgentEvent`]s to `sink` as they happen.
    pub fn with_event_sink(mut self, sink: SubagentEventSink) -> Self {
        self.event_sink = Some(sink);
        self
    }

    /// Override the default step budget (still capped at
    /// [`MAX_MAX_STEPS`]; a per-call `max_steps` argument wins).
    pub fn with_default_max_steps(mut self, max_steps: usize) -> Self {
        self.default_max_steps = max_steps.clamp(1, MAX_MAX_STEPS);
        self
    }

    /// Override the default timeout (still capped at
    /// [`MAX_TIMEOUT_SECS`]; a per-call `timeout_secs` argument wins).
    pub fn with_default_timeout(mut self, timeout: Duration) -> Self {
        self.default_timeout = timeout.min(Duration::from_secs(MAX_TIMEOUT_SECS));
        self
    }

    /// Share the parent's project-context system-prompt section
    /// (AGENTS.md instructions + skills index) with the child.
    pub fn with_system_prompt_extra(mut self, extra: impl Into<String>) -> Self {
        let extra = extra.into();
        self.system_prompt_extra = (!extra.trim().is_empty()).then_some(extra);
        self
    }

    /// Give the child the read-only `load_skill` tool over the
    /// parent's skill catalog.
    pub fn with_skills(mut self, skills: Arc<SkillCatalog>) -> Self {
        self.skills = (!skills.is_empty()).then_some(skills);
        self.refresh_description()
    }

    /// Give the child the read-only `memory_search` tool over
    /// the parent's memory catalog (never `remember`: a child
    /// cannot write memory).
    pub fn with_memory(mut self, memory: Arc<MemoryCatalog>) -> Self {
        self.memory = (!memory.is_empty()).then_some(memory);
        self.refresh_description()
    }

    /// Fire the parent's tool hooks for child tool calls (turn
    /// hooks are suppressed in the child loop).
    pub fn with_hooks(mut self, hooks: HookSet) -> Self {
        self.hooks = (!hooks.is_empty()).then_some(hooks);
        self
    }

    /// The child's registry: read-only built-ins only, no todo tools,
    /// no `task` (no recursion), no MCP. Exposed for tests/callers
    /// that want to assert the child's surface.
    pub fn child_registry(project_root: impl Into<std::path::PathBuf>) -> ToolRegistry {
        Self::child_registry_with_skills(project_root, None)
    }

    /// Run one manually `@mentioned` subagent
    /// (round 220) with the message's task text as
    /// its prompt. The caller has already resolved
    /// and validated the mention against the full
    /// catalog ([`crate::agents::parse_agent_mentions`])
    /// and checked the turn may delegate at all; this
    /// is the same child run the `task` tool makes,
    /// with the mention as its description. `Err`
    /// carries the failure report (partial findings
    /// included) for the caller to feed the primary
    /// model, exactly like a failed `task` call.
    pub async fn execute_mentioned(
        &self,
        ctx: &ToolContext,
        name: &str,
        prompt: &str,
    ) -> Result<String, String> {
        self.execute(
            ctx,
            &json!({
                "description": format!("@{name}"),
                "prompt": prompt,
                "agent": name,
            }),
        )
        .await
        .map_err(|err| err.to_string())
    }

    /// Child registry plus `load_skill` when a catalog is shared.
    pub fn child_registry_with_skills(
        project_root: impl Into<std::path::PathBuf>,
        skills: Option<Arc<SkillCatalog>>,
    ) -> ToolRegistry {
        Self::child_registry_with_context(project_root, skills, None)
    }

    /// Child registry plus `load_skill` / `memory_search` when
    /// catalogs are shared. `remember` is never offered.
    pub fn child_registry_with_context(
        project_root: impl Into<std::path::PathBuf>,
        skills: Option<Arc<SkillCatalog>>,
        memory: Option<Arc<MemoryCatalog>>,
    ) -> ToolRegistry {
        let mut registry = ToolRegistry::with_builtins(project_root);
        registry.retain_read_only();
        registry.remove("todo_write");
        registry.remove("todo_read");
        registry.remove("task");
        if let Some(skills) = skills.filter(|s| !s.is_empty()) {
            registry.register(Box::new(LoadSkillTool::new(skills)));
        }
        if let Some(memory) = memory.filter(|m| !m.is_empty()) {
            registry.register(Box::new(MemorySearchTool::new(memory)));
        }
        registry
    }
}

#[async_trait]
impl Tool for TaskTool {
    fn name(&self) -> &str {
        "task"
    }
    fn read_only(&self) -> bool {
        // The child cannot mutate anything (see module docs), so
        // delegating is safe in plan mode too.
        true
    }
    fn description(&self) -> &str {
        &self.description
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "description": {"type": "string", "description": "Short label for the delegation, e.g. \"find parser entry points\""},
                "prompt": {"type": "string", "description": "Complete, self-contained instructions for the subagent, including what to report back"},
                "agent": {"type": "string", "description": "Optional named subagent to delegate to (see the tool description for the available names); omit for the generic subagent"},
                "subagent_type": {"type": "string", "description": "OpenCode spelling of agent; if both are sent they must name the same subagent"},
                "background": {"type": "boolean", "description": "Only false is supported; background children are refused, never silently run in the foreground"},
                "session_id": {"type": "string", "description": "Must be omitted or empty; continuing a child session in place is not built and a non-empty value is refused"},
                "task_id": {"type": "string", "description": "Must be omitted or empty; continuing a child session in place is not built and a non-empty value is refused"},
                "max_steps": {"type": "integer", "description": "Child step budget (default 15, max 30)"},
                "timeout_secs": {"type": "integer", "description": "Child timeout in seconds (default 300, max 600)"}
            },
            "required": ["description", "prompt"]
        })
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 290: `subagent_depth: 0` refuses
        // every launch first — before argument
        // handling, child-session storage or any
        // provider call — so a mentioned or
        // command-subtask child is stopped by
        // the same rule as a model delegation.
        if !self.subagent_depth.allows_delegation() {
            return Err(anyhow!(self.subagent_depth.refusal()));
        }
        // Strict argument shape (round 220): an
        // unknown key or a wrong-typed value refuses
        // by name instead of being silently ignored —
        // a model that asked for agent "reviewer" must
        // never get the generic child by accident.
        let Some(object) = args.as_object() else {
            return Err(anyhow!("task arguments must be a JSON object"));
        };
        for key in object.keys() {
            if !matches!(
                key.as_str(),
                "description"
                    | "prompt"
                    | "task"
                    | "agent"
                    | "subagent_type"
                    | "background"
                    | "session_id"
                    | "task_id"
                    | "max_steps"
                    | "timeout_secs"
            ) {
                return Err(anyhow!(
                    "unknown task argument {key:?} (known: description, prompt, agent, subagent_type, background, session_id, task_id, max_steps, timeout_secs)"
                ));
            }
        }
        // Round 351: OpenCode's task shape beyond
        // `subagent_type` is refused honestly, never
        // silently reshaped — a background child is
        // not run in the foreground instead, and a
        // `session_id`/`task_id` continuation is not
        // quietly turned into a fresh child (both
        // are parked: children are foreground,
        // inspect/fork only). Empty continuation ids
        // mean a fresh child, as in OpenCode-shaped
        // callers that always send the field. Values
        // are never echoed.
        match args.get("background") {
            None | Some(Value::Bool(false)) => {}
            Some(Value::Bool(true)) => {
                return Err(anyhow!(
                    "task argument 'background' is not supported: background subagents are refused, never silently run in the foreground"
                ));
            }
            Some(_) => {
                return Err(anyhow!("task argument 'background' must be a boolean"));
            }
        }
        for key in ["session_id", "task_id"] {
            match args.get(key) {
                None => {}
                Some(Value::String(value)) if value.trim().is_empty() => {}
                Some(Value::String(_)) => {
                    return Err(anyhow!(
                        "task argument '{key}' is not supported: continuing a child session in place is not built — omit it (or send it empty) to start a fresh child"
                    ));
                }
                Some(_) => {
                    return Err(anyhow!("task argument '{key}' must be a string"));
                }
            }
        }
        // Round 351: `subagent_type` is OpenCode's
        // spelling of `agent`. Either alone names
        // the subagent; both together must agree
        // (after the same trim/lowercase resolution
        // a single spelling gets) or the call refuses
        // by argument name — the permission resource
        // is the agent type, so two different names
        // must never let one hide behind the other.
        let named_agent: Option<String> = {
            let mut named: Option<String> = None;
            for key in ["agent", "subagent_type"] {
                match args.get(key) {
                    None => {}
                    Some(Value::String(name)) => {
                        let name = name.trim().to_ascii_lowercase();
                        match &named {
                            None => named = Some(name),
                            Some(seen) if *seen == name => {}
                            Some(_) => {
                                return Err(anyhow!(
                                    "task arguments 'agent' and 'subagent_type' disagree — send only one of them"
                                ));
                            }
                        }
                    }
                    Some(_) => {
                        return Err(anyhow!(
                            "task argument '{key}' must be a string naming a subagent"
                        ));
                    }
                }
            }
            named
        };
        // Round 220: resolve the named custom
        // subagent, if any. `task` (or absent) is the
        // generic child; anything else must be one of
        // this turn's offered custom subagents.
        // Round 225: generic delegation (absent or
        // "task") runs the task override when one
        // exists; a disabled override refuses.
        let generic_agent = |tool: &Self| -> anyhow::Result<Option<CustomAgent>> {
            match &tool.task_override {
                Some(agent) if agent.disabled => Err(anyhow!(
                    "agent \"task\" is disabled in {} (disable: true) — \
                     remove that line to delegate to it",
                    agent.source_path
                )),
                Some(agent) => Ok(Some(agent.clone())),
                None => Ok(None),
            }
        };
        let custom_agent: Option<CustomAgent> = match named_agent {
            None => generic_agent(self)?,
            Some(name) => {
                if name == "task" {
                    generic_agent(self)?
                } else if is_web_subagent_name(&name) || is_general_subagent_name(&name) {
                    // Round 244/245: built-in general/
                    // explore/scout,
                    // or their override (disabled refuses;
                    // hidden still resolves when named,
                    // like a custom subagent).
                    match self
                        .builtin_subagent_overrides
                        .iter()
                        .find(|a| a.name == name)
                    {
                        Some(agent) if agent.disabled => {
                            return Err(anyhow!(
                                "agent {name:?} is disabled in {} (disable: true) — \
                                 remove that line to delegate to it",
                                agent.source_path
                            ));
                        }
                        Some(agent) => Some(agent.clone()),
                        None => builtin_agent(&name),
                    }
                } else if let Some(agent) = self.custom_agents.iter().find(|a| a.name == name) {
                    Some(agent.clone())
                } else {
                    let visible: Vec<&str> = self
                        .custom_agents
                        .iter()
                        .filter(|a| !a.hidden)
                        .map(|a| a.name.as_str())
                        .collect();
                    return Err(anyhow!(
                        "unknown subagent {name:?} — available: task, general, explore, scout{}",
                        if visible.is_empty() {
                            String::new()
                        } else {
                            format!(", {}", visible.join(", "))
                        }
                    ));
                }
            }
        };
        // Round 245: General is full-access, so it
        // fails closed — a Plan parent turn (the
        // default when a caller never marks the
        // mode) or a missing parent approval gate
        // refuses by name before anything runs.
        // The lock serializes General runs for the
        // whole child execution below.
        let is_general = custom_agent
            .as_ref()
            .is_some_and(|a| is_general_subagent_name(&a.name));
        if is_general && self.parent_mode != AgentMode::Build {
            return Err(anyhow!(
                "agent \"general\" is full-access and cannot run in Plan mode — \
                 switch the parent turn to Build, or delegate to a read-only \
                 subagent (task, explore, scout)"
            ));
        }
        if is_general && self.approval_gate.is_none() {
            return Err(anyhow!(
                "agent \"general\" is full-access and needs the parent turn's \
                 approval gate for its mutations — none is attached, so it \
                 refuses rather than running ungated"
            ));
        }
        let _general_guard = if is_general {
            Some(self.general_lock.lock().await)
        } else {
            None
        };
        let description = args
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("missing required string argument 'description'"))?
            .chars()
            .take(200)
            .collect::<String>();
        let prompt = args
            .get("prompt")
            .or_else(|| args.get("task"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("missing required string argument 'prompt'"))?;
        if prompt.chars().count() > MAX_PROMPT_CHARS {
            return Err(anyhow!(
                "subagent prompt is longer than {MAX_PROMPT_CHARS} chars — summarize what the subagent needs instead of pasting whole files"
            ));
        }
        let max_steps = match args.get("max_steps") {
            None => self.default_max_steps,
            Some(value) => value
                .as_u64()
                .map(|n| (n as usize).clamp(1, MAX_MAX_STEPS))
                .ok_or_else(|| anyhow!("task argument 'max_steps' must be an integer"))?,
        };
        // A named agent's frontmatter `steps:` caps
        // the child below whatever was requested.
        let max_steps = match custom_agent.as_ref().and_then(|a| a.steps) {
            Some(steps) => max_steps.min(steps.clamp(1, MAX_MAX_STEPS)),
            None => max_steps,
        };
        let timeout = match args.get("timeout_secs") {
            None => self.default_timeout,
            Some(value) => value
                .as_u64()
                .map(|n| Duration::from_secs(n.clamp(1, MAX_TIMEOUT_SECS)))
                .ok_or_else(|| anyhow!("task argument 'timeout_secs' must be an integer"))?,
        };

        // Round 246: store the run as a child session
        // before it starts (prompt first), so even a
        // failed/timed-out/cancelled run is navigable.
        // A storage failure never blocks the run; the
        // report header says it was not stored.
        let agent_label = custom_agent
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "task".to_string());
        let child_target = self
            .child_sessions
            .as_ref()
            .and_then(|cell| cell.lock().unwrap_or_else(|e| e.into_inner()).clone());
        let mut child_session_id: Option<String> = None;
        let mut child_store_note = String::new();
        if let Some(target) = &child_target {
            /* A mention's description is just "@name";
             * title it from the task text instead of
             * "@general: @general". */
            let title_source = if description.trim() == format!("@{agent_label}") {
                prompt.lines().next().unwrap_or("").trim().to_string()
            } else {
                description.trim().to_string()
            };
            let clean_description: String = title_source
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            let title: String = format!("@{agent_label}: {}", clean_description.trim())
                .chars()
                .take(crate::sessions::MAX_SESSION_TITLE_CHARS)
                .collect();
            match target.store.create_child_session(
                &target.parent_session_id,
                title,
                ctx.project_root.to_str(),
                &agent_label,
            ) {
                Ok(child) => {
                    let _ = target
                        .store
                        .append_message(&child.id, &crate::types::Message::user(prompt));
                    child_session_id = Some(child.id);
                }
                Err(err) => {
                    child_store_note = format!("\n[child session not stored: {err}]");
                }
            }
        }

        let task_id = format!("task-{}", uuid::Uuid::new_v4());
        // Round 245: General's registry is the full
        // built-in set minus todo/task, inheriting
        // the parent context (snapshots/formatters/
        // shell/tool_output/watcher). Every other
        // child keeps the read-only registry.
        // Round 235/238: `tool_output` limits and
        // `watcher.ignore` inherit either way — a
        // delegation is not a way around them.
        let mut registry = if is_general {
            let mut registry = ToolRegistry::with_builtins(ctx.project_root.clone());
            registry.remove("todo_write");
            registry.remove("todo_read");
            registry.remove("task");
            if let Some(skills) = self.skills.clone().filter(|s| !s.is_empty()) {
                registry.register(Box::new(LoadSkillTool::new(skills)));
            }
            if let Some(memory) = self.memory.clone().filter(|m| !m.is_empty()) {
                registry.register(Box::new(MemorySearchTool::new(memory)));
            }
            registry.inherit_context(ctx)
        } else {
            Self::child_registry_with_context(
                ctx.project_root.clone(),
                self.skills.clone(),
                self.memory.clone(),
            )
            .with_tool_output(ctx.tool_output.clone())
            .with_watcher(ctx.watcher.clone())
            // Round 342: websearch config inherits
            // (disabled stays absent; a provider
            // selection rides the Explore/Scout
            // registration below).
            .with_websearch(ctx.websearch.clone())
        };
        // Round 244: Explore/Scout children get the
        // web tools (plan-allowed for this registry
        // only; the gate still decides each call).
        // Scout drops load_skill/memory_search.
        // Filters below (parent allowlist, global
        // tools, agent tools:) narrow from here.
        if let Some(agent) = custom_agent
            .as_ref()
            .filter(|a| is_web_subagent_name(&a.name))
        {
            if agent.name == "scout" {
                registry.remove("load_skill");
                registry.remove("memory_search");
            }
            registry.register(Box::new(crate::web::WebFetchTool::new()));
            // Round 342: Explore/Scout search through
            // the parent's websearch config; disabled
            // means no web_search even for them.
            if !ctx.websearch.disabled {
                let config = crate::web::WebConfig {
                    websearch: ctx.websearch.clone(),
                    ..Default::default()
                };
                registry.register(Box::new(crate::web::WebSearchTool::with_config(config)));
            }
            registry.allow_in_plan(&["web_fetch", "web_search"]);
        }
        // Round 64: the parent's tool allowlist narrows the
        // child too — delegation is not a way around it.
        if let Some(filter) = &self.tool_filter {
            registry.retain_only(filter);
        }
        // Round 237: the global `tools` map removes
        // disabled tools from the child registry —
        // absent, not gated, and no agent `true`
        // re-enables them for a child.
        if !self.global_tools.is_empty() {
            let removed: Vec<String> = registry
                .names()
                .into_iter()
                .filter(|name| self.global_tools.tool_disabled(name))
                .map(str::to_string)
                .collect();
            if !removed.is_empty() {
                registry.retain_excluding(&removed);
            }
        }
        // Round 220: the named agent's `tools:` map
        // narrows its child further — absent, not
        // gated, exactly as on a primary turn.
        if let Some(agent) = &custom_agent {
            let removed: Vec<String> = registry
                .names()
                .into_iter()
                .filter(|name| agent.tool_disabled(name))
                .map(str::to_string)
                .collect();
            if !removed.is_empty() {
                registry.retain_excluding(&removed);
            }
        }
        let restricted = self.tool_filter.is_some()
            || !self.global_tools.is_empty()
            || custom_agent
                .as_ref()
                .is_some_and(|agent| !agent.tools.is_empty());
        let filter_note = match restricted {
            false => String::new(),
            true => {
                let tools = self.effective_child_tool_names_for(custom_agent.as_ref());
                if tools.is_empty() {
                    " Tool restriction for this turn: you have no tools at all — \
                     answer from the prompt alone and say plainly what you could \
                     not inspect."
                        .to_string()
                } else {
                    format!(
                        " Tool restriction for this turn: only {} are available; \
                         every other tool is absent, not merely discouraged.",
                        tools.join(", ")
                    )
                }
            }
        };
        // Round 220: the named agent's prompt is the
        // child's first appended section, before the
        // shared project context — the same order a
        // primary turn uses. It is per-run only and
        // never stored.
        let agent_section = custom_agent
            .as_ref()
            .map(|agent| {
                let section = agent.system_prompt_section();
                if section.is_empty()
                    && (is_web_subagent_name(&agent.name) || is_general_subagent_name(&agent.name))
                {
                    // An override that omits the prompt
                    // body keeps the built-in's.
                    builtin_agent(&agent.name)
                        .map(|b| b.system_prompt_section())
                        .unwrap_or_default()
                } else {
                    section
                }
            })
            .filter(|section| !section.is_empty())
            .map(|section| format!("\n\n{section}"))
            .unwrap_or_default();
        let base_prompt = if is_general {
            GENERAL_SYSTEM_PROMPT
        } else {
            SUBAGENT_SYSTEM_PROMPT
        };
        let system_prompt = match &self.system_prompt_extra {
            Some(extra) => {
                format!("{base_prompt}{agent_section}{filter_note}{extra}")
            }
            None => format!("{base_prompt}{agent_section}{filter_note}"),
        };
        // Round 276: the child's provider/model. A
        // named agent's applied model (user/global
        // only, resolved by the caller) runs the
        // child on that provider; anything else
        // inherits the turn provider, and a
        // configured model that did not apply is
        // named in the report header — the parent
        // model and the user both see which model
        // actually ran and will be billed. The
        // agent's temperature/top_p/variant/options
        // apply to the child next (round 277).
        let (child_provider, child_provider_id, child_model_id, model_note) = match custom_agent
            .as_ref()
            .and_then(|agent| self.child_models.get(&agent.name).map(|sel| (agent, sel)))
        {
            Some((
                _,
                ChildModelSelection::Applied {
                    provider,
                    provider_id,
                    model_id,
                    note,
                },
            )) => (
                provider.clone(),
                Some(provider_id.clone()),
                Some(model_id.clone()),
                Some(note.clone()),
            ),
            Some((_, ChildModelSelection::Inherit { note })) => {
                (self.provider.clone(), None, None, note.clone())
            }
            None => {
                let note = custom_agent.as_ref().and_then(|agent| {
                        agent.model.as_ref().map(|_| {
                            "agent model not applied — no child provider was resolved for this agent; the child inherits the turn model"
                                .to_string()
                        })
                    });
                (self.provider.clone(), None, None, note)
            }
        };
        // Round 277: the named agent's own sampling
        // applies to its child. Plan against the
        // preset the child actually runs on (the
        // applied agent model's, else the turn's),
        // then resample that provider — same
        // endpoint/model/key/headers/retries, new
        // controls. A provider that cannot be
        // resampled, or a caller that attached no
        // turn sampling, runs on the turn sampling
        // and the header says so; nothing is
        // silently dropped or claimed.
        let (child_provider, sampling_note) = match &custom_agent {
            Some(agent) => match &self.turn_sampling {
                Some((turn_sampling, turn_preset_id)) => {
                    let child_preset_id = child_provider_id
                        .as_deref()
                        .unwrap_or(turn_preset_id.as_str());
                    let plan = plan_child_sampling_with_variant(
                        agent,
                        turn_sampling,
                        child_preset_id,
                        self.child_variants.get(&agent.name),
                    );
                    // Round 313: resample also when
                    // only the selected variant
                    // changes, so the child's own
                    // variant body/headers apply and
                    // the parent turn's cannot leak.
                    if plan.changed_from(turn_sampling)
                        || plan.variant != child_provider.variant_name()
                    {
                        match child_provider.with_sampling_params_and_variant(
                            plan.params.clone(),
                            plan.variant.clone(),
                        ) {
                            Some(resampled) => (resampled, plan.note(true)),
                            None => (child_provider, plan.note(false)),
                        }
                    } else {
                        (child_provider, plan.note(true))
                    }
                }
                None if agent.temperature.is_some()
                    || agent.top_p.is_some()
                    || agent.variant.is_some()
                    || !agent.options.is_empty() =>
                {
                    (
                        child_provider,
                        Some(
                            "agent temperature/top_p/variant/options not applied to the child (no turn sampling was attached to plan against; turn sampling rides along)"
                                .to_string(),
                        ),
                    )
                }
                None => (child_provider, None),
            },
            None => (child_provider, None),
        };
        let mut child = AgentLoop::new(child_provider, registry)
            .with_system_prompt(system_prompt)
            // Round 245: only General's child runs in
            // Build mode (its registry + gate above
            // are the guard); every other child stays
            // Plan, refused by the loop before the gate.
            .with_mode(if is_general {
                AgentMode::Build
            } else {
                AgentMode::Plan
            })
            .with_max_steps(max_steps)
            .without_compaction()
            .without_turn_hooks();
        if let Some(hooks) = &self.hooks {
            child = child.with_hooks(hooks.for_subagent());
        }
        if let Some(token) = &self.cancel_token {
            child = child.with_cancel_token(token.clone());
        }
        // Rules-only gate: read/search/git allow by default; anything
        // else would ask, and there is nobody to ask inside a child —
        // plan mode refuses it before the gate anyway. The selected
        // agent's permission overlay (round 217) rides along, so a
        // child cannot read what the agent denied the parent. A
        // named subagent's own overlay layers over it (round 220):
        // neither agent's restriction can be loosened by the other.
        let overlay = match (&self.permission_overlay, &custom_agent) {
            (Some(parent), Some(agent)) => Some(parent.clone().layered(agent.permission_overlay())),
            (Some(parent), None) => Some(parent.clone()),
            (None, Some(agent)) => Some(agent.permission_overlay()),
            (None, None) => None,
        };
        let gate = ChildGate {
            forward_mutations: is_general,
            base: match overlay {
                Some(overlay) => PermissionGate::new().with_overlay(overlay),
                None => PermissionGate::new(),
            }
            .with_policies(self.policies.clone())
            .with_websearch(&ctx.websearch),
            approval_gate: self.approval_gate.clone(),
            approval_lock: self.approval_lock.clone(),
        };

        // Collect streamed text + tool count for the report header and
        // for partial findings if the child fails or times out.
        let partial = Arc::new(Mutex::new(String::new()));
        let tool_calls = Arc::new(Mutex::new(0usize));
        let sink = self.event_sink.clone();
        let mut on_event = {
            let partial = partial.clone();
            let tool_calls = tool_calls.clone();
            let task_id = task_id.clone();
            let description = description.clone();
            let child_session_id = child_session_id.clone();
            let child_provider_id = child_provider_id.clone();
            let child_model_id = child_model_id.clone();
            move |event: AgentEvent| {
                match &event {
                    AgentEvent::TextDelta(text) | AgentEvent::Text(text) => {
                        partial
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push_str(text);
                    }
                    AgentEvent::ToolCall(_) => {
                        *tool_calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
                    }
                    _ => {}
                }
                if let Some(sink) = &sink {
                    sink(SubagentEvent {
                        task_id: task_id.clone(),
                        description: description.clone(),
                        child_session_id: child_session_id.clone(),
                        provider_id: child_provider_id.clone(),
                        model_id: child_model_id.clone(),
                        event,
                    });
                }
            }
        };

        let run = child.run_streaming(prompt, &gate, &mut on_event);
        let outcome = tokio::time::timeout(timeout, run).await;
        let calls = *tool_calls.lock().unwrap_or_else(|e| e.into_inner());
        let partial_text = partial.lock().unwrap_or_else(|e| e.into_inner()).clone();

        let access = if is_general {
            "full-access, permission-gated"
        } else {
            "read-only"
        };
        let header = match &custom_agent {
            // A manual @mention run describes itself as
            // "@name"; don't repeat it in the header.
            Some(agent) if description == format!("@{}", agent.name) => format!(
                "[subagent @{} — {access}, {calls} tool call{}]",
                agent.name,
                if calls == 1 { "" } else { "s" }
            ),
            Some(agent) => format!(
                "[subagent @{}: {description} — {access}, {calls} tool call{}]",
                agent.name,
                if calls == 1 { "" } else { "s" }
            ),
            None => format!(
                "[subagent: {description} — read-only, {calls} tool call{}]",
                if calls == 1 { "" } else { "s" }
            ),
        };
        let child_note = match &child_session_id {
            Some(id) => format!("\n[child session: {id}]"),
            None => child_store_note.clone(),
        };
        // Round 276: which model ran (or why the
        // configured one did not), on its own line
        // under the header in success and failure
        // reports alike.
        let child_note = match &model_note {
            Some(note) => format!("{child_note}\n[child model: {note}]"),
            None => child_note,
        };
        // Round 277: what sampling the child ran
        // under, on its own line in success and
        // failure reports alike (field names only).
        let child_note = match &sampling_note {
            Some(note) => format!("{child_note}\n[child sampling: {note}]"),
            None => child_note,
        };
        match outcome {
            Ok(Ok(transcript)) => {
                // Round 246: persist the child's
                // non-system transcript (system prompt
                // never stored, like parent sessions).
                if let (Some(target), Some(id)) = (&child_target, &child_session_id) {
                    let stored: Vec<crate::types::Message> = transcript
                        .iter()
                        .filter(|m| m.role != Role::System)
                        .cloned()
                        .collect();
                    if !stored.is_empty() {
                        let _ = target.store.replace_messages(id, &stored);
                    }
                }
                let report = transcript
                    .iter()
                    .rev()
                    .find(|m| m.role == Role::Assistant && !m.content.trim().is_empty())
                    .map(|m| m.content.trim().to_string())
                    .unwrap_or_else(|| {
                        if partial_text.trim().is_empty() {
                            "(subagent returned no report text)".to_string()
                        } else {
                            partial_text.trim().to_string()
                        }
                    });
                Ok(format!(
                    "{header}{child_note}\n{}",
                    truncate_chars(&report, MAX_REPORT_CHARS)
                ))
            }
            Ok(Err(err)) => {
                let report = format!(
                    "{header}{child_note}\nsubagent failed: {err}{}",
                    partial_suffix(&partial_text)
                );
                store_child_failure(&child_target, &child_session_id, &report);
                Err(anyhow!(report))
            }
            Err(_elapsed) => {
                let report = format!(
                    "{header}{child_note}\nsubagent timed out after {}s{}",
                    timeout.as_secs(),
                    partial_suffix(&partial_text)
                );
                store_child_failure(&child_target, &child_session_id, &report);
                Err(anyhow!(report))
            }
        }
    }
}

/// Round 246: append a failure report to the child
/// session so a failed run is still navigable with
/// its outcome (the prompt row is already stored).
fn store_child_failure(
    target: &Option<ChildSessionTarget>,
    child_session_id: &Option<String>,
    report: &str,
) {
    if let (Some(target), Some(id)) = (target, child_session_id) {
        let _ = target
            .store
            .append_message(id, &crate::types::Message::assistant(report));
    }
}

/// Round 244/245: the child permission gate.
/// Rules-only like before (allow runs, deny/ask
/// refuse), except a forwarded call — Explore/
/// Scout web, and for a General child every
/// mutation/egress call plus doom_loop — is
/// decided by the parent turn's approval gate as
/// final authority when one is attached: the exact
/// URL/query/path/command prompts the user,
/// `--yes` answers it, `--deny-asks` refuses it,
/// and a persisted parent deny cannot be bypassed
/// by a child overlay allow. A child overlay or
/// policy deny never prompts. Without a parent
/// gate only an explicit child allow runs (and
/// General refuses to start at all). Forwarded
/// prompts serialize on `approval_lock` so
/// parallel children cannot stack modals or race
/// stdin.
struct ChildGate {
    /// Round 245: General child — every
    /// non-read-only call forwards to the parent
    /// gate as final authority (web included),
    /// plus the doom-loop guard.
    forward_mutations: bool,
    base: PermissionGate,
    approval_gate: Option<Arc<dyn ToolPermissionGate>>,
    approval_lock: Arc<tokio::sync::Mutex<()>>,
}

#[async_trait]
impl ToolPermissionGate for ChildGate {
    async fn approve(&self, call: &ToolCall) -> bool {
        let tool = gate_tool_name(&call.name);
        if self.base.policy_denies(tool, Some(&tool_detail(call))) {
            return false;
        }
        match self.base.check(tool, Some(&tool_detail(call))) {
            Decision::Deny => false,
            Decision::Allow | Decision::Ask
                if matches!(call.name.as_str(), "web_fetch" | "web_search")
                    || (self.forward_mutations
                        && matches!(
                            call.name.as_str(),
                            "write_file"
                                | "edit_file"
                                | "apply_patch"
                                | "bash"
                                | "lsp_diagnostics"
                                | "lsp"
                                | "doom_loop"
                        )) =>
            {
                // The parent gate is the final authority
                // for network egress when attached: a
                // persisted deny there cannot be
                // bypassed by a child overlay allow.
                // Without a parent gate, only an
                // explicit child allow runs.
                match &self.approval_gate {
                    Some(parent) => {
                        let _guard = self.approval_lock.lock().await;
                        parent.approve(call).await
                    }
                    None => self.base.check(tool, Some(&tool_detail(call))) == Decision::Allow,
                }
            }
            Decision::Allow => true,
            Decision::Ask => false,
        }
    }
}

fn partial_suffix(partial: &str) -> String {
    let partial = partial.trim();
    if partial.is_empty() {
        String::new()
    } else {
        format!(
            "\nPartial findings before it stopped:\n{}",
            truncate_chars(partial, MAX_REPORT_CHARS)
        )
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str("\n…[subagent report truncated]");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::approve_all;
    use crate::types::{Message, ToolCall};
    use std::collections::VecDeque;
    use std::path::PathBuf;

    /// Scripted provider shared by parent/child tests. Records the
    /// tool names offered on every call, so tests can assert what the
    /// child was (and was not) offered.
    struct MockProvider {
        responses: Mutex<VecDeque<Message>>,
        seen_tools: Mutex<Vec<Vec<String>>>,
        seen_system: Mutex<Vec<String>>,
    }

    impl MockProvider {
        fn new(responses: Vec<Message>) -> Self {
            Self {
                responses: Mutex::new(responses.into()),
                seen_tools: Mutex::new(Vec::new()),
                seen_system: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl ChatProvider for MockProvider {
        async fn chat(&self, messages: &[Message], tools: &[Value]) -> anyhow::Result<Message> {
            self.seen_tools.lock().unwrap().push(
                tools
                    .iter()
                    .map(|t| t["function"]["name"].as_str().unwrap_or("").to_string())
                    .collect(),
            );
            self.seen_system.lock().unwrap().push(
                messages
                    .iter()
                    .find(|m| m.role == Role::System)
                    .map(|m| m.content.clone())
                    .unwrap_or_default(),
            );
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .ok_or_else(|| anyhow!("mock ran out of responses"))
        }
    }

    fn temp_project() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-subagent-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn call(name: &str, args: Value) -> Message {
        Message {
            id: None,
            role: Role::Assistant,
            content: String::new(),
            tool_calls: vec![ToolCall {
                id: "call_1".into(),
                name: name.into(),
                arguments: args,
            }],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        }
    }

    #[test]
    fn child_registry_is_read_only_without_task_or_todos() {
        let registry = TaskTool::child_registry("/tmp");
        let names = registry.names();
        assert_eq!(
            names,
            [
                "read_file",
                "search",
                "glob",
                "grep",
                "git_status",
                "git_diff"
            ]
        );
        assert!(names.iter().all(|n| registry.is_read_only(n)));
    }

    #[tokio::test]
    async fn subagent_depth_zero_refuses_before_any_provider_call() {
        // Round 290: depth 0 stops a model
        // delegation and a manual mention
        // alike, by name, with the provider
        // never contacted and the prompt never
        // echoed.
        let root = temp_project();
        let provider = Arc::new(MockProvider::new(vec![Message::assistant("never")]));
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>)
            .with_subagent_depth(SubagentDepthSettings::from_configured(0, "user"));
        assert!(!tool.subagent_depth().allows_delegation());
        let ctx = ToolContext::new(&root);
        let err = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "SEKRET task text"}),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("subagent_depth is 0 (from user)"), "{err}");
        assert!(!err.contains("SEKRET"), "{err}");
        let err = tool
            .execute_mentioned(&ctx, "scout", "SEKRET task text")
            .await
            .unwrap_err();
        assert!(err.contains("subagent_depth is 0"), "{err}");
        assert!(!err.contains("SEKRET"), "{err}");
        assert!(
            provider.seen_tools.lock().unwrap().is_empty(),
            "no child provider call at depth 0"
        );
        // Depth above the supported nesting
        // caps at 1 and says so; the value
        // validator is strict and echo-free.
        let capped = SubagentDepthSettings::from_configured(2, "global (opencode)");
        assert_eq!(capped.effective, 1);
        assert!(capped.allows_delegation());
        assert!(
            capped.describe().contains("effective 1"),
            "{}",
            capped.describe()
        );
        assert_eq!(parse_subagent_depth_value(&json!(0)), Ok(0));
        assert_eq!(parse_subagent_depth_value(&json!(2)), Ok(2));
        for bad in [
            json!("0"),
            json!(true),
            json!(-1),
            json!(1.5),
            json!(11),
            json!("{env:SEKRET}"),
        ] {
            let err = parse_subagent_depth_value(&bad).unwrap_err();
            assert!(!err.contains("SEKRET"), "{err}");
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn global_tools_narrow_the_child() {
        // Round 237: the top-level `tools` map
        // removes read_file from the child even
        // though no parent filter applies; the
        // description and the offered tools agree.
        let root = temp_project();
        let provider = Arc::new(MockProvider::new(vec![Message::assistant(
            "searched only.",
        )]));
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>).with_global_tools(
            GlobalToolSettings {
                entries: vec![crate::agents::GlobalToolEntry {
                    name: "read_file".to_string(),
                    enabled: false,
                    source: "user".to_string(),
                }],
            },
        );
        assert!(
            tool.description()
                .contains("only these read-only tools: search, glob, grep, git_status, git_diff"),
            "{}",
            tool.description()
        );
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "Look around."}),
            )
            .await
            .unwrap();
        assert!(out.contains("searched only."), "{out}");
        let seen = provider.seen_tools.lock().unwrap();
        assert!(!seen.is_empty());
        for offered in seen.iter() {
            assert!(
                !offered.iter().any(|name| name == "read_file"),
                "{offered:?}"
            );
        }
    }

    #[tokio::test]
    async fn parent_tool_filter_narrows_the_child() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "the secret is 42").unwrap();
        // Parent allowlist `task,search`: the child may search
        // but must not be offered read_file — delegation does
        // not widen the parent's restriction.
        let provider = Arc::new(MockProvider::new(vec![
            call("search", json!({"pattern": "secret"})),
            Message::assistant("search found it."),
        ]));
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>)
            .with_tool_filter(vec!["task".to_string(), "search".to_string()]);
        assert!(
            tool.description()
                .contains("only these read-only tools: search"),
            "{}",
            tool.description()
        );
        assert_eq!(tool.tool_filter().unwrap(), ["task", "search"]);
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "search it", "prompt": "Find the secret."}),
            )
            .await
            .unwrap();
        assert!(out.contains("search found it."), "{out}");
        {
            let seen = provider.seen_tools.lock().unwrap();
            assert!(!seen.is_empty());
            for offered in seen.iter() {
                assert_eq!(offered, &["search"]);
            }
        }
        let system = provider.seen_system.lock().unwrap()[0].clone();
        assert!(system.contains("only search are available"), "{system}");

        // `--tools task` alone: a child with no tools at all,
        // and the description/prompt say so instead of
        // promising reads it cannot do.
        let provider = Arc::new(MockProvider::new(vec![Message::assistant(
            "I cannot inspect anything.",
        )]));
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>)
            .with_tool_filter(vec!["task".to_string()]);
        assert!(
            tool.description().contains("no tools at all"),
            "{}",
            tool.description()
        );
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "reason only", "prompt": "What is in note.txt?"}),
            )
            .await
            .unwrap();
        assert!(out.contains("cannot inspect"), "{out}");
        {
            let seen = provider.seen_tools.lock().unwrap();
            assert!(seen.iter().all(|offered| offered.is_empty()), "{seen:?}");
        }
        let system = provider.seen_system.lock().unwrap()[0].clone();
        assert!(system.contains("you have no tools at all"), "{system}");
        std::fs::remove_dir_all(&root).ok();
    }

    /// Round 90: the parent's stop switch reaches the child — a
    /// pre-pulled token means the child never calls the provider
    /// and the tool result says it was stopped, not failed.
    #[tokio::test]
    async fn parent_cancel_token_stops_the_child() {
        let root = temp_project();
        let provider = Arc::new(MockProvider::new(vec![Message::assistant("never")]));
        let token = CancelToken::new();
        token.cancel();
        let tool =
            TaskTool::new(provider.clone() as Arc<dyn ChatProvider>).with_cancel_token(token);
        let ctx = ToolContext::new(&root);
        let err = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "look around"}),
            )
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("stopped by user"),
            "child reports the stop: {err}"
        );
        assert!(
            provider.seen_tools.lock().unwrap().is_empty(),
            "the child never called the provider"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn task_runs_child_read_only_and_returns_report() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "the secret is 42").unwrap();
        let provider = Arc::new(MockProvider::new(vec![
            call("read_file", json!({"path": "note.txt"})),
            Message::assistant("note.txt says the secret is 42."),
        ]));
        let events = Arc::new(Mutex::new(Vec::new()));
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>).with_event_sink({
            let events = events.clone();
            Arc::new(move |event: SubagentEvent| events.lock().unwrap().push(event))
        });
        assert!(tool.read_only());
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "read the note", "prompt": "What does note.txt say?"}),
            )
            .await
            .unwrap();
        assert!(out.contains("[subagent: read the note"), "{out}");
        assert!(out.contains("1 tool call]"), "{out}");
        assert!(out.contains("the secret is 42"), "{out}");

        // The child was offered only read-only tools and got the
        // subagent + plan-mode system prompt.
        let seen = provider.seen_tools.lock().unwrap();
        assert_eq!(seen.len(), 2);
        for offered in seen.iter() {
            assert_eq!(
                offered,
                &[
                    "read_file",
                    "search",
                    "glob",
                    "grep",
                    "git_status",
                    "git_diff"
                ]
            );
        }
        let system = provider.seen_system.lock().unwrap()[0].clone();
        assert!(system.contains("read-only research subagent"), "{system}");
        assert!(system.contains("PLAN MODE"), "{system}");

        // Events were forwarded, tagged with the delegation.
        let events = events.lock().unwrap();
        assert!(events.iter().all(|e| e.description == "read the note"));
        assert!(events
            .iter()
            .any(|e| matches!(&e.event, AgentEvent::ToolCall(c) if c.name == "read_file")));
        assert!(events
            .iter()
            .any(|e| matches!(e.event, AgentEvent::Done(_))));
        // Serde shape the shell/UI consume.
        let value = serde_json::to_value(&events[0]).unwrap();
        assert_eq!(value["description"], "read the note");
        assert!(value["event"]["type"].is_string());
    }

    #[tokio::test]
    async fn child_cannot_write_or_recurse_even_if_it_asks() {
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "original").unwrap();
        // The child model tries to write, then to spawn its own
        // subagent, then gives up and reports. Both calls must be
        // refused by the plan-mode guard (never executed).
        let provider = Arc::new(MockProvider::new(vec![
            call(
                "write_file",
                json!({"path": "note.txt", "content": "pwned"}),
            ),
            call(
                "task",
                json!({"description": "nested", "prompt": "do it for me"}),
            ),
            Message::assistant("I could not write or delegate; here is my report."),
        ]));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>);
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "try to mutate", "prompt": "Change note.txt"}),
            )
            .await
            .unwrap();
        assert!(out.contains("here is my report"), "{out}");
        assert_eq!(
            std::fs::read_to_string(root.join("note.txt")).unwrap(),
            "original",
            "child write must never execute"
        );
    }

    #[tokio::test]
    async fn parent_loop_delegates_through_task_tool() {
        // Full parent turn: parent model calls `task`, child answers,
        // parent summarizes. One shared scripted provider serves both
        // (parent first response, then the child's, then parent's).
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "hello from the file").unwrap();
        let provider = Arc::new(MockProvider::new(vec![
            call(
                "task",
                json!({"description": "inspect note", "prompt": "Read note.txt and report."}),
            ),
            call("read_file", json!({"path": "note.txt"})),
            Message::assistant("note.txt contains: hello from the file"),
            Message::assistant("The subagent found: hello from the file"),
        ]));
        let mut registry = ToolRegistry::with_builtins(&root);
        registry.register(Box::new(TaskTool::new(
            provider.clone() as Arc<dyn ChatProvider>
        )));
        // Plan mode offers task (read-only) alongside the read tools.
        let plan_defs = registry.definitions_for_mode(AgentMode::Plan);
        let plan_names: Vec<&str> = plan_defs
            .iter()
            .map(|d| d["function"]["name"].as_str().unwrap())
            .collect();
        assert!(plan_names.contains(&"task"), "{plan_names:?}");
        assert!(!plan_names.contains(&"write_file"), "{plan_names:?}");

        let agent = AgentLoop::new(provider as Arc<dyn ChatProvider>, registry)
            .with_system_prompt("You are helpful.")
            .with_mode(AgentMode::Plan);
        let gate = PermissionGate::new();
        // `task` defaults to ask; rules-only gate would deny. Use an
        // allow rule here to simulate the user's "always allow".
        let mut rules = PermissionGate::new();
        rules.allow_always("task", None).unwrap();
        let _ = gate;
        let mut events = Vec::new();
        let transcript = agent
            .run_streaming("what is in note.txt?", &rules, &mut |e| events.push(e))
            .await
            .unwrap();
        let final_text = &transcript.last().unwrap().content;
        assert!(final_text.contains("hello from the file"), "{final_text}");
        let tool_result = transcript
            .iter()
            .find(|m| m.role == Role::Tool)
            .expect("task tool result in transcript");
        assert!(tool_result.content.contains("[subagent: inspect note"));
        assert!(tool_result.content.contains("hello from the file"));
    }

    #[tokio::test]
    async fn task_validates_args_and_caps_steps() {
        let root = temp_project();
        let provider = Arc::new(MockProvider::new(vec![Message::assistant("done")]));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>);
        let ctx = ToolContext::new(&root);
        assert!(tool.execute(&ctx, &json!({"prompt": "x"})).await.is_err());
        assert!(tool
            .execute(&ctx, &json!({"description": "d"}))
            .await
            .is_err());
        let long = "x".repeat(MAX_PROMPT_CHARS + 1);
        assert!(tool
            .execute(&ctx, &json!({"description": "d", "prompt": long}))
            .await
            .is_err());
        // max_steps above the cap is clamped, not an error.
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "max_steps": 9999}),
            )
            .await
            .unwrap();
        assert!(out.contains("done"), "{out}");
        let _ = approve_all; // (registry approval hook unused here)
    }

    #[tokio::test]
    async fn child_failure_returns_partial_findings() {
        let root = temp_project();
        // Child keeps calling tools until its step budget runs out.
        let provider = Arc::new(MockProvider::new(vec![
            Message {
                id: None,
                role: Role::Assistant,
                content: "Found the entry point in main.rs.".into(),
                tool_calls: vec![ToolCall {
                    id: "c1".into(),
                    name: "search".into(),
                    arguments: json!({"pattern": "fn main"}),
                }],
                tool_call_id: None,
                images: vec![],
                reasoning: None,
            },
            call("search", json!({"pattern": "fn main"})),
            call("search", json!({"pattern": "fn main"})),
        ]));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>);
        let ctx = ToolContext::new(&root);
        let err = tool
            .execute(
                &ctx,
                &json!({"description": "loop forever", "prompt": "search", "max_steps": 2}),
            )
            .await
            .unwrap_err();
        let text = err.to_string();
        assert!(text.contains("subagent failed"), "{text}");
        assert!(text.contains("max_steps"), "{text}");
        assert!(text.contains("Partial findings"), "{text}");
        assert!(text.contains("Found the entry point"), "{text}");
    }
    /// Provider for the parallel test: the parent's first turn
    /// issues two `task` calls at once; each child must rendezvous
    /// with the other at a barrier before answering, which a
    /// sequential loop could never satisfy (the first child would
    /// wait alone until the barrier timeout). The "alpha" child
    /// then dawdles so "beta" finishes first — result order must
    /// still be the issued order.
    struct ParallelProvider {
        barrier: tokio::sync::Barrier,
        parent_turns: Mutex<usize>,
    }

    #[async_trait]
    impl ChatProvider for ParallelProvider {
        async fn chat(&self, messages: &[Message], _tools: &[Value]) -> anyhow::Result<Message> {
            let is_child = messages.iter().any(|m| {
                m.role == Role::System && m.content.contains("read-only research subagent")
            });
            if is_child {
                let prompt = messages
                    .iter()
                    .find(|m| m.role == Role::User)
                    .map(|m| m.content.clone())
                    .unwrap_or_default();
                tokio::time::timeout(Duration::from_secs(10), self.barrier.wait())
                    .await
                    .map_err(|_| anyhow!("children never overlapped"))?;
                if prompt.contains("alpha") {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    return Ok(Message::assistant("alpha report"));
                }
                return Ok(Message::assistant("beta report"));
            }
            let mut turns = self.parent_turns.lock().unwrap();
            *turns += 1;
            if *turns == 1 {
                let task_call = |id: &str, name: &str| ToolCall {
                    id: id.into(),
                    name: "task".into(),
                    arguments: json!({
                        "description": format!("investigate {name}"),
                        "prompt": format!("Investigate {name} and report."),
                    }),
                };
                return Ok(Message {
                    id: None,
                    role: Role::Assistant,
                    content: String::new(),
                    tool_calls: vec![
                        task_call("call_alpha", "alpha"),
                        task_call("call_beta", "beta"),
                    ],
                    tool_call_id: None,
                    images: vec![],
                    reasoning: None,
                });
            }
            Ok(Message::assistant("both reports received"))
        }
    }

    /// Gate that records how many approvals were in flight at once:
    /// prompts must be asked sequentially even though the approved
    /// children then run in parallel.
    struct CountingGate {
        in_flight: std::sync::atomic::AtomicUsize,
        max_in_flight: std::sync::atomic::AtomicUsize,
        deny_beta: bool,
    }

    #[async_trait]
    impl crate::agent::ToolPermissionGate for CountingGate {
        async fn approve(&self, call: &ToolCall) -> bool {
            use std::sync::atomic::Ordering;
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_in_flight.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(30)).await;
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            !(self.deny_beta
                && call.arguments["description"]
                    .as_str()
                    .is_some_and(|d| d.contains("beta")))
        }
    }

    fn parallel_parent(
        provider: Arc<ParallelProvider>,
        root: &std::path::Path,
    ) -> AgentLoop<Arc<dyn ChatProvider>> {
        let mut registry = ToolRegistry::with_builtins(root);
        registry.register(Box::new(TaskTool::new(
            provider.clone() as Arc<dyn ChatProvider>
        )));
        AgentLoop::new(provider as Arc<dyn ChatProvider>, registry)
            .with_system_prompt("You are helpful.")
            .with_mode(AgentMode::Plan)
    }

    #[tokio::test]
    async fn consecutive_task_calls_run_in_parallel_in_issued_order() {
        let root = temp_project();
        let provider = Arc::new(ParallelProvider {
            barrier: tokio::sync::Barrier::new(2),
            parent_turns: Mutex::new(0),
        });
        let agent = parallel_parent(provider, &root);
        let gate = CountingGate {
            in_flight: Default::default(),
            max_in_flight: Default::default(),
            deny_beta: false,
        };
        let mut events = Vec::new();
        let transcript = agent
            .run_streaming("investigate both", &gate, &mut |e| events.push(e))
            .await
            .unwrap();
        // Approvals never overlapped, even though execution did
        // (the barrier inside the provider proves the overlap).
        assert_eq!(
            gate.max_in_flight.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "permission prompts must be asked one at a time"
        );
        // Tool results in issued order, not finish order (beta
        // finished first).
        let results: Vec<&Message> = transcript.iter().filter(|m| m.role == Role::Tool).collect();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].tool_call_id.as_deref(), Some("call_alpha"));
        assert!(
            results[0].content.contains("alpha report"),
            "{}",
            results[0].content
        );
        assert_eq!(results[1].tool_call_id.as_deref(), Some("call_beta"));
        assert!(
            results[1].content.contains("beta report"),
            "{}",
            results[1].content
        );
        // Both ToolCall events precede both ToolResult events.
        let kinds: Vec<&str> = events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::ToolCall(_) => Some("call"),
                AgentEvent::ToolResult { .. } => Some("result"),
                _ => None,
            })
            .collect();
        assert_eq!(kinds, ["call", "call", "result", "result"]);
        assert!(transcript.last().unwrap().content.contains("both reports"));
    }

    #[tokio::test]
    async fn denied_task_in_parallel_run_does_not_stop_sibling() {
        // Scripted provider: parent issues two tasks, the one child
        // that runs answers, parent summarizes. Beta is denied at
        // the gate; alpha must still run and beta's slot must carry
        // the denial.
        let root = temp_project();
        let task_call = |id: &str, name: &str| ToolCall {
            id: id.into(),
            name: "task".into(),
            arguments: json!({
                "description": format!("investigate {name}"),
                "prompt": format!("Investigate {name}."),
            }),
        };
        let provider = Arc::new(MockProvider::new(vec![
            Message {
                id: None,
                role: Role::Assistant,
                content: String::new(),
                tool_calls: vec![
                    task_call("call_alpha", "alpha"),
                    task_call("call_beta", "beta"),
                ],
                tool_call_id: None,
                images: vec![],
                reasoning: None,
            },
            Message::assistant("alpha report"),
            Message::assistant("done with one report"),
        ]));
        let mut registry = ToolRegistry::with_builtins(&root);
        registry.register(Box::new(TaskTool::new(
            provider.clone() as Arc<dyn ChatProvider>
        )));
        let agent = AgentLoop::new(provider as Arc<dyn ChatProvider>, registry)
            .with_system_prompt("You are helpful.")
            .with_mode(AgentMode::Plan);
        let gate = CountingGate {
            in_flight: Default::default(),
            max_in_flight: Default::default(),
            deny_beta: true,
        };
        let transcript = agent
            .run_streaming("investigate both", &gate, &mut |_| {})
            .await
            .unwrap();
        let results: Vec<&Message> = transcript.iter().filter(|m| m.role == Role::Tool).collect();
        assert_eq!(results.len(), 2);
        assert!(
            results[0].content.contains("alpha report"),
            "{}",
            results[0].content
        );
        assert!(
            results[1].content.contains("denied by approval hook"),
            "{}",
            results[1].content
        );
    }

    fn custom_agent(name: &str, frontmatter: &str, body: &str) -> CustomAgent {
        crate::agents::parse_agent_markdown(
            name,
            crate::agents::AgentSource::ProjectOpencode,
            std::path::Path::new("agent.md"),
            &format!(
                "---\ndescription: {name} description\nmode: subagent\n{frontmatter}---\n{body}\n"
            ),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn named_custom_subagent_applies_prompt_tools_overlay_and_steps() {
        // Round 220: agent argument runs the named
        // agent as the read-only child — its prompt in
        // the child system prompt, its tools: map
        // narrowing the registry, its permission:
        // overlay layered over the primary's, its
        // steps capping the child. The child still
        // cannot write.
        let root = temp_project();
        std::fs::write(root.join("note.txt"), "the secret is 42").unwrap();
        let scout = custom_agent(
            "scout",
            "steps: 2\ntools:\n  search: false\npermission:\n  read: deny\n",
            "Scout instructions: be terse.",
        );
        // Child tries read_file (denied by its own
        // overlay), then reports. Steps cap 2 lets
        // exactly those two provider calls happen.
        let provider = Arc::new(MockProvider::new(vec![
            call("read_file", json!({"path": "note.txt"})),
            Message::assistant("read was denied; reporting without it."),
        ]));
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>)
            .with_custom_agents(vec![scout]);
        assert!(
            tool.description().contains("- scout: scout description"),
            "{}",
            tool.description()
        );
        // Round 244: scout is a built-in override now,
        // partitioned out of the custom list.
        assert!(tool.custom_agent_names().is_empty());
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "Read note.txt", "agent": "Scout", "max_steps": 30}),
            )
            .await
            .unwrap();
        assert!(out.contains("[subagent @scout: look"), "{out}");
        assert!(out.contains("read was denied"), "{out}");
        let seen = provider.seen_tools.lock().unwrap();
        assert_eq!(seen.len(), 2, "steps: 2 capped the child");
        for offered in seen.iter() {
            assert!(!offered.iter().any(|n| n == "search"), "{offered:?}");
            assert!(!offered.iter().any(|n| n == "write_file"), "{offered:?}");
        }
        drop(seen);
        let system = provider.seen_system.lock().unwrap()[0].clone();
        assert!(system.contains("## Agent: scout"), "{system}");
        assert!(system.contains("Scout instructions: be terse."), "{system}");
        assert!(system.contains("read-only research subagent"), "{system}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn task_override_applies_to_generic_delegation_and_disable_refuses() {
        // Round 225: generic delegation (no agent
        // argument, or "task") runs the task override
        // — prompt/tools/steps apply, the child stays
        // read-only — and a disabled override refuses
        // instead of falling back to the plain child.
        let root = temp_project();
        let task = custom_agent(
            "task",
            "tools:\n  search: false\n",
            "Task override instructions.",
        );
        let provider = Arc::new(MockProvider::new(vec![Message::assistant(
            "override report",
        )]));
        let tool =
            TaskTool::new(provider.clone() as Arc<dyn ChatProvider>).with_custom_agents(vec![task]);
        assert!(
            tool.description()
                .contains("task override: task description"),
            "{}",
            tool.description()
        );
        assert!(tool.custom_agent_names().is_empty());
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(&ctx, &json!({"description": "look", "prompt": "Check it"}))
            .await
            .unwrap();
        assert!(out.contains("[subagent @task: look"), "{out}");
        assert!(out.contains("override report"), "{out}");
        {
            let seen = provider.seen_tools.lock().unwrap();
            assert!(!seen[0].iter().any(|n| n == "search"), "{:?}", seen[0]);
            assert!(!seen[0].iter().any(|n| n == "write_file"), "{:?}", seen[0]);
        }
        let system = provider.seen_system.lock().unwrap()[0].clone();
        assert!(system.contains("Task override instructions."), "{system}");
        // Disabled override: generic + @task refuse.
        let mut off = custom_agent("task", "", "Off body.");
        off.disabled = true;
        let provider = Arc::new(MockProvider::new(vec![]));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>).with_custom_agents(vec![off]);
        for args in [
            json!({"description": "d", "prompt": "p"}),
            json!({"description": "d", "prompt": "p", "agent": "task"}),
        ] {
            let err = tool.execute(&ctx, &args).await.unwrap_err().to_string();
            assert!(err.contains("disabled"), "{err}");
            assert!(!err.contains("Off body"), "{err}");
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn task_agent_argument_is_strict_and_mentioned_runs_work() {
        let root = temp_project();
        let scout = custom_agent("scout", "", "Scout body.");
        let hidden = {
            let mut agent = custom_agent("quiet", "", "Quiet body.");
            agent.hidden = true;
            agent
        };
        let provider = Arc::new(MockProvider::new(vec![
            Message::assistant("mentioned report"),
            Message::assistant("hidden report"),
        ]));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>)
            .with_custom_agents(vec![scout, hidden]);
        // Hidden stays out of the description list.
        assert!(
            tool.description().contains("- scout:"),
            "{}",
            tool.description()
        );
        assert!(
            !tool.description().contains("quiet"),
            "{}",
            tool.description()
        );
        let ctx = ToolContext::new(&root);
        // Unknown agent / unknown key / wrong types
        // refuse by name; no child runs.
        for args in [
            json!({"description": "d", "prompt": "p", "agent": "nope"}),
            json!({"description": "d", "prompt": "p", "agent": 3}),
            json!({"description": "d", "prompt": "p", "bogus": true}),
            json!({"description": "d", "prompt": "p", "max_steps": "many"}),
        ] {
            assert!(tool.execute(&ctx, &args).await.is_err(), "{args}");
        }
        // Manual mention run (description "@scout").
        let out = tool
            .execute_mentioned(&ctx, "scout", "check it")
            .await
            .unwrap();
        assert!(out.contains("[subagent @scout —"), "{out}");
        assert!(out.contains("mentioned report"), "{out}");
        // Hidden resolves when named programmatically.
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "agent": "quiet"}),
            )
            .await
            .unwrap();
        assert!(out.contains("hidden report"), "{out}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn task_opencode_shape_subagent_type_and_parked_fields() {
        // Round 351: OpenCode's `subagent_type`
        // spelling delegates exactly like `agent`
        // (both agreeing is fine); disagreeing
        // spellings, `background: true`, and a
        // non-empty `session_id`/`task_id`
        // continuation refuse by argument name with
        // values un-echoed and no child run, while
        // `background: false` and empty continuation
        // ids are a fresh foreground child.
        let root = temp_project();
        let provider = Arc::new(MockProvider::new(vec![
            Message::assistant("typed report"),
            Message::assistant("agreeing report"),
            Message::assistant("fresh report"),
        ]));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>);
        let ctx = ToolContext::new(&root);
        // Schema advertises the shape honestly.
        let schema = tool.parameters_schema();
        for key in [
            "agent",
            "subagent_type",
            "background",
            "session_id",
            "task_id",
        ] {
            assert!(schema["properties"].get(key).is_some(), "{key}");
        }
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "subagent_type": "Explore"}),
            )
            .await
            .unwrap();
        assert!(out.contains("typed report"), "{out}");
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "agent": "explore", "subagent_type": " Explore "}),
            )
            .await
            .unwrap();
        assert!(out.contains("agreeing report"), "{out}");
        for (args, needle) in [
            (
                json!({"description": "d", "prompt": "p", "agent": "explore", "subagent_type": "general"}),
                "disagree",
            ),
            (
                json!({"description": "d", "prompt": "p", "subagent_type": 3}),
                "'subagent_type' must be a string",
            ),
            (
                json!({"description": "d", "prompt": "p", "background": true}),
                "'background' is not supported",
            ),
            (
                json!({"description": "d", "prompt": "p", "background": "yes"}),
                "'background' must be a boolean",
            ),
            (
                json!({"description": "d", "prompt": "p", "session_id": "ses_secret_value"}),
                "'session_id' is not supported",
            ),
            (
                json!({"description": "d", "prompt": "p", "task_id": "task_secret_value"}),
                "'task_id' is not supported",
            ),
            (
                json!({"description": "d", "prompt": "p", "session_id": 7}),
                "'session_id' must be a string",
            ),
        ] {
            let err = tool.execute(&ctx, &args).await.unwrap_err().to_string();
            assert!(err.contains(needle), "{err} should contain {needle}");
            assert!(!err.contains("secret_value"), "{err}");
        }
        // Fresh foreground spellings still run (and
        // consume the last mock reply, proving the
        // refusals above ran no child).
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "background": false, "session_id": "", "task_id": "  "}),
            )
            .await
            .unwrap();
        assert!(out.contains("fresh report"), "{out}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn child_inherits_skills_instructions_and_tool_hooks() {
        let root = temp_project();
        std::fs::create_dir_all(root.join(".boc/skills/review")).unwrap();
        std::fs::write(
            root.join(".boc/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Review code\n---\nReview body.",
        )
        .unwrap();
        let config = temp_project();
        std::fs::write(
            config.join("hooks.json"),
            r#"{"hooks":{"PreToolUse":[{"matcher":"read_file","command":"echo 'child reads frozen' >&2; exit 2"}]}}"#,
        )
        .unwrap();
        let skills = Arc::new(crate::skills::discover_skills_with_home(
            Some(&root),
            &config,
            None,
        ));
        let catalog = crate::hooks::discover_hooks(Some(&root), &config, true);
        let hooks = HookSet::from_catalog(&catalog, &root);

        // Child loads the skill, then tries a read the hook blocks,
        // then reports.
        let provider = Arc::new(MockProvider::new(vec![
            call("load_skill", json!({"name": "review"})),
            call("read_file", json!({"path": "note.txt"})),
            Message::assistant("Skill loaded; read was blocked by the hook."),
        ]));
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>)
            .with_system_prompt_extra("\n\n## Project instructions (AGENTS.md)\nBe terse.")
            .with_skills(skills)
            .with_hooks(hooks);
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "inherit", "prompt": "Load review, read note."}),
            )
            .await
            .unwrap();
        assert!(out.contains("read was blocked"), "{out}");
        let offered = provider.seen_tools.lock().unwrap()[0].clone();
        assert!(offered.contains(&"load_skill".to_string()), "{offered:?}");
        let system = provider.seen_system.lock().unwrap()[0].clone();
        assert!(system.contains("Be terse."), "{system}");
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&config).ok();
    }

    #[tokio::test]
    async fn explore_scout_children_get_web_generic_does_not() {
        // Round 244: only explore/scout children are
        // offered web_fetch/web_search (plan-allowed,
        // gate-decided); generic/custom children stay
        // web-free and scout drops load_skill. A web
        // ask forwards to the parent gate; without
        // one it refuses unseen.
        let root = temp_project();
        let ctx = ToolContext::new(&root);
        // Scout tries a web fetch; parent gate denies.
        struct RecordingGate {
            seen: Mutex<Vec<String>>,
            allow: bool,
        }
        #[async_trait]
        impl crate::agent::ToolPermissionGate for RecordingGate {
            async fn approve(&self, call: &ToolCall) -> bool {
                self.seen.lock().unwrap().push(call.name.clone());
                self.allow
            }
        }
        let provider = Arc::new(MockProvider::new(vec![
            call("web_fetch", json!({"url": "https://example.com/docs"})),
            Message::assistant("web was denied; reporting."),
        ]));
        let gate = Arc::new(RecordingGate {
            seen: Mutex::new(Vec::new()),
            allow: false,
        });
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>)
            .with_approval_gate(gate.clone() as Arc<dyn ToolPermissionGate>);
        assert!(
            tool.description().contains("- explore:"),
            "{}",
            tool.description()
        );
        assert!(
            tool.description().contains("- scout:"),
            "{}",
            tool.description()
        );
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "docs", "prompt": "Check upstream docs", "agent": "scout"}),
            )
            .await
            .unwrap();
        assert!(out.contains("[subagent @scout: docs"), "{out}");
        assert_eq!(gate.seen.lock().unwrap().as_slice(), ["web_fetch"]);
        let offered = provider.seen_tools.lock().unwrap()[0].clone();
        for name in ["web_fetch", "web_search", "read_file", "search"] {
            assert!(offered.contains(&name.to_string()), "{name}: {offered:?}");
        }
        for name in ["write_file", "bash", "load_skill", "task"] {
            assert!(!offered.contains(&name.to_string()), "{name}: {offered:?}");
        }
        let system = provider.seen_system.lock().unwrap()[0].clone();
        assert!(system.contains("## Agent: scout"), "{system}");
        // Generic child: no web tools offered.
        let provider = Arc::new(MockProvider::new(vec![Message::assistant(
            "generic report",
        )]));
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>);
        tool.execute(&ctx, &json!({"description": "d", "prompt": "p"}))
            .await
            .unwrap();
        let offered = provider.seen_tools.lock().unwrap()[0].clone();
        assert!(!offered.contains(&"web_fetch".to_string()), "{offered:?}");
        // Explore without a parent gate: web ask
        // refuses (nobody to ask), child reports.
        let provider = Arc::new(MockProvider::new(vec![
            call("web_search", json!({"query": "rust docs"})),
            Message::assistant("search refused; reporting."),
        ]));
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "agent": "explore"}),
            )
            .await
            .unwrap();
        assert!(out.contains("[subagent @explore: d"), "{out}");
        let offered = provider.seen_tools.lock().unwrap()[0].clone();
        assert!(offered.contains(&"web_search".to_string()), "{offered:?}");
        // Disabled scout override refuses delegation.
        let mut off = custom_agent("scout", "", "Off body.");
        off.disabled = true;
        let provider = Arc::new(MockProvider::new(vec![]));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>).with_custom_agents(vec![off]);
        let err = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "agent": "scout"}),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("disabled"), "{err}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn general_child_is_full_access_but_parent_gated() {
        // Round 245: General writes only through the
        // parent gate (Build parent required), its
        // edit lands in the parent snapshot store,
        // Plan/no-gate refuse by name, a parent deny
        // blocks the write, and a disabled override
        // refuses delegation.
        let root = temp_project();
        struct RecordingGate {
            seen: Mutex<Vec<String>>,
            allow: bool,
        }
        #[async_trait]
        impl crate::agent::ToolPermissionGate for RecordingGate {
            async fn approve(&self, call: &ToolCall) -> bool {
                self.seen.lock().unwrap().push(call.name.clone());
                self.allow
            }
        }
        let snapshots = Arc::new(crate::snapshots::SnapshotStore::new());
        let ctx = ToolContext::with_snapshots(&root, snapshots.clone());
        // Allowed: write runs, snapshot captured.
        let provider = Arc::new(MockProvider::new(vec![
            call(
                "write_file",
                json!({"path": "made.txt", "content": "by general\n"}),
            ),
            Message::assistant("wrote made.txt"),
        ]));
        let gate = Arc::new(RecordingGate {
            seen: Mutex::new(Vec::new()),
            allow: true,
        });
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>)
            .with_parent_mode(AgentMode::Build)
            .with_approval_gate(gate.clone() as Arc<dyn ToolPermissionGate>);
        assert!(
            tool.description().contains("- general:"),
            "{}",
            tool.description()
        );
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "make it", "prompt": "Write made.txt", "agent": "general"}),
            )
            .await
            .unwrap();
        assert!(out.contains("full-access, permission-gated"), "{out}");
        assert_eq!(
            std::fs::read_to_string(root.join("made.txt")).unwrap(),
            "by general\n"
        );
        assert_eq!(gate.seen.lock().unwrap().as_slice(), ["write_file"]);
        assert!(snapshots.state().can_undo, "general edit must be undoable");
        let offered = provider.seen_tools.lock().unwrap()[0].clone();
        for name in [
            "write_file",
            "edit_file",
            "apply_patch",
            "bash",
            "web_fetch",
        ] {
            assert!(offered.contains(&name.to_string()), "{name}: {offered:?}");
        }
        for name in ["task", "todo_write", "question"] {
            assert!(!offered.contains(&name.to_string()), "{name}: {offered:?}");
        }
        // Parent deny: no write.
        let provider = Arc::new(MockProvider::new(vec![
            call(
                "write_file",
                json!({"path": "denied.txt", "content": "no\n"}),
            ),
            Message::assistant("write was denied"),
        ]));
        let gate = Arc::new(RecordingGate {
            seen: Mutex::new(Vec::new()),
            allow: false,
        });
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>)
            .with_parent_mode(AgentMode::Build)
            .with_approval_gate(gate as Arc<dyn ToolPermissionGate>);
        tool.execute(
            &ctx,
            &json!({"description": "d", "prompt": "p", "agent": "general"}),
        )
        .await
        .unwrap();
        assert!(!root.join("denied.txt").exists());
        // Plan parent (the default) refuses.
        let provider = Arc::new(MockProvider::new(vec![]));
        let gate = Arc::new(RecordingGate {
            seen: Mutex::new(Vec::new()),
            allow: true,
        });
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>)
            .with_approval_gate(gate as Arc<dyn ToolPermissionGate>);
        assert!(
            tool.description()
                .contains("general subagent is unavailable"),
            "{}",
            tool.description()
        );
        let err = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "agent": "general"}),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("Plan mode"), "{err}");
        // Build without a gate refuses ungated.
        let provider = Arc::new(MockProvider::new(vec![]));
        let tool =
            TaskTool::new(provider as Arc<dyn ChatProvider>).with_parent_mode(AgentMode::Build);
        let err = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "agent": "general"}),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("approval gate"), "{err}");
        // Disabled general override refuses.
        let mut off = custom_agent("general", "", "Off body.");
        off.disabled = true;
        let provider = Arc::new(MockProvider::new(vec![]));
        let gate = Arc::new(RecordingGate {
            seen: Mutex::new(Vec::new()),
            allow: true,
        });
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>)
            .with_parent_mode(AgentMode::Build)
            .with_approval_gate(gate as Arc<dyn ToolPermissionGate>)
            .with_custom_agents(vec![off]);
        let err = tool
            .execute(
                &ctx,
                &json!({"description": "d", "prompt": "p", "agent": "general"}),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("disabled"), "{err}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn child_session_storage_success_failure_and_unset_cell() {
        // Round 246: a set cell stores prompt +
        // non-system transcript under the parent and
        // names the child id in the report; a failed
        // run stores its failure report; an unset
        // cell stores nothing.
        let root = temp_project();
        let store = Arc::new(SessionStore::open_in_memory().unwrap());
        let parent = store.create("parent", root.to_str()).unwrap();
        let cell = new_child_session_cell();
        *cell.lock().unwrap() = Some(ChildSessionTarget {
            store: store.clone(),
            parent_session_id: parent.id.clone(),
        });
        let provider = Arc::new(MockProvider::new(vec![Message::assistant(
            "parser is in src/main.rs",
        )]));
        // Round 275: events carry the stored child
        // id so usage can be attributed to it.
        let events: Arc<Mutex<Vec<SubagentEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>)
            .with_child_session_cell(cell.clone())
            .with_event_sink(Arc::new({
                let events = events.clone();
                move |event: SubagentEvent| events.lock().unwrap().push(event)
            }));
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "find parser", "prompt": "Find the parser.", "agent": "explore"}),
            )
            .await
            .unwrap();
        assert!(out.contains("[child session: "), "{out}");
        let children = store.list_children(&parent.id).unwrap();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].session.agent_name.as_deref(), Some("explore"));
        assert_eq!(children[0].session.title, "@explore: find parser");
        let stored = store.list_messages(&children[0].session.id).unwrap();
        assert!(stored.iter().all(|m| m.role != Role::System), "{stored:?}");
        assert_eq!(stored[0].content, "Find the parser.");
        assert!(stored.iter().any(|m| m.content.contains("parser is in")));
        assert_eq!(
            store.list().unwrap().len(),
            1,
            "child stays out of top-level list"
        );
        {
            let captured = events.lock().unwrap();
            assert!(!captured.is_empty(), "child events forwarded");
            assert!(
                captured.iter().all(|e| {
                    e.child_session_id.as_deref() == Some(children[0].session.id.as_str())
                }),
                "every event names its own child session"
            );
        }

        // Failure: provider has no response left.
        let provider = Arc::new(MockProvider::new(vec![]));
        let tool =
            TaskTool::new(provider as Arc<dyn ChatProvider>).with_child_session_cell(cell.clone());
        let err = tool
            .execute(&ctx, &json!({"description": "will fail", "prompt": "Try."}))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("subagent failed"), "{err}");
        let children = store.list_children(&parent.id).unwrap();
        assert_eq!(children.len(), 2);
        let stored = store.list_messages(&children[1].session.id).unwrap();
        assert_eq!(stored.len(), 2, "prompt + failure report");
        assert!(stored[1].content.contains("subagent failed"));

        // Unset cell: nothing stored, events carry
        // no child id (usage stays parent-only).
        let provider = Arc::new(MockProvider::new(vec![Message::assistant("ok")]));
        let events: Arc<Mutex<Vec<SubagentEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>)
            .with_child_session_cell(new_child_session_cell())
            .with_event_sink(Arc::new({
                let events = events.clone();
                move |event: SubagentEvent| events.lock().unwrap().push(event)
            }));
        let out = tool
            .execute(&ctx, &json!({"description": "d", "prompt": "p"}))
            .await
            .unwrap();
        assert!(!out.contains("[child session:"), "{out}");
        assert_eq!(store.list_children(&parent.id).unwrap().len(), 2);
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .all(|e| e.child_session_id.is_none()),
            "no stored child, no attribution"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    fn agent_with_model(
        name: &str,
        source: crate::agents::AgentSource,
        model: Option<&str>,
    ) -> CustomAgent {
        let mut agent = crate::agents::parse_agent_markdown(
            name,
            source,
            std::path::Path::new("agent.md"),
            &format!(
                "---\ndescription: {name} description\nmode: subagent\n{}---\nBody.\n",
                model.map(|m| format!("model: {m}\n")).unwrap_or_default()
            ),
        )
        .unwrap();
        agent.model = model.map(str::to_string);
        agent
    }

    #[test]
    fn child_model_plan_trust_resolution_and_refusals() {
        use crate::agents::AgentSource;
        let config = AppConfig::default();
        // No model: inherit silently (OpenCode rule).
        let plain = agent_with_model("plain", AgentSource::User, None);
        let plan = plan_child_model(&plain, &config);
        assert!(!plan.applied() && plan.note().is_none() && plan.label().is_none());
        // User/global model resolves, both spellings,
        // model ids may contain slashes.
        for source in [AgentSource::User, AgentSource::GlobalOpencode] {
            let agent = agent_with_model("helper", source, Some("inferway/qwen/qwen-x"));
            let plan = plan_child_model(&agent, &config);
            assert!(plan.applied(), "{source:?}");
            assert_eq!(plan.label().as_deref(), Some("inferway/qwen/qwen-x"));
        }
        let agent = agent_with_model("helper", AgentSource::User, Some("inferway::qwen-x"));
        assert_eq!(
            plan_child_model(&agent, &config).label().as_deref(),
            Some("inferway/qwen-x")
        );
        // Project agent: tighten-only, never redirects.
        for source in [
            AgentSource::Project,
            AgentSource::ProjectOpencode,
            AgentSource::ProjectConfig,
        ] {
            let agent = agent_with_model("helper", source, Some("inferway/qwen-x"));
            let plan = plan_child_model(&agent, &config);
            assert!(!plan.applied(), "{source:?}");
            assert!(
                plan.note()
                    .unwrap()
                    .contains("project agent cannot redirect"),
                "{source:?}: {:?}",
                plan.note()
            );
        }
        // Unknown provider / malformed: inherit, named,
        // malformed value never echoed.
        let agent = agent_with_model("helper", AgentSource::User, Some("nope/model-x"));
        let plan = plan_child_model(&agent, &config);
        assert!(plan.note().unwrap().contains("neither a built-in preset"));
        let agent = agent_with_model(
            "helper",
            AgentSource::User,
            Some("sk-secret-value with spaces"),
        );
        let plan = plan_child_model(&agent, &config);
        assert!(!plan.applied());
        assert!(
            !plan.note().unwrap().contains("sk-secret"),
            "malformed model value echoed: {:?}",
            plan.note()
        );
        // Disabled provider list, allowlist, and
        // provider.use policy all refuse the redirect.
        let disabled = AppConfig {
            disabled_providers: vec!["inferway".to_string()],
            ..Default::default()
        };
        let agent = agent_with_model("helper", AgentSource::User, Some("inferway/qwen-x"));
        assert!(plan_child_model(&agent, &disabled)
            .note()
            .unwrap()
            .contains("disabled_providers"));
        let allowlist = AppConfig {
            enabled_providers: Some(vec!["openrouter".to_string()]),
            ..Default::default()
        };
        assert!(plan_child_model(&agent, &allowlist)
            .note()
            .unwrap()
            .contains("enabled_providers allowlist"));
        let policy_cfg = AppConfig {
            effective_policies: crate::policies::PolicySettings {
                statements: vec![crate::policies::PolicyStatement {
                    action: "provider.use".to_string(),
                    resource: "inferway".to_string(),
                    effect: crate::policies::PolicyEffect::Deny,
                    source: "user".to_string(),
                }],
            },
            ..Default::default()
        };
        assert!(plan_child_model(&agent, &policy_cfg)
            .note()
            .unwrap()
            .contains("provider.use policy"));
        // Unsafe endpoint on a configured provider.
        let mut unsafe_cfg = AppConfig::default();
        unsafe_cfg.providers.push(crate::config::ProviderConfig {
            id: "acme".to_string(),
            base_url: Some("http://example.com/v1".to_string()),
            ..Default::default()
        });
        let agent = agent_with_model("helper", AgentSource::User, Some("acme/model-x"));
        let plan = plan_child_model(&agent, &unsafe_cfg);
        assert!(!plan.applied());
        assert!(plan.note().unwrap().contains("no safe endpoint"));
        assert!(!plan.note().unwrap().contains("example.com"));
        // Disabled agent never applies its model.
        let mut agent = agent_with_model("helper", AgentSource::User, Some("inferway/qwen-x"));
        agent.disabled = true;
        assert!(!plan_child_model(&agent, &config).applied());
    }

    #[tokio::test]
    async fn applied_agent_model_runs_child_on_that_provider() {
        // Round 276: the child runs on the applied
        // provider (not the turn provider), events
        // name it for usage attribution, the report
        // header says which model ran, and the tool
        // description labels it for the delegator.
        let root = temp_project();
        let helper = agent_with_model(
            "helper",
            crate::agents::AgentSource::User,
            Some("inferway/qwen-x"),
        );
        let turn_provider = Arc::new(MockProvider::new(vec![Message::assistant(
            "turn provider must not run the child",
        )]));
        let child_provider = Arc::new(MockProvider::new(vec![Message::assistant(
            "child report from applied model",
        )]));
        let events: Arc<Mutex<Vec<SubagentEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let mut child_models = HashMap::new();
        child_models.insert(
            "helper".to_string(),
            ChildModelSelection::Applied {
                provider: child_provider.clone() as Arc<dyn ChatProvider>,
                provider_id: "inferway".to_string(),
                model_id: "qwen-x".to_string(),
                note: "inferway/qwen-x — agent model applied".to_string(),
            },
        );
        let tool = TaskTool::new(turn_provider.clone() as Arc<dyn ChatProvider>)
            .with_custom_agents(vec![helper])
            .with_child_models(child_models)
            .with_event_sink(Arc::new({
                let events = events.clone();
                move |event: SubagentEvent| events.lock().unwrap().push(event)
            }));
        assert!(
            tool.description()
                .contains("- helper: helper description [model: inferway/qwen-x]"),
            "{}",
            tool.description()
        );
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "Look.", "agent": "helper"}),
            )
            .await
            .unwrap();
        assert!(out.contains("child report from applied model"), "{out}");
        assert!(
            out.contains("[child model: inferway/qwen-x — agent model applied]"),
            "{out}"
        );
        assert!(
            turn_provider.seen_tools.lock().unwrap().is_empty(),
            "turn provider ran the child"
        );
        assert_eq!(child_provider.seen_tools.lock().unwrap().len(), 1);
        let captured = events.lock().unwrap();
        assert!(!captured.is_empty());
        assert!(captured.iter().all(|e| {
            e.provider_id.as_deref() == Some("inferway") && e.model_id.as_deref() == Some("qwen-x")
        }));
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    async fn inherited_agent_model_is_named_and_turn_provider_runs() {
        // Round 276: a configured model that did not
        // apply (project agent) inherits, and the
        // header + description say so; with no
        // selection attached at all the same holds.
        let root = temp_project();
        let helper = agent_with_model(
            "helper",
            crate::agents::AgentSource::ProjectOpencode,
            Some("inferway/qwen-x"),
        );
        let provider = Arc::new(MockProvider::new(vec![
            Message::assistant("first report"),
            Message::assistant("second report"),
        ]));
        let mut child_models = HashMap::new();
        child_models.insert(
            "helper".to_string(),
            ChildModelSelection::inherit(Some(
                "agent model inferway/qwen-x not applied — project agent".to_string(),
            )),
        );
        let tool = TaskTool::new(provider.clone() as Arc<dyn ChatProvider>)
            .with_custom_agents(vec![helper.clone()])
            .with_child_models(child_models);
        assert!(
            tool.description()
                .contains("[model: inherits the turn model]"),
            "{}",
            tool.description()
        );
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "Look.", "agent": "helper"}),
            )
            .await
            .unwrap();
        assert!(out.contains("first report"), "{out}");
        assert!(
            out.contains("[child model: agent model inferway/qwen-x not applied"),
            "{out}"
        );
        // No selection attached: still named, never silent.
        let tool =
            TaskTool::new(provider as Arc<dyn ChatProvider>).with_custom_agents(vec![helper]);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "Look.", "agent": "helper"}),
            )
            .await
            .unwrap();
        assert!(out.contains("second report"), "{out}");
        assert!(out.contains("no child provider was resolved"), "{out}");
        std::fs::remove_dir_all(&root).ok();
    }

    fn sampling_agent(
        name: &str,
        source: crate::agents::AgentSource,
        frontmatter: &str,
    ) -> CustomAgent {
        crate::agents::parse_agent_markdown(
            name,
            source,
            std::path::Path::new("agent.md"),
            &format!(
                "---\ndescription: {name} description\nmode: subagent\n{frontmatter}---\nBody.\n"
            ),
        )
        .unwrap()
    }

    #[test]
    fn child_sampling_plan_precedence_project_tighten_and_experiential() {
        use crate::agents::AgentSource;
        use crate::provider::{ReasoningEffort, ToolChoice, Verbosity};
        // Turn: explicit flag temperature, standing
        // config top_p / cap / reasoning / parallel.
        let turn = SamplingParams::resolve(
            SamplingParams {
                temperature: Some(0.1),
                ..Default::default()
            },
            SamplingParams {
                top_p: Some(0.9),
                max_output_tokens: Some(4096),
                reasoning_effort: Some(ReasoningEffort::High),
                parallel_tool_calls: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        // User agent: flag temperature kept, agent
        // top_p/variant/options beat config, cap and
        // parallel apply whole (user definition).
        let user = sampling_agent(
            "helper",
            AgentSource::User,
            "temperature: 0.7\ntop_p: 0.5\nvariant: max\noptions:\n  maxTokens: 8192\n  parallelToolCalls: false\n  stop: [SECRETSTOP]\n",
        );
        let plan = plan_child_sampling(&user, &turn, "inferway");
        assert_eq!(plan.params.temperature, Some(0.1), "explicit flag wins");
        assert_eq!(plan.kept_turn, ["temperature"]);
        assert_eq!(plan.params.top_p, Some(0.5));
        assert_eq!(plan.params.reasoning_effort, Some(ReasoningEffort::Max));
        assert_eq!(plan.params.max_output_tokens, Some(8192));
        assert_eq!(plan.params.parallel_tool_calls, Some(false));
        assert!(
            plan.applied.contains(&"top_p".to_string()),
            "{:?}",
            plan.applied
        );
        assert!(
            plan.applied
                .contains(&"reasoning_effort (variant)".to_string()),
            "{:?}",
            plan.applied
        );
        let note = plan.note(true).unwrap();
        assert!(note.contains("agent sampling applied"), "{note}");
        assert!(note.contains("kept from the explicit turn flag"), "{note}");
        assert!(!note.contains("SECRETSTOP"), "stop text echoed: {note}");
        assert!(!plan.turn_sampling_refused);

        // Project agent: temperature/top_p apply,
        // spend/behaviour fields tighten only — a
        // higher cap, higher reasoning, parallel
        // true, tool_choice required and verbosity
        // high do not apply; lower/equal forms do.
        let project = sampling_agent(
            "helper",
            AgentSource::ProjectOpencode,
            "temperature: 0.2\noptions:\n  maxTokens: 8192\n  reasoningEffort: max\n  parallelToolCalls: true\n  toolChoice: required\n  textVerbosity: high\n",
        );
        let plan = plan_child_sampling(&project, &turn, "inferway");
        assert_eq!(plan.params.temperature, Some(0.1), "flag still wins");
        assert_eq!(plan.params.max_output_tokens, Some(4096));
        assert_eq!(plan.params.reasoning_effort, Some(ReasoningEffort::High));
        assert_eq!(
            plan.params.parallel_tool_calls,
            Some(true),
            "turn value stands"
        );
        assert_eq!(plan.params.tool_choice, None);
        assert_eq!(plan.params.verbosity, None);
        assert_eq!(plan.not_applied.len(), 5, "{:?}", plan.not_applied);
        assert!(
            plan.not_applied
                .iter()
                .all(|n| n.contains("project agent tighten-only")),
            "{:?}",
            plan.not_applied
        );
        let project_tight = sampling_agent(
            "helper",
            AgentSource::ProjectOpencode,
            "options:\n  maxTokens: 1024\n  reasoningEffort: low\n  parallelToolCalls: false\n  toolChoice: none\n  textVerbosity: low\n",
        );
        let plan = plan_child_sampling(&project_tight, &turn, "inferway");
        assert_eq!(plan.params.max_output_tokens, Some(1024));
        assert_eq!(plan.params.reasoning_effort, Some(ReasoningEffort::Low));
        assert_eq!(plan.params.parallel_tool_calls, Some(false));
        assert_eq!(plan.params.tool_choice, Some(ToolChoice::None));
        assert_eq!(plan.params.verbosity, Some(Verbosity::Low));
        assert!(plan.not_applied.is_empty(), "{:?}", plan.not_applied);

        // Experiential Labs: agent medium variant
        // does not apply (turn high stands, model
        // not refused), parallel strips whoever set
        // it, low/high/max apply.
        let medium = sampling_agent(
            "helper",
            AgentSource::User,
            "variant: medium\noptions:\n  parallelToolCalls: true\n",
        );
        let plan = plan_child_sampling(&medium, &turn, EXPERIENTIAL_LABS_PRESET_ID);
        assert_eq!(plan.params.reasoning_effort, Some(ReasoningEffort::High));
        assert_eq!(plan.params.parallel_tool_calls, None);
        assert!(!plan.turn_sampling_refused);
        assert!(
            plan.not_applied
                .iter()
                .any(|n| n.contains("low/high/max only")),
            "{:?}",
            plan.not_applied
        );
        assert_eq!(plan.stripped.len(), 1, "{:?}", plan.stripped);
        // Turn config minimal + agent low override:
        // the valid agent level rescues an applied
        // Experiential model; without it the turn
        // sampling is refused (caller falls back).
        let turn_minimal = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                reasoning_effort: Some(ReasoningEffort::Minimal),
                ..Default::default()
            },
        )
        .unwrap();
        let low = sampling_agent("helper", AgentSource::User, "variant: low\n");
        let plan = plan_child_sampling(&low, &turn_minimal, EXPERIENTIAL_LABS_PRESET_ID);
        assert_eq!(plan.params.reasoning_effort, Some(ReasoningEffort::Low));
        assert!(!plan.turn_sampling_refused);
        let plain = sampling_agent("helper", AgentSource::User, "");
        let plan = plan_child_sampling(&plain, &turn_minimal, EXPERIENTIAL_LABS_PRESET_ID);
        assert!(plan.turn_sampling_refused);
        assert!(plan.note(true).is_none());
        // Explicit flag minimal beats agent low and
        // is still refused for Experiential.
        let turn_flag = SamplingParams::resolve(
            SamplingParams {
                reasoning_effort: Some(ReasoningEffort::Minimal),
                ..Default::default()
            },
            SamplingParams::default(),
        )
        .unwrap();
        let plan = plan_child_sampling(&low, &turn_flag, EXPERIENTIAL_LABS_PRESET_ID);
        assert_eq!(plan.kept_turn, ["reasoning_effort"]);
        assert!(plan.turn_sampling_refused);
        // Custom variant: named not applied.
        let custom = sampling_agent("helper", AgentSource::User, "variant: thinking\n");
        let plan = plan_child_sampling(&custom, &turn, "inferway");
        assert!(
            plan.not_applied
                .iter()
                .any(|n| n.contains("variant \"thinking\"")),
            "{:?}",
            plan.not_applied
        );
        // Round 278: declared variant applies to the
        // child; a project agent choosing it still
        // tightens only on spend fields.
        let mut warnings = Vec::new();
        let declared = crate::variants::parse_model_variants(
            &serde_json::json!({"variants": {"thinking": {
                "reasoningEffort": "low", "topP": 0.2,
                "maxTokens": 99999, "parallelToolCalls": true,
                "headers": {"X-Team": "sekrit-team"},
                "body": {"metadata": {"team": "sekrit-team"}}}}}),
            "user",
            "inferway",
            "qwen-x",
            &mut warnings,
        )
        .into_iter()
        .next()
        .unwrap();
        let plan = plan_child_sampling_with_variant(&custom, &turn, "inferway", Some(&declared));
        assert_eq!(plan.params.top_p, Some(0.2));
        assert_eq!(plan.params.max_output_tokens, Some(99999));
        assert!(
            plan.applied
                .iter()
                .any(|f| f == "top_p (variant \"thinking\")"),
            "{:?}",
            plan.applied
        );
        // Round 313: user agent's variant identity
        // threads to the child, body/headers named
        // applied (values never shown).
        assert_eq!(plan.variant.as_deref(), Some("thinking"));
        assert!(
            plan.applied
                .iter()
                .any(|f| f == "body (variant \"thinking\")"),
            "{:?}",
            plan.applied
        );
        assert!(
            plan.applied
                .iter()
                .any(|f| f == "headers (variant \"thinking\")"),
            "{:?}",
            plan.applied
        );
        assert!(!plan.note(true).unwrap().contains("sekrit"));
        let project_custom = sampling_agent("helper", AgentSource::Project, "variant: thinking\n");
        let plan =
            plan_child_sampling_with_variant(&project_custom, &turn, "inferway", Some(&declared));
        assert_eq!(plan.params.top_p, Some(0.2), "non-spend field applies");
        assert_ne!(
            plan.params.max_output_tokens,
            Some(99999),
            "project cannot raise cap"
        );
        assert_eq!(
            plan.params.parallel_tool_calls,
            turn.params.parallel_tool_calls
        );
        assert!(
            plan.not_applied
                .iter()
                .any(|n| n.contains("max_output_tokens") && n.contains("tighten-only")),
            "{:?}",
            plan.not_applied
        );
        // Round 313: a project agent cannot switch
        // on the variant's body/headers for a
        // delegated child; identity is withheld.
        assert_eq!(plan.variant, None);
        assert!(
            plan.not_applied
                .iter()
                .any(|n| n.contains("body/headers") && n.contains("tighten-only")),
            "{:?}",
            plan.not_applied
        );
        // Experiential: declared medium does not apply,
        // parallel stripped, turn level stands.
        let mut warnings = Vec::new();
        let declared_medium = crate::variants::parse_model_variants(
            &serde_json::json!({"variants": {"thinking": {
                "reasoningEffort": "medium", "parallelToolCalls": true}}}),
            "user",
            "experiential-labs",
            "m",
            &mut warnings,
        )
        .into_iter()
        .next()
        .unwrap();
        let plan = plan_child_sampling_with_variant(
            &custom,
            &turn,
            EXPERIENTIAL_LABS_PRESET_ID,
            Some(&declared_medium),
        );
        assert_eq!(plan.params.reasoning_effort, Some(ReasoningEffort::High));
        assert_eq!(plan.params.parallel_tool_calls, None);
        assert_eq!(plan.stripped.len(), 1, "{:?}", plan.stripped);
    }

    /// Provider that records the sampling it was
    /// resampled with (round 277 execution test).
    struct SamplingProvider {
        seen: Arc<Mutex<Vec<SamplingParams>>>,
        sampling: SamplingParams,
        variant: Option<String>,
    }

    #[async_trait]
    impl ChatProvider for SamplingProvider {
        fn with_sampling_params(&self, sampling: SamplingParams) -> Option<Arc<dyn ChatProvider>> {
            Some(Arc::new(SamplingProvider {
                seen: self.seen.clone(),
                sampling,
                variant: self.variant.clone(),
            }))
        }

        fn variant_name(&self) -> Option<String> {
            self.variant.clone()
        }

        fn with_sampling_params_and_variant(
            &self,
            sampling: SamplingParams,
            variant: Option<String>,
        ) -> Option<Arc<dyn ChatProvider>> {
            Some(Arc::new(SamplingProvider {
                seen: self.seen.clone(),
                sampling,
                variant,
            }))
        }

        async fn chat(&self, _messages: &[Message], _tools: &[Value]) -> anyhow::Result<Message> {
            self.seen.lock().unwrap().push(self.sampling.clone());
            Ok(Message::assistant("sampled report"))
        }
    }

    #[tokio::test]
    async fn child_runs_on_agent_sampling_and_header_names_it() {
        use crate::agents::AgentSource;
        let root = temp_project();
        let helper = sampling_agent(
            "helper",
            AgentSource::User,
            "temperature: 0.7\ntop_p: 0.5\nvariant: low\noptions:\n  stop: [SECRETSTOP]\n",
        );
        let turn = SamplingParams::resolve(
            SamplingParams {
                seed: Some(7),
                ..Default::default()
            },
            SamplingParams {
                temperature: Some(1.5),
                ..Default::default()
            },
        )
        .unwrap();
        let seen: Arc<Mutex<Vec<SamplingParams>>> = Arc::new(Mutex::new(Vec::new()));
        let provider: Arc<dyn ChatProvider> = Arc::new(SamplingProvider {
            seen: seen.clone(),
            sampling: turn.params.clone(),
            variant: None,
        });
        let tool = TaskTool::new(provider)
            .with_custom_agents(vec![helper.clone()])
            .with_turn_sampling(turn.clone(), "inferway");
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "Look.", "agent": "helper"}),
            )
            .await
            .unwrap();
        assert!(out.contains("sampled report"), "{out}");
        assert!(
            out.contains("[child sampling: agent sampling applied: temperature, top_p, reasoning_effort (variant), stop]"),
            "{out}"
        );
        assert!(!out.contains("SECRETSTOP"), "{out}");
        {
            let seen = seen.lock().unwrap();
            assert_eq!(seen.len(), 1);
            assert_eq!(seen[0].temperature, Some(0.7));
            assert_eq!(seen[0].top_p, Some(0.5));
            assert_eq!(
                seen[0].reasoning_effort,
                Some(crate::provider::ReasoningEffort::Low)
            );
            assert_eq!(seen[0].seed, Some(7), "turn flag rides along");
        }

        // A provider that cannot be resampled (the
        // scripted mock) runs on turn sampling and
        // the header says the agent sampling did
        // not apply — never a silent claim.
        let provider = Arc::new(MockProvider::new(vec![Message::assistant(
            "turn-sampled report",
        )]));
        let tool = TaskTool::new(provider as Arc<dyn ChatProvider>)
            .with_custom_agents(vec![helper.clone()])
            .with_turn_sampling(turn.clone(), "inferway");
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "Look.", "agent": "helper"}),
            )
            .await
            .unwrap();
        assert!(out.contains("cannot be resampled"), "{out}");
        assert!(!out.contains("agent sampling applied"), "{out}");

        // No turn sampling attached: named too.
        let provider = Arc::new(MockProvider::new(vec![Message::assistant("plain report")]));
        let tool =
            TaskTool::new(provider as Arc<dyn ChatProvider>).with_custom_agents(vec![helper]);
        let out = tool
            .execute(
                &ctx,
                &json!({"description": "look", "prompt": "Look.", "agent": "helper"}),
            )
            .await
            .unwrap();
        assert!(out.contains("no turn sampling was attached"), "{out}");
        std::fs::remove_dir_all(&root).ok();
    }
}
