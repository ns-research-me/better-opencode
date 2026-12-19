//! Context compaction: when the estimated token count of a transcript
//! exceeds a limit, replace the older messages with a single summary
//! message, keeping every system message and the most recent messages
//! verbatim.
//!
//! Token counts are *estimates* (no tokenizer dependency): roughly
//! 4 characters per token plus a small per-message overhead, the usual
//! rule of thumb for English/code. That is plenty for deciding *when*
//! to compact; callers should leave headroom under the model's real
//! context window (see [`CompactionConfig::for_context_window`]).
//!
//! Two ways to summarize:
//!
//! * [`compact_messages`] — pure and offline: a deterministic
//!   extractive summary (role-tagged excerpts, tool-call names). Used
//!   as the fallback when no provider is available.
//! * The agent loop ([`crate::agent::AgentLoop`]) asks the provider
//!   itself for a prose summary via [`plan_compaction`] +
//!   [`CompactionPlan::apply`], falling back to the extractive summary
//!   if that call fails, so compaction never fails a run.
//! * [`compact_messages_manual`] — the user asked for it now
//!   (`/compact`, `boc sessions compact-history`): no token
//!   threshold, a chosen recent tail kept verbatim, and the offline
//!   extractive summary (no model call, no cost). It refuses to
//!   replace history when the summary would not actually shrink
//!   the estimated context.
//!
//! The summary is inserted as a `user` message (not `system`) so a
//! later compaction can re-summarize it instead of summaries piling up
//! as untouchable system messages. It is clearly labelled as an
//! auto-generated summary, not a new instruction.
//!
//! Round 233: OpenCode's `compaction` config
//! (`auto` / `prune` / `reserved`) merges live from
//! trusted layers (see `crate::merged_config`).
//! `auto: false` turns the automatic path off
//! (manual `/compact` still works — the user asked);
//! `reserved` is the token buffer left below the
//! model's context window before compacting;
//! `prune: true` first replaces old, large tool
//! outputs outside the kept tail with a labelled
//! placeholder, and only summary-compacts if that
//! was not enough. Pruning replaces the stored
//! tool output (the returned transcript is what
//! shells persist, exactly as with a summary) —
//! the placeholder says how much was removed and
//! that re-running the tool restores it.
//!
//! Round 263 adds OpenCode v2's
//! `compaction.keep.tokens` (recent conversation
//! kept beside the summary, by estimated tokens
//! instead of a message count; v1
//! `preserve_recent_tokens` is its alias) and
//! `compaction.buffer` (share of the window kept
//! free, `"15%"` / `"12.5%"`, or a token count;
//! the newer spelling of `reserved`). Token
//! counts here are the same ~4-chars/token
//! estimate as the threshold, not a tokenizer.
//! `compaction.background` (write the summary
//! ahead of time) still warns as not applied;
//! manual compaction keeps its explicit
//! recent-message count.
//!
//! Round 264 adds v1's `compaction.tail_turns`:
//! at most that many recent user turns (a user
//! message plus its following assistant/tool
//! messages) stay verbatim beside the summary,
//! on top of the token/count tail — both caps
//! apply, whichever keeps less. OpenCode v2
//! dropped the field (warns and ignores it, as
//! with `prune`); like `prune`, the v1 spelling
//! is honoured here so a migrated config keeps
//! the retention it asked for. A prior
//! compaction summary is not a user turn and
//! never consumes the budget.

use crate::types::{Message, Role};
use serde::{Deserialize, Serialize};

/// Header every summary message starts with.
pub const SUMMARY_HEADER: &str =
    "[Context summary — the earlier part of this conversation was compacted \
     to fit the context window. This is an auto-generated summary of those \
     messages, not a new instruction.]";

/// Per-message overhead (role, separators, tool-call framing).
const MESSAGE_OVERHEAD_TOKENS: usize = 4;

/// Estimate tokens in a text fragment: ~4 chars/token, rounded up.
/// Empty text is 0; any non-empty text is at least 1.
pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    chars.div_ceil(4)
}

/// Rough per-image token estimate. Vision models bill images by
/// tiles/pixels, not base64 length; 1024 is a deliberately
/// conservative stand-in so compaction triggers before a transcript
/// full of screenshots blows the real window.
pub const IMAGE_TOKEN_ESTIMATE: usize = 1024;

/// Estimate tokens for one message, including its tool calls.
pub fn estimate_message_tokens(message: &Message) -> usize {
    let mut total = MESSAGE_OVERHEAD_TOKENS
        + estimate_tokens(&message.content)
        + message.images.len() * IMAGE_TOKEN_ESTIMATE;
    for call in &message.tool_calls {
        total += MESSAGE_OVERHEAD_TOKENS
            + estimate_tokens(&call.name)
            + estimate_tokens(&call.arguments.to_string());
    }
    if let Some(id) = &message.tool_call_id {
        total += estimate_tokens(id);
    }
    total
}

/// Estimate tokens for a whole transcript.
pub fn estimate_messages_tokens(messages: &[Message]) -> usize {
    messages.iter().map(estimate_message_tokens).sum()
}

/// When and how aggressively to compact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactionConfig {
    /// Compact when the estimate exceeds this many tokens.
    pub max_tokens: usize,
    /// Non-system messages kept verbatim at the tail. The window is
    /// extended backwards if needed so it never starts with an orphan
    /// tool result (whose tool call was summarized away).
    pub keep_recent: usize,
    /// Cap on the extractive summary's length, in characters. (A
    /// provider-written summary is additionally trimmed to fit the
    /// token budget left by system + recent messages when possible.)
    pub summary_max_chars: usize,
    /// Round 233 (OpenCode `compaction.prune`):
    /// before summary-compacting, replace old large
    /// tool outputs outside the kept tail with a
    /// placeholder; if that brings the estimate
    /// under the limit, no summary is written.
    /// Default false, as in OpenCode.
    #[serde(default)]
    pub prune: bool,
    /// Round 263 (OpenCode
    /// `compaction.keep.tokens`): keep roughly
    /// this many estimated tokens of recent
    /// non-system conversation verbatim instead
    /// of `keep_recent` messages. `Some(0)`
    /// keeps none. The tail still extends
    /// backwards so it never starts with an
    /// orphan tool result, and a tail covering
    /// everything means nothing to summarize.
    #[serde(default)]
    pub keep_tokens: Option<usize>,
    /// Round 264 (OpenCode v1
    /// `compaction.tail_turns`): at most this
    /// many recent user turns kept verbatim,
    /// capping whichever tail `keep_tokens` /
    /// `keep_recent` chose. `Some(0)` keeps no
    /// turn verbatim. The orphan-tool extension
    /// may still pull the issuing assistant in.
    #[serde(default)]
    pub tail_turns: Option<usize>,
}

impl Default for CompactionConfig {
    fn default() -> Self {
        Self {
            max_tokens: 100_000,
            keep_recent: 12,
            summary_max_chars: 8_000,
            prune: false,
            keep_tokens: None,
            tail_turns: None,
        }
    }
}

/// Round 263: OpenCode `compaction.buffer` —
/// how much of the model window stays free
/// before automatic compaction starts, either
/// a percentage of the window (stored as basis
/// points, so `"12.5%"` is exact) or a token
/// count. Serializes back to the config
/// spelling (`"15%"` / `20000`) for summaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionBuffer {
    PercentBp(u32),
    Tokens(u64),
}

impl CompactionBuffer {
    /// Config spelling: `"15%"`, `"12.5%"`, or
    /// the token count.
    pub fn display(&self) -> String {
        match self {
            Self::Tokens(tokens) => tokens.to_string(),
            Self::PercentBp(bp) => {
                let whole = bp / 100;
                let frac = bp % 100;
                if frac == 0 {
                    format!("{whole}%")
                } else if frac % 10 == 0 {
                    format!("{whole}.{}%", frac / 10)
                } else {
                    format!("{whole}.{frac:02}%")
                }
            }
        }
    }
}

impl Serialize for CompactionBuffer {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Tokens(tokens) => serializer.serialize_u64(*tokens),
            Self::PercentBp(_) => serializer.serialize_str(&self.display()),
        }
    }
}

/// Parse a `compaction.buffer` value (round
/// 263): a percentage string from `"1%"` to
/// `"99%"` (decimals allowed, at most two
/// decimal places so basis points stay exact)
/// or an integer token count from 0 to
/// 2,000,000 (the `reserved` cap). Anything
/// else is `None`; callers warn by field name
/// and never echo the value.
pub fn parse_compaction_buffer(value: &serde_json::Value) -> Option<CompactionBuffer> {
    if let Some(tokens) = value.as_u64() {
        return (tokens <= 2_000_000).then_some(CompactionBuffer::Tokens(tokens));
    }
    let text = value.as_str()?.trim();
    let number = text.strip_suffix('%')?.trim();
    if number.is_empty()
        || !number.chars().all(|c| c.is_ascii_digit() || c == '.')
        || number.matches('.').count() > 1
    {
        return None;
    }
    let (whole, frac) = match number.split_once('.') {
        Some((whole, frac)) => (whole, frac),
        None => (number, ""),
    };
    if whole.is_empty() || frac.len() > 2 || (number.contains('.') && frac.is_empty()) {
        return None;
    }
    let whole: u32 = whole.parse().ok()?;
    let frac_bp: u32 = match frac.len() {
        0 => 0,
        1 => frac.parse::<u32>().ok()? * 10,
        _ => frac.parse().ok()?,
    };
    let bp = whole.checked_mul(100)?.checked_add(frac_bp)?;
    (100..=9_900)
        .contains(&bp)
        .then_some(CompactionBuffer::PercentBp(bp))
}

/// Effective `compaction` settings (round 233):
/// each field optional, with the layer that set
/// it, merged field-for-field across trusted
/// config layers by `crate::merged_config`.
/// Absent fields keep the built-in behaviour
/// (auto on, prune off, 80%-of-window / 100k
/// threshold).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CompactionSettings {
    pub auto: Option<bool>,
    pub auto_source: Option<String>,
    pub prune: Option<bool>,
    pub prune_source: Option<String>,
    /// Token buffer left below the context window
    /// (OpenCode `compaction.reserved`).
    pub reserved: Option<u64>,
    pub reserved_source: Option<String>,
    /// Round 263: recent estimated tokens kept
    /// beside the summary (OpenCode
    /// `compaction.keep.tokens`, v1 alias
    /// `preserve_recent_tokens`).
    pub keep_tokens: Option<u64>,
    pub keep_source: Option<String>,
    /// Round 263: window share kept free
    /// (OpenCode `compaction.buffer`). Merged
    /// as a unit with `reserved`: a layer
    /// setting either replaces the other, and
    /// within one layer `buffer` wins.
    pub buffer: Option<CompactionBuffer>,
    pub buffer_source: Option<String>,
    /// Round 264: recent user turns kept
    /// verbatim at most (OpenCode v1
    /// `compaction.tail_turns`).
    pub tail_turns: Option<u64>,
    pub tail_source: Option<String>,
}

impl CompactionSettings {
    pub fn is_empty(&self) -> bool {
        self.auto.is_none()
            && self.prune.is_none()
            && self.reserved.is_none()
            && self.keep_tokens.is_none()
            && self.buffer.is_none()
            && self.tail_turns.is_none()
    }

    /// The automatic-compaction config for one
    /// turn, or `None` when `auto: false` (or the
    /// `OPENCODE_DISABLE_AUTOCOMPACT` env, folded
    /// in at discovery) turned it off. Manual
    /// compaction never consults this.
    ///
    /// Threshold: a configured `buffer`
    /// (round 263) or `reserved` sets the room
    /// kept free below the window (or below the
    /// 100k default when the window is unknown,
    /// so the setting still bites rather than
    /// being silently inert). Without either,
    /// the pre-233 rule stands (80% of a known
    /// window, else 100k) — OpenCode's own
    /// default buffer is 15% / at least 16k,
    /// and that default is deliberately not
    /// adopted here. `keep_tokens` rides along
    /// for the tail split.
    pub fn resolve(&self, context_window: Option<u64>) -> Option<CompactionConfig> {
        if self.auto == Some(false) {
            return None;
        }
        let window = context_window.filter(|window| *window > 0);
        // Round 263: `buffer` is the newer
        // spelling of the same free-window room
        // as `reserved` and wins when set (the
        // merge already keeps only one of them).
        // A percentage applies to the known
        // window, or to the 100k default base
        // when the window is unknown, so it
        // still bites. A token buffer at least
        // as large as the window (or the 100k
        // base) is ignored and the default rule
        // applies, as OpenCode documents; the
        // older `reserved` keeps its round-233
        // floor instead. Every threshold floors
        // at 1,000 so a buffer cannot make every
        // turn compact.
        let default_max = match window {
            Some(window) => CompactionConfig::for_context_window(window).max_tokens,
            None => CompactionConfig::default().max_tokens,
        };
        let max_tokens = match (self.buffer, self.reserved) {
            (Some(CompactionBuffer::PercentBp(bp)), _) => {
                let base = window.unwrap_or(100_000);
                usize::try_from(base.saturating_mul(u64::from(10_000 - bp)) / 10_000)
                    .unwrap_or(usize::MAX)
                    .max(1_000)
            }
            (Some(CompactionBuffer::Tokens(tokens)), _) => {
                let base = window.unwrap_or(100_000);
                if tokens >= base {
                    default_max
                } else {
                    usize::try_from(base - tokens)
                        .unwrap_or(usize::MAX)
                        .max(1_000)
                }
            }
            (None, Some(reserved)) => {
                let base = window.unwrap_or(100_000);
                usize::try_from(base.saturating_sub(reserved))
                    .unwrap_or(usize::MAX)
                    .max(1_000)
            }
            (None, None) => default_max,
        };
        let mut config = CompactionConfig::new(max_tokens);
        config.prune = self.prune.unwrap_or(false);
        config.keep_tokens = self
            .keep_tokens
            .map(|tokens| usize::try_from(tokens).unwrap_or(usize::MAX));
        config.tail_turns = self
            .tail_turns
            .map(|turns| usize::try_from(turns).unwrap_or(usize::MAX));
        Some(config)
    }
}

impl CompactionConfig {
    pub fn new(max_tokens: usize) -> Self {
        Self {
            max_tokens,
            ..Self::default()
        }
    }

    /// Derive a config from a model's context window: compact at 80%
    /// of the window, leaving room for the reply and for estimate
    /// error. A zero/unknown window yields the default.
    pub fn for_context_window(context_window: u64) -> Self {
        if context_window == 0 {
            return Self::default();
        }
        Self::new((context_window as usize).saturating_mul(4) / 5)
    }

    pub fn with_keep_recent(mut self, keep_recent: usize) -> Self {
        self.keep_recent = keep_recent;
        self
    }

    pub fn with_keep_tokens(mut self, keep_tokens: Option<usize>) -> Self {
        self.keep_tokens = keep_tokens;
        self
    }

    pub fn with_tail_turns(mut self, tail_turns: Option<usize>) -> Self {
        self.tail_turns = tail_turns;
        self
    }

    pub fn with_prune(mut self, prune: bool) -> Self {
        self.prune = prune;
        self
    }

    pub fn needs_compaction(&self, messages: &[Message]) -> bool {
        estimate_messages_tokens(messages) > self.max_tokens
    }
}

/// A planned compaction: which messages are kept verbatim and which
/// are to be replaced by a summary. Build with [`plan_compaction`],
/// then [`CompactionPlan::apply`] with a summary (provider-written or
/// [`CompactionPlan::extractive_summary`]).
#[derive(Debug, Clone, PartialEq)]
pub struct CompactionPlan {
    /// System messages, kept verbatim, in original order.
    pub system: Vec<Message>,
    /// Older non-system messages to be summarized away.
    pub old: Vec<Message>,
    /// Recent non-system messages kept verbatim.
    pub recent: Vec<Message>,
    pub tokens_before: usize,
    config: CompactionConfig,
}

impl CompactionPlan {
    pub fn config(&self) -> CompactionConfig {
        self.config
    }

    /// Deterministic offline summary of `old`: role-tagged excerpts,
    /// oldest first, capped at `summary_max_chars` and at what fits
    /// the token budget. Tool calls are named (with truncated
    /// arguments) and tool results excerpted, so file paths /
    /// commands / errors survive.
    pub fn extractive_summary(&self) -> String {
        let cap = self
            .config
            .summary_max_chars
            .min(self.summary_body_char_cap());
        extractive_summary(&self.old, cap)
    }

    /// Characters available for the summary body under `max_tokens`
    /// after system + recent + header (at least a stub).
    fn summary_body_char_cap(&self) -> usize {
        let kept_tokens =
            estimate_messages_tokens(&self.system) + estimate_messages_tokens(&self.recent);
        let budget_tokens = self.config.max_tokens.saturating_sub(kept_tokens);
        let header_tokens = MESSAGE_OVERHEAD_TOKENS + estimate_tokens(SUMMARY_HEADER);
        budget_tokens
            .saturating_sub(header_tokens)
            .saturating_mul(4)
            .max(400)
    }

    /// Render `old` as plain text for a provider summarization prompt.
    /// Each message is excerpted so the summarization request itself
    /// stays bounded even if one tool result was huge.
    pub fn render_old_for_summarizer(&self) -> String {
        let mut out = String::new();
        for message in &self.old {
            out.push_str(&render_message(message, 2_000));
            out.push('\n');
            if out.chars().count() > 60_000 {
                out.push_str("…[earlier messages truncated for summarization]\n");
                break;
            }
        }
        out
    }

    /// Assemble the compacted transcript: system messages, one summary
    /// message, then the recent tail. The summary is trimmed (with a
    /// truncation note) if system + recent leave less room than it
    /// needs under `max_tokens`; if system + recent alone already
    /// exceed the limit, the summary is still included (best effort —
    /// dropping the only record of the old messages would be worse)
    /// and `tokens_after` honestly reports the overage. An empty
    /// summary falls back to the extractive one.
    pub fn apply(self, summary: &str) -> CompactionOutcome {
        let summary = summary.trim();
        let summary = if summary.is_empty() {
            self.extractive_summary()
        } else {
            summary.to_string()
        };
        let body = truncate_chars(&summary, self.summary_body_char_cap());
        let removed_count = self.old.len();
        let mut messages = self.system.clone();
        messages.push(Message::user(format!("{SUMMARY_HEADER}\n\n{body}")));
        messages.extend(self.recent.iter().cloned());
        let tokens_after = estimate_messages_tokens(&messages);
        CompactionOutcome {
            messages,
            compacted: true,
            removed_count,
            tokens_before: self.tokens_before,
            tokens_after,
        }
    }
}

/// Result of a compaction attempt. When `compacted` is false,
/// `messages` is the input unchanged.
#[derive(Debug, Clone, PartialEq)]
pub struct CompactionOutcome {
    pub messages: Vec<Message>,
    pub compacted: bool,
    /// Messages replaced by the summary (0 when not compacted).
    pub removed_count: usize,
    pub tokens_before: usize,
    pub tokens_after: usize,
}

/// Placeholder prefix a pruned tool output is
/// replaced with (round 233). The full text names
/// the removed size; nothing of the original
/// output survives in it.
pub const PRUNED_TOOL_OUTPUT_PREFIX: &str = "[tool output pruned by compaction.prune:";

/// Smallest tool output worth pruning (chars):
/// below this the placeholder saves nothing.
const PRUNE_MIN_CHARS: usize = 512;

/// Result of [`prune_old_tool_outputs`].
#[derive(Debug, Clone, PartialEq)]
pub struct PruneOutcome {
    pub messages: Vec<Message>,
    /// Tool outputs replaced with a placeholder.
    pub pruned_count: usize,
    pub tokens_before: usize,
    pub tokens_after: usize,
}

/// Split index into the non-system messages:
/// everything before it is old (summarized or
/// prunable), everything from it is the kept
/// recent tail. `None` when there is nothing
/// old to work on. By message count
/// (`keep_recent`) normally; round 263's
/// `keep_tokens` keeps roughly that many
/// estimated tokens instead, walking backwards
/// until the budget is met (one huge last
/// message is kept alone; `Some(0)` keeps
/// none). Either way the tail extends
/// backwards so it never starts with an orphan
/// tool result whose call was summarized away.
/// Round 264's `tail_turns` additionally caps
/// the tail at a whole number of recent user
/// turns (see below).
fn tail_split(rest: &[&Message], config: &CompactionConfig) -> Option<usize> {
    if rest.is_empty() {
        return None;
    }
    let mut split = match config.keep_tokens {
        Some(0) => rest.len(),
        Some(keep_tokens) => {
            let mut split = rest.len();
            let mut kept = 0usize;
            while split > 0 && kept < keep_tokens {
                split -= 1;
                kept = kept.saturating_add(estimate_message_tokens(rest[split]));
            }
            split
        }
        // Round 264: a count tail covering
        // everything is split 0, not an early
        // return — a `tail_turns` cap below can
        // still make older turns summarizable.
        None => rest.len().saturating_sub(config.keep_recent),
    };
    // Round 264 (`tail_turns`): cap the tail at
    // the start of the Nth-from-last user turn.
    // Both caps apply — whichever split is later
    // (keeps less) wins. A prior summary message
    // is not a user turn. `Some(0)` keeps no turn
    // verbatim; fewer turns than the cap is no cap.
    if let Some(tail_turns) = config.tail_turns {
        if tail_turns == 0 {
            split = rest.len();
        } else {
            let starts: Vec<usize> = rest
                .iter()
                .enumerate()
                .filter(|(_, m)| m.role == Role::User && !m.content.starts_with(SUMMARY_HEADER))
                .map(|(index, _)| index)
                .collect();
            if starts.len() > tail_turns {
                split = split.max(starts[starts.len() - tail_turns]);
            }
        }
    }
    while split > 0 && split < rest.len() && rest[split].role == Role::Tool {
        split -= 1;
    }
    if split == 0 {
        return None;
    }
    Some(split)
}

/// Round 233 (`compaction.prune`): when the
/// estimate is over the limit, replace old large
/// tool outputs — oldest first, outside the kept
/// recent tail, already-pruned outputs skipped —
/// with a labelled placeholder, stopping as soon
/// as the estimate fits. User/assistant text is
/// never touched, tool-call ids survive (the
/// transcript stays well-formed), and within the
/// limit (or with `prune` off) the input returns
/// unchanged with `pruned_count: 0`. The caller
/// summary-compacts afterwards only if the
/// pruned transcript is still over.
pub fn prune_old_tool_outputs(messages: &[Message], config: &CompactionConfig) -> PruneOutcome {
    let tokens_before = estimate_messages_tokens(messages);
    let unchanged = |messages: &[Message]| PruneOutcome {
        messages: messages.to_vec(),
        pruned_count: 0,
        tokens_before,
        tokens_after: tokens_before,
    };
    if !config.prune || tokens_before <= config.max_tokens {
        return unchanged(messages);
    }
    // Indices of the kept tail (by count, or by
    // estimated tokens with round 263's
    // `keep_tokens`), extended backwards over
    // tool results exactly as the summary plan
    // extends its tail, so a tool output whose
    // call is in the tail is never pruned from
    // under it. Keeping nothing protects
    // nothing.
    let non_system: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(_, m)| m.role != Role::System)
        .map(|(index, _)| index)
        .collect();
    let rest: Vec<&Message> = non_system.iter().map(|&index| &messages[index]).collect();
    let Some(split) = tail_split(&rest, config) else {
        return unchanged(messages);
    };
    let protected_from = if split < non_system.len() {
        non_system[split]
    } else {
        messages.len()
    };
    let mut out = messages.to_vec();
    let mut pruned_count = 0usize;
    let mut tokens_after = tokens_before;
    for message in out.iter_mut().take(protected_from) {
        if tokens_after <= config.max_tokens {
            break;
        }
        if message.role != Role::Tool
            || message.content.chars().count() <= PRUNE_MIN_CHARS
            || message.content.starts_with(PRUNED_TOOL_OUTPUT_PREFIX)
        {
            continue;
        }
        let removed_chars = message.content.chars().count();
        let before = estimate_message_tokens(message);
        message.content = format!(
            "{PRUNED_TOOL_OUTPUT_PREFIX} {removed_chars} chars removed to fit the \
             context window; re-run the tool if you need this output again]"
        );
        message.images.clear();
        let after = estimate_message_tokens(message);
        tokens_after = tokens_after.saturating_sub(before.saturating_sub(after));
        pruned_count += 1;
    }
    if pruned_count == 0 {
        return unchanged(messages);
    }
    PruneOutcome {
        tokens_after: estimate_messages_tokens(&out),
        messages: out,
        pruned_count,
        tokens_before,
    }
}

/// Decide whether/how to compact. Returns `None` when the transcript
/// is within the limit, or when there is nothing summarizable (only
/// system + recent messages — compacting those would lose the live
/// tail, so the caller gets the transcript back unchanged and the
/// provider's own limit handling applies).
pub fn plan_compaction(messages: &[Message], config: &CompactionConfig) -> Option<CompactionPlan> {
    plan_compaction_inner(messages, config, false)
}

fn plan_compaction_inner(
    messages: &[Message],
    config: &CompactionConfig,
    force: bool,
) -> Option<CompactionPlan> {
    let tokens_before = estimate_messages_tokens(messages);
    if !force && tokens_before <= config.max_tokens {
        return None;
    }
    let system: Vec<Message> = messages
        .iter()
        .filter(|m| m.role == Role::System)
        .cloned()
        .collect();
    let rest: Vec<Message> = messages
        .iter()
        .filter(|m| m.role != Role::System)
        .cloned()
        .collect();
    let rest_refs: Vec<&Message> = rest.iter().collect();
    let split = tail_split(&rest_refs, config)?;
    let (old, recent) = rest.split_at(split);
    Some(CompactionPlan {
        system,
        old: old.to_vec(),
        recent: recent.to_vec(),
        tokens_before,
        config: *config,
    })
}

/// Compact with the offline extractive summary. No-op (input returned
/// unchanged, `compacted: false`) when within the limit or when there
/// is nothing summarizable.
pub fn compact_messages(messages: Vec<Message>, config: &CompactionConfig) -> CompactionOutcome {
    match plan_compaction(&messages, config) {
        Some(plan) => {
            let summary = plan.extractive_summary();
            plan.apply(&summary)
        }
        None => {
            let tokens = estimate_messages_tokens(&messages);
            CompactionOutcome {
                messages,
                compacted: false,
                removed_count: 0,
                tokens_before: tokens,
                tokens_after: tokens,
            }
        }
    }
}

/// Recent non-system messages a manual compaction keeps verbatim
/// by default — less than the automatic path's 12, because the
/// user asked to shrink now, but enough that the live thread of
/// the conversation survives untouched.
pub const MANUAL_KEEP_RECENT: usize = 6;

/// Why a manual compaction did not replace anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManualCompactionSkip {
    /// Only system + kept-tail messages exist; there is no older
    /// history to summarize without eating the live tail.
    NothingToSummarize,
    /// A summary exists but would not shrink the estimated
    /// context (short messages, summary header overhead), so
    /// replacing history would lose detail for no gain.
    WouldNotShrink,
}

impl ManualCompactionSkip {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NothingToSummarize => "nothing_to_summarize",
            Self::WouldNotShrink => "would_not_shrink",
        }
    }
}

/// Result of [`compact_messages_manual`]: the outcome plus what a
/// preview/confirm surface needs to explain itself honestly.
#[derive(Debug, Clone, PartialEq)]
pub struct ManualCompaction {
    pub outcome: CompactionOutcome,
    /// `Some` exactly when `outcome.compacted` is false.
    pub skip: Option<ManualCompactionSkip>,
    /// Estimated tokens the compacted transcript *would* have —
    /// equal to `outcome.tokens_after` when compacted; on a
    /// would-not-shrink skip it is the candidate size that was
    /// refused, so a preview can show both numbers.
    pub candidate_tokens_after: usize,
    /// Messages the compacted transcript would have (system +
    /// summary + kept tail); the input length on a
    /// nothing-to-summarize skip.
    pub candidate_messages: usize,
    /// Recent messages kept verbatim (the tail can grow past
    /// `keep_recent` so it never starts with an orphan tool
    /// result; 0 on a nothing-to-summarize skip).
    pub kept_recent: usize,
}

/// Compact because the user asked, not because a threshold was
/// crossed: summarize every non-system message older than the
/// most recent `keep_recent` (0 summarizes all of them) with the
/// deterministic offline extractive summary — no provider call,
/// no cost, and the same input always previews and applies
/// identically. System messages stay verbatim, the kept tail
/// never starts with an orphan tool result, and nothing is
/// replaced when there is nothing older than the tail or when
/// the summary would not shrink the estimated context.
pub fn compact_messages_manual(messages: Vec<Message>, keep_recent: usize) -> ManualCompaction {
    let tokens_before = estimate_messages_tokens(&messages);
    // Budget the summary against the current size, not the
    // automatic path's 100k default: a manual compact of a small
    // transcript must not grow it, and the summary is capped at
    // roughly half the summarized history's estimated tokens
    // (chars ≈ 4×tokens) so compacting actually compacts instead
    // of re-printing the old messages as excerpts.
    let kept_estimate: usize = {
        let system: Vec<&Message> = messages.iter().filter(|m| m.role == Role::System).collect();
        let rest: Vec<&Message> = messages.iter().filter(|m| m.role != Role::System).collect();
        let tail_start = rest.len().saturating_sub(keep_recent);
        system
            .iter()
            .map(|m| estimate_message_tokens(m))
            .sum::<usize>()
            + rest[tail_start..]
                .iter()
                .map(|m| estimate_message_tokens(m))
                .sum::<usize>()
    };
    let old_tokens = tokens_before.saturating_sub(kept_estimate);
    let mut config = CompactionConfig::new(tokens_before).with_keep_recent(keep_recent);
    config.summary_max_chars = old_tokens.saturating_mul(2).clamp(400, 8_000);
    let Some(plan) = plan_compaction_inner(&messages, &config, true) else {
        return ManualCompaction {
            candidate_tokens_after: tokens_before,
            candidate_messages: messages.len(),
            kept_recent: 0,
            skip: Some(ManualCompactionSkip::NothingToSummarize),
            outcome: CompactionOutcome {
                messages,
                compacted: false,
                removed_count: 0,
                tokens_before,
                tokens_after: tokens_before,
            },
        };
    };
    let kept_recent = plan.recent.len();
    let summary = plan.extractive_summary();
    let candidate = plan.apply(&summary);
    if candidate.tokens_after >= tokens_before {
        return ManualCompaction {
            candidate_tokens_after: candidate.tokens_after,
            candidate_messages: candidate.messages.len(),
            kept_recent,
            skip: Some(ManualCompactionSkip::WouldNotShrink),
            outcome: CompactionOutcome {
                messages,
                compacted: false,
                removed_count: 0,
                tokens_before,
                tokens_after: tokens_before,
            },
        };
    }
    ManualCompaction {
        candidate_tokens_after: candidate.tokens_after,
        candidate_messages: candidate.messages.len(),
        kept_recent,
        skip: None,
        outcome: candidate,
    }
}

fn role_label(role: Role) -> &'static str {
    match role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool result",
    }
}

/// One message as `role: excerpt`, tool calls appended as
/// `[called name(args)]`. Content is whitespace-collapsed and capped.
fn render_message(message: &Message, max_chars: usize) -> String {
    let mut text = message
        .content
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for call in &message.tool_calls {
        let args = truncate_chars(&call.arguments.to_string(), 200);
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&format!("[called {}({args})]", call.name));
    }
    // Images are named, never dumped: base64 in a summary prompt
    // would be huge and useless to the summarizer.
    for image in &message.images {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&format!("[image attached: {}]", image.label()));
    }
    if text.is_empty() {
        text = "(empty)".to_string();
    }
    format!(
        "{}: {}",
        role_label(message.role),
        truncate_chars(&text, max_chars)
    )
}

fn extractive_summary(old: &[Message], max_chars: usize) -> String {
    let max_chars = max_chars.max(400);
    let header = format!(
        "Summary of {} earlier message(s), oldest first (excerpts):",
        old.len()
    );
    // Share the budget across messages (accounting for the "- role: "
    // prefix), so every message gets an excerpt when that fits.
    let per_message = if old.is_empty() {
        max_chars
    } else {
        (max_chars / old.len()).saturating_sub(16).clamp(40, 600)
    };
    let lines: Vec<String> = old
        .iter()
        .map(|m| format!("- {}", render_message(m, per_message)))
        .collect();
    let joined = format!("{header}\n{}", lines.join("\n"));
    if joined.chars().count() <= max_chars {
        return joined;
    }
    // Too many messages even for stub excerpts: keep the oldest and
    // newest lines that fit and note the omitted middle, rather than
    // truncating away the most recent context.
    let mut kept: Vec<&str> = Vec::new();
    let mut used = header.chars().count() + 40; // omission note
    let mut front = 0usize;
    let mut back = lines.len();
    while front < back {
        let candidate = if kept.len().is_multiple_of(2) {
            front += 1;
            &lines[front - 1]
        } else {
            back -= 1;
            &lines[back]
        };
        let cost = candidate.chars().count() + 1;
        if used + cost > max_chars {
            break;
        }
        used += cost;
        kept.push(candidate);
    }
    let omitted = lines.len() - kept.len();
    // `kept` interleaves front/back picks; restore chronological
    // order: first ceil(n/2) picks are the front, the rest the back.
    let front_count = kept.len().div_ceil(2);
    let mut ordered: Vec<&str> = kept[..front_count].to_vec();
    let mut tail: Vec<&str> = kept[front_count..].to_vec();
    tail.reverse();
    ordered.extend(tail);
    let mut out = header;
    for (i, line) in ordered.iter().enumerate() {
        if i == front_count && omitted > 0 {
            out.push_str(&format!("\n- …[{omitted} message(s) omitted]…"));
        }
        out.push('\n');
        out.push_str(line);
    }
    if omitted > 0 && front_count == ordered.len() {
        out.push_str(&format!("\n- …[{omitted} message(s) omitted]…"));
    }
    truncate_chars(&out, max_chars)
}

/// Truncate to at most `max_chars` characters (char-boundary safe),
/// appending a note when anything was cut.
fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let note = " …[truncated]";
    let keep = max_chars.saturating_sub(note.chars().count());
    let mut out: String = text.chars().take(keep).collect();
    out.push_str(note);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ToolCall;
    use serde_json::json;

    fn big(role: Role, marker: &str, chars: usize) -> Message {
        let mut content = marker.to_string();
        while content.len() < chars {
            content.push_str(" filler text here");
        }
        Message {
            id: None,
            role,
            content,
            tool_calls: vec![],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        }
    }

    fn transcript() -> Vec<Message> {
        let mut messages = vec![Message::system("You are helpful.")];
        for i in 0..10 {
            messages.push(big(Role::User, &format!("OLD-QUESTION-{i}"), 400));
            messages.push(big(Role::Assistant, &format!("OLD-ANSWER-{i}"), 400));
        }
        messages.push(Message::user("RECENT-QUESTION"));
        messages.push(Message::assistant("RECENT-ANSWER"));
        messages
    }

    #[test]
    fn token_estimate_is_monotonic_and_counts_tool_calls() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        let plain = Message::assistant("hello world");
        let mut with_call = plain.clone();
        with_call.tool_calls.push(ToolCall {
            id: "c1".into(),
            name: "bash".into(),
            arguments: json!({"command": "cargo test --workspace"}),
        });
        assert!(estimate_message_tokens(&with_call) > estimate_message_tokens(&plain));
    }

    #[test]
    fn under_limit_is_a_no_op() {
        let messages = transcript();
        let config = CompactionConfig::new(1_000_000);
        assert!(!config.needs_compaction(&messages));
        let outcome = compact_messages(messages.clone(), &config);
        assert!(!outcome.compacted);
        assert_eq!(outcome.removed_count, 0);
        assert_eq!(outcome.messages, messages);
        assert_eq!(outcome.tokens_before, outcome.tokens_after);
    }

    #[test]
    fn over_limit_keeps_system_and_recent_and_summarizes_old() {
        let messages = transcript();
        let config = CompactionConfig::new(600).with_keep_recent(2);
        assert!(config.needs_compaction(&messages));
        let outcome = compact_messages(messages, &config);
        assert!(outcome.compacted);
        assert_eq!(outcome.removed_count, 20);
        // system + summary + 2 recent
        assert_eq!(outcome.messages.len(), 4);
        assert_eq!(outcome.messages[0].role, Role::System);
        assert_eq!(outcome.messages[0].content, "You are helpful.");
        let summary = &outcome.messages[1];
        assert_eq!(summary.role, Role::User);
        assert!(
            summary.content.starts_with("[Context summary"),
            "{}",
            summary.content
        );
        assert!(
            summary.content.contains("OLD-QUESTION-0"),
            "{}",
            summary.content
        );
        assert!(
            summary.content.contains("OLD-ANSWER-9"),
            "{}",
            summary.content
        );
        assert_eq!(outcome.messages[2].content, "RECENT-QUESTION");
        assert_eq!(outcome.messages[3].content, "RECENT-ANSWER");
        assert!(outcome.tokens_after < outcome.tokens_before);
        assert!(
            outcome.tokens_after <= 600,
            "after={} should fit the limit",
            outcome.tokens_after
        );
    }

    #[test]
    fn nothing_summarizable_is_a_no_op_even_over_limit() {
        // Only system + recent: huge, but compacting would eat the tail.
        let messages = vec![
            Message::system("sys"),
            big(Role::User, "HUGE", 40_000),
            Message::assistant("ok"),
        ];
        let config = CompactionConfig::new(100).with_keep_recent(2);
        let outcome = compact_messages(messages.clone(), &config);
        assert!(!outcome.compacted);
        assert_eq!(outcome.messages, messages);
    }

    #[test]
    fn kept_tail_never_starts_with_orphan_tool_result() {
        let mut messages = vec![Message::system("sys")];
        for i in 0..6 {
            messages.push(big(Role::User, &format!("OLD-{i}"), 400));
        }
        // Assistant tool call + its result straddle the keep boundary:
        // keep_recent=2 would keep [tool result, final] only.
        messages.push(Message {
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
        });
        messages.push(Message::tool("call_1", "file contents here"));
        messages.push(Message::assistant("final answer"));
        let config = CompactionConfig::new(300).with_keep_recent(2);
        let outcome = compact_messages(messages, &config);
        assert!(outcome.compacted);
        // Tail extended to include the issuing assistant message.
        let tail = &outcome.messages[2..];
        assert_eq!(tail.len(), 3);
        assert_eq!(tail[0].role, Role::Assistant);
        assert_eq!(tail[0].tool_calls[0].id, "call_1");
        assert_eq!(tail[1].role, Role::Tool);
        assert_eq!(tail[1].tool_call_id.as_deref(), Some("call_1"));
    }

    #[test]
    fn provider_summary_is_used_and_trimmed_to_budget() {
        let messages = transcript();
        let config = CompactionConfig::new(600).with_keep_recent(2);
        let plan = plan_compaction(&messages, &config).unwrap();
        assert_eq!(plan.old.len(), 20);
        assert!(plan.render_old_for_summarizer().contains("OLD-QUESTION-0"));
        // An over-long provider summary gets trimmed to fit.
        let outcome = plan.apply(&"word ".repeat(5_000));
        assert!(outcome.compacted);
        assert!(outcome.messages[1].content.contains("[truncated]"));
        assert!(
            outcome.tokens_after <= 600,
            "after={}",
            outcome.tokens_after
        );
        // Empty provider summary falls back to the extractive one.
        let plan = plan_compaction(&transcript(), &config).unwrap();
        let outcome = plan.apply("   ");
        assert!(outcome.messages[1].content.contains("OLD-QUESTION-0"));
    }

    #[test]
    fn summary_can_be_recompacted_later() {
        let config = CompactionConfig::new(600).with_keep_recent(2);
        let once = compact_messages(transcript(), &config);
        assert!(once.compacted);
        // Grow again past the limit; the previous summary (a user
        // message) is part of `old` this time, not untouchable.
        let mut messages = once.messages;
        for i in 0..10 {
            messages.push(big(Role::User, &format!("MORE-{i}"), 400));
            messages.push(big(Role::Assistant, &format!("REPLY-{i}"), 400));
        }
        messages.push(Message::user("LATEST"));
        let twice = compact_messages(messages, &config);
        assert!(twice.compacted);
        assert_eq!(twice.messages[0].role, Role::System);
        assert_eq!(twice.messages.last().unwrap().content, "LATEST");
        assert_eq!(
            twice
                .messages
                .iter()
                .filter(|m| m.content.starts_with("[Context summary"))
                .count(),
            1,
            "summaries must not pile up"
        );
    }

    #[test]
    fn manual_compaction_ignores_the_token_threshold() {
        // Far under the automatic 100k threshold: automatic is a
        // no-op, manual still summarizes down to the kept tail.
        let messages = transcript();
        assert!(!compact_messages(messages.clone(), &CompactionConfig::default()).compacted);
        let manual = compact_messages_manual(messages, MANUAL_KEEP_RECENT);
        assert_eq!(manual.skip, None);
        assert!(manual.outcome.compacted);
        assert_eq!(manual.kept_recent, MANUAL_KEEP_RECENT);
        assert_eq!(manual.outcome.removed_count, 16);
        // system + summary + 6 recent
        assert_eq!(manual.candidate_messages, 8);
        assert_eq!(manual.outcome.messages.len(), 8);
        assert_eq!(manual.outcome.messages[0].content, "You are helpful.");
        assert!(manual.outcome.messages[1]
            .content
            .starts_with("[Context summary"));
        assert_eq!(manual.outcome.messages[7].content, "RECENT-ANSWER");
        assert!(manual.outcome.tokens_after < manual.outcome.tokens_before);
        // The summary budget makes it a real shrink, not excerpts
        // re-printing the old history at nearly the same size.
        assert!(
            manual.outcome.tokens_after * 4 <= manual.outcome.tokens_before * 3,
            "after={} before={}",
            manual.outcome.tokens_after,
            manual.outcome.tokens_before
        );
        assert_eq!(manual.candidate_tokens_after, manual.outcome.tokens_after);
    }

    #[test]
    fn manual_compaction_keep_zero_summarizes_everything_but_system() {
        let manual = compact_messages_manual(transcript(), 0);
        assert_eq!(manual.skip, None);
        assert_eq!(manual.kept_recent, 0);
        assert_eq!(manual.outcome.removed_count, 22);
        // system + summary only; no orphan-tail panic at split==len.
        assert_eq!(manual.outcome.messages.len(), 2);
    }

    #[test]
    fn manual_compaction_nothing_older_than_tail_is_a_skip() {
        let messages = vec![
            Message::system("sys"),
            big(Role::User, "ONLY", 4_000),
            Message::assistant("ok"),
        ];
        let manual = compact_messages_manual(messages.clone(), MANUAL_KEEP_RECENT);
        assert_eq!(manual.skip, Some(ManualCompactionSkip::NothingToSummarize));
        assert_eq!(manual.skip.unwrap().as_str(), "nothing_to_summarize");
        assert!(!manual.outcome.compacted);
        assert_eq!(manual.outcome.messages, messages);
        assert_eq!(manual.candidate_messages, 3);
    }

    #[test]
    fn manual_compaction_refuses_a_summary_that_would_not_shrink() {
        // Many tiny messages: the summary header alone outweighs
        // them, so history stays exactly as it was.
        let mut messages = vec![Message::system("sys")];
        for i in 0..10 {
            messages.push(Message::user(format!("q{i}")));
            messages.push(Message::assistant(format!("a{i}")));
        }
        let manual = compact_messages_manual(messages.clone(), 2);
        assert_eq!(manual.skip, Some(ManualCompactionSkip::WouldNotShrink));
        assert_eq!(manual.skip.unwrap().as_str(), "would_not_shrink");
        assert!(!manual.outcome.compacted);
        assert_eq!(manual.outcome.messages, messages);
        assert_eq!(manual.outcome.tokens_after, manual.outcome.tokens_before);
        assert!(manual.candidate_tokens_after >= manual.outcome.tokens_before);
        assert_eq!(manual.kept_recent, 2);
    }

    #[test]
    fn manual_compaction_tail_never_starts_with_orphan_tool_result() {
        let mut messages = vec![Message::system("sys")];
        for i in 0..6 {
            messages.push(big(Role::User, &format!("OLD-{i}"), 400));
        }
        messages.push(Message {
            id: None,
            role: Role::Assistant,
            content: String::new(),
            tool_calls: vec![ToolCall {
                id: "call_9".into(),
                name: "read_file".into(),
                arguments: json!({"path": "note.txt"}),
            }],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        });
        messages.push(Message::tool("call_9", "file contents here"));
        messages.push(Message::assistant("final answer"));
        let manual = compact_messages_manual(messages, 2);
        assert!(manual.outcome.compacted);
        // Tail extended past the requested 2 to keep call + result.
        assert_eq!(manual.kept_recent, 3);
        let tail = &manual.outcome.messages[2..];
        assert_eq!(tail[0].tool_calls[0].id, "call_9");
        assert_eq!(tail[1].tool_call_id.as_deref(), Some("call_9"));
    }

    #[test]
    fn config_from_context_window_leaves_headroom() {
        assert_eq!(
            CompactionConfig::for_context_window(128_000).max_tokens,
            102_400
        );
        assert_eq!(
            CompactionConfig::for_context_window(0).max_tokens,
            CompactionConfig::default().max_tokens
        );
    }

    #[test]
    fn settings_resolve_auto_prune_and_reserved() {
        // Round 233: absent settings keep the
        // pre-233 rule; auto:false disables the
        // automatic path; reserved is the buffer
        // below the window (or off the 100k
        // default when the window is unknown),
        // floored so it cannot compact every turn.
        let none = CompactionSettings::default();
        assert!(none.is_empty());
        assert_eq!(none.resolve(Some(128_000)).unwrap().max_tokens, 102_400);
        assert_eq!(none.resolve(None).unwrap().max_tokens, 100_000);
        assert!(!none.resolve(None).unwrap().prune);

        let off = CompactionSettings {
            auto: Some(false),
            ..Default::default()
        };
        assert!(off.resolve(Some(128_000)).is_none());

        let reserved = CompactionSettings {
            prune: Some(true),
            reserved: Some(20_000),
            ..Default::default()
        };
        let known = reserved.resolve(Some(128_000)).unwrap();
        assert_eq!(known.max_tokens, 108_000);
        assert!(known.prune);
        assert_eq!(reserved.resolve(None).unwrap().max_tokens, 80_000);
        assert_eq!(reserved.resolve(Some(0)).unwrap().max_tokens, 80_000);

        let huge = CompactionSettings {
            reserved: Some(2_000_000),
            ..Default::default()
        };
        assert_eq!(huge.resolve(Some(128_000)).unwrap().max_tokens, 1_000);
    }

    #[test]
    fn buffer_parse_percent_tokens_and_refusals() {
        // Round 263: `"1%"`..=`"99%"` with up to
        // two decimals, or a token count; the
        // display spelling round-trips.
        for (raw, want, shown) in [
            (
                serde_json::json!("15%"),
                CompactionBuffer::PercentBp(1500),
                "15%",
            ),
            (
                serde_json::json!("12.5%"),
                CompactionBuffer::PercentBp(1250),
                "12.5%",
            ),
            (
                serde_json::json!("12.55%"),
                CompactionBuffer::PercentBp(1255),
                "12.55%",
            ),
            (
                serde_json::json!(" 20% "),
                CompactionBuffer::PercentBp(2000),
                "20%",
            ),
            (
                serde_json::json!(20000),
                CompactionBuffer::Tokens(20_000),
                "20000",
            ),
            (serde_json::json!(0), CompactionBuffer::Tokens(0), "0"),
        ] {
            let parsed = parse_compaction_buffer(&raw).unwrap();
            assert_eq!(parsed, want, "{raw}");
            assert_eq!(parsed.display(), shown);
        }
        for raw in [
            serde_json::json!("0%"),
            serde_json::json!("100%"),
            serde_json::json!("12.555%"),
            serde_json::json!("15"),
            serde_json::json!("-5%"),
            serde_json::json!("sekrit%"),
            serde_json::json!(-1),
            serde_json::json!(2_000_001),
            serde_json::json!(true),
        ] {
            assert_eq!(parse_compaction_buffer(&raw), None, "{raw}");
        }
        // Serializes to the config spelling.
        assert_eq!(
            serde_json::to_string(&CompactionBuffer::PercentBp(1250)).unwrap(),
            "\"12.5%\""
        );
        assert_eq!(
            serde_json::to_string(&CompactionBuffer::Tokens(20_000)).unwrap(),
            "20000"
        );
    }

    #[test]
    fn settings_resolve_keep_tokens_and_buffer() {
        // Round 263: percent buffer is the share
        // kept free (20% of 128k compacts at
        // ~102k, OpenCode's own example); token
        // buffer at/over the window is ignored
        // for the default rule; unknown window
        // applies both to the 100k base; buffer
        // beats reserved; keep_tokens rides into
        // the resolved config.
        let percent = CompactionSettings {
            buffer: Some(CompactionBuffer::PercentBp(2000)),
            keep_tokens: Some(15_000),
            ..Default::default()
        };
        assert!(!percent.is_empty());
        let known = percent.resolve(Some(128_000)).unwrap();
        assert_eq!(known.max_tokens, 102_400);
        assert_eq!(known.keep_tokens, Some(15_000));
        assert_eq!(percent.resolve(None).unwrap().max_tokens, 80_000);

        let tokens = CompactionSettings {
            buffer: Some(CompactionBuffer::Tokens(20_000)),
            reserved: Some(1),
            ..Default::default()
        };
        assert_eq!(tokens.resolve(Some(128_000)).unwrap().max_tokens, 108_000);
        let over = CompactionSettings {
            buffer: Some(CompactionBuffer::Tokens(128_000)),
            ..Default::default()
        };
        assert_eq!(over.resolve(Some(128_000)).unwrap().max_tokens, 102_400);
        assert_eq!(over.resolve(None).unwrap().max_tokens, 100_000);
        let tight = CompactionSettings {
            buffer: Some(CompactionBuffer::PercentBp(9900)),
            ..Default::default()
        };
        assert_eq!(tight.resolve(Some(128_000)).unwrap().max_tokens, 1_280);
    }

    #[test]
    fn keep_tokens_tail_by_estimate_not_count() {
        // Round 263: the kept tail is roughly
        // keep_tokens of recent conversation,
        // however many messages that is; a tail
        // covering everything summarizes nothing;
        // keep 0 keeps none; the tail never
        // starts with an orphan tool result.
        let mut messages = vec![Message::system("sys")];
        for i in 0..10 {
            // ~104 estimated tokens each.
            messages.push(Message::user(format!("m{i} {}", "x".repeat(400))));
        }
        let config = CompactionConfig::new(500).with_keep_tokens(Some(250));
        let plan = plan_compaction(&messages, &config).unwrap();
        assert_eq!(plan.recent.len(), 3, "{:?}", plan.recent.len());
        assert_eq!(plan.old.len(), 7);
        // Same transcript, count-based tail of 12
        // would keep everything and do nothing.
        assert!(plan_compaction(&messages, &CompactionConfig::new(500)).is_none());
        let all = CompactionConfig::new(500).with_keep_tokens(Some(100_000));
        assert!(plan_compaction(&messages, &all).is_none());
        let none = CompactionConfig::new(500).with_keep_tokens(Some(0));
        let plan = plan_compaction(&messages, &none).unwrap();
        assert!(plan.recent.is_empty());
        assert_eq!(plan.old.len(), 10);

        // Orphan extension under a token tail:
        // budget reaches only the tool result +
        // final, so the issuing assistant joins.
        let mut messages = vec![Message::system("sys")];
        for i in 0..4 {
            messages.push(Message::user(format!("old {i} {}", "x".repeat(400))));
        }
        let mut with_call = Message::assistant("");
        with_call.tool_calls.push(ToolCall {
            id: "call_1".to_string(),
            name: "read".to_string(),
            arguments: serde_json::json!({}),
        });
        messages.push(with_call);
        messages.push(Message::tool("call_1", "y".repeat(400)));
        messages.push(Message::assistant("done"));
        let config = CompactionConfig::new(500).with_keep_tokens(Some(120));
        let plan = plan_compaction(&messages, &config).unwrap();
        assert_eq!(plan.recent[0].tool_calls[0].id, "call_1");
    }

    #[test]
    fn tail_turns_caps_kept_user_turns() {
        // Round 264: at most N recent user turns
        // stay verbatim, on top of the token/count
        // tail (both caps, keeps-less wins); the
        // cap alone can make older turns
        // summarizable even when the count tail
        // covers everything; 0 keeps none; a prior
        // summary is not a user turn; prune
        // protects only the capped tail.
        let mut messages = vec![Message::system("sys")];
        for i in 0..5 {
            messages.push(Message::user(format!("q{i} {}", "x".repeat(400))));
            messages.push(Message::assistant(format!("a{i}")));
        }
        // Count tail (12) covers all 10 messages;
        // tail_turns 2 keeps q3..a4 only.
        let config = CompactionConfig::new(500).with_tail_turns(Some(2));
        let plan = plan_compaction(&messages, &config).unwrap();
        assert_eq!(plan.recent.len(), 4);
        assert!(plan.recent[0].content.starts_with("q3"));
        assert_eq!(plan.old.len(), 6);
        // Token tail smaller than the turn cap:
        // token cap wins (keeps less).
        let config = CompactionConfig::new(500)
            .with_keep_tokens(Some(1))
            .with_tail_turns(Some(4));
        let plan = plan_compaction(&messages, &config).unwrap();
        assert_eq!(plan.recent.len(), 1);
        // Turn cap smaller than a huge token tail.
        let config = CompactionConfig::new(500)
            .with_keep_tokens(Some(100_000))
            .with_tail_turns(Some(1));
        let plan = plan_compaction(&messages, &config).unwrap();
        assert_eq!(plan.recent.len(), 2);
        assert!(plan.recent[0].content.starts_with("q4"));
        // Cap at/above the turn count: no cap,
        // count tail still covers everything.
        let config = CompactionConfig::new(500).with_tail_turns(Some(5));
        assert!(plan_compaction(&messages, &config).is_none());
        // 0 keeps no turn verbatim.
        let config = CompactionConfig::new(500).with_tail_turns(Some(0));
        let plan = plan_compaction(&messages, &config).unwrap();
        assert!(plan.recent.is_empty());
        assert_eq!(plan.old.len(), 10);
        // A prior summary does not consume a turn:
        // summary + q0..q4, cap 1 keeps q4's turn,
        // summary is summarized again with the old.
        let mut with_summary = vec![
            Message::system("sys"),
            Message::user(format!("{SUMMARY_HEADER}\n\nearlier")),
        ];
        with_summary.extend(messages.iter().skip(1).cloned());
        let config = CompactionConfig::new(500).with_tail_turns(Some(1));
        let plan = plan_compaction(&with_summary, &config).unwrap();
        assert!(plan.recent[0].content.starts_with("q4"));
        assert!(plan.old[0].content.starts_with(SUMMARY_HEADER));
        // Settings resolve rides tail_turns along.
        let settings = CompactionSettings {
            tail_turns: Some(3),
            ..Default::default()
        };
        assert!(!settings.is_empty());
        assert_eq!(settings.resolve(Some(128_000)).unwrap().tail_turns, Some(3));
        // Prune protects only the capped tail: the
        // recent-but-capped-out tool output prunes.
        let mut messages = vec![Message::system("sys")];
        for i in 0..3 {
            messages.push(Message::user(format!("q{i}")));
            messages.push(Message::tool(
                format!("call_{i}"),
                format!("OUT-{i} {}", "x".repeat(4_000)),
            ));
        }
        let config = CompactionConfig::new(1_500)
            .with_tail_turns(Some(1))
            .with_prune(true);
        let outcome = prune_old_tool_outputs(&messages, &config);
        assert!(outcome.messages[4]
            .content
            .starts_with(PRUNED_TOOL_OUTPUT_PREFIX));
        assert!(outcome.messages[6].content.starts_with("OUT-2"));
    }

    #[test]
    fn prune_respects_keep_tokens_tail() {
        // Round 263: prune protects the token
        // tail, not the count tail — a recent
        // large tool output inside the budget
        // stays, older ones prune.
        let mut messages = vec![Message::system("sys")];
        for i in 0..3 {
            messages.push(Message::user(format!("q{i}")));
            messages.push(Message::tool(
                format!("call_{i}"),
                format!("OLD-{i} {}", "x".repeat(4_000)),
            ));
        }
        messages.push(Message::user("recent"));
        messages.push(Message::tool("call_recent", "y".repeat(4_000)));
        // ~1,010 tokens for the recent output +
        // question; budget 1,200 protects both.
        let config = CompactionConfig::new(1_500)
            .with_keep_tokens(Some(1_200))
            .with_prune(true);
        let outcome = prune_old_tool_outputs(&messages, &config);
        assert!(outcome.pruned_count >= 1, "{outcome:?}");
        assert!(outcome.messages[outcome.messages.len() - 1]
            .content
            .starts_with("yyyy"));
        assert!(outcome.messages[2]
            .content
            .starts_with(PRUNED_TOOL_OUTPUT_PREFIX));
    }

    #[test]
    fn prune_replaces_old_tool_outputs_only_until_it_fits() {
        // Round 233: oldest large tool outputs
        // outside the kept tail become labelled
        // placeholders (ids survive, user text
        // untouched); the recent tool output and
        // small outputs stay; prune off / under
        // the limit changes nothing.
        let mut messages = vec![Message::system("sys")];
        for i in 0..4 {
            messages.push(Message::user(format!("question {i}")));
            messages.push(Message::tool(
                format!("call_{i}"),
                format!("TOOL-OUTPUT-{i} {}", "x".repeat(4_000)),
            ));
        }
        messages.push(Message::user("recent question"));
        messages.push(Message::tool("call_recent", "y".repeat(4_000)));
        messages.push(Message::assistant("recent answer"));
        let config = CompactionConfig::new(2_500)
            .with_keep_recent(3)
            .with_prune(true);
        let outcome = prune_old_tool_outputs(&messages, &config);
        assert!(outcome.pruned_count >= 1, "{outcome:?}");
        assert!(outcome.tokens_after <= 2_500, "{outcome:?}");
        assert!(outcome.tokens_after < outcome.tokens_before);
        let first_tool = &outcome.messages[2];
        assert!(
            first_tool.content.starts_with(PRUNED_TOOL_OUTPUT_PREFIX),
            "{}",
            first_tool.content
        );
        assert!(first_tool.content.contains("chars removed"));
        assert_eq!(first_tool.tool_call_id.as_deref(), Some("call_0"));
        assert_eq!(outcome.messages[1].content, "question 0");
        // Recent tail untouched, placeholder never
        // re-pruned, off/under-limit is a no-op.
        assert_eq!(outcome.messages.len(), messages.len());
        assert!(outcome.messages[outcome.messages.len() - 2]
            .content
            .starts_with("yyyy"));
        let again = prune_old_tool_outputs(&outcome.messages, &config);
        assert_eq!(again.pruned_count, 0);
        let off =
            prune_old_tool_outputs(&messages, &CompactionConfig::new(2_500).with_keep_recent(3));
        assert_eq!(off.pruned_count, 0);
        assert_eq!(off.messages, messages);
    }
}
