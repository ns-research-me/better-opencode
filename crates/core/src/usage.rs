//! Token usage + cost accounting.
//!
//! Every provider step that reports usage (`stream_options.
//! include_usage`, see [`crate::provider::Usage`]) is recorded
//! against its session in SQLite ([`crate::sessions`]) with the
//! preset/model that produced it. This module is the pure half:
//! pricing resolution and aggregation for the usage panel and
//! `boc usage`.
//!
//! Cost honesty rules — a cost is only ever *estimated from known
//! pricing*, never invented:
//!
//! 1. A model the catalog marks free (static free presets,
//!    `:free` ids, zero OpenRouter pricing) costs $0.
//! 2. Pricing the provider itself reports in `GET /models`
//!    (OpenRouter's `pricing.prompt`/`pricing.completion`, parsed
//!    into [`crate::types::ModelInfo`]) is used as-is.
//! 3. A user override in `config.json` (`model_pricing`, keyed
//!    `"<preset>::<model>"` or `"<preset>/<model>"`, USD per
//!    million tokens) wins over both — the user may know a
//!    negotiated rate the catalog does not.
//! 4. Anything else is **unknown pricing**: tokens are counted,
//!    cost is reported as unknown for those calls, and totals
//!    say how many calls they exclude. Free lanes (Inferway /
//!    UncensoredLabs presets) therefore show real $0, and a Zen
//!    model with no published per-token price shows tokens with
//!    "pricing unknown" instead of a made-up dollar figure.
//!
//! Providers that never send a usage chunk record nothing; the
//! panel says usage is provider-reported, so an empty panel can
//! mean "no calls yet" or "this endpoint does not report usage".
//!
//! Round 272: records carry a `kind` — `turn` for primary agent
//! steps, `subagent` for delegated child steps (round 273;
//! children run on the turn provider/model, so that attribution
//! is the actual one, recorded against the parent session so a
//! turn's cost includes its delegations), and `title` / `compaction` /
//! `summary` for the hidden system agents' plain calls, which
//! previously billed tokens nobody recorded (non-streaming
//! replies dropped their `usage` object). Job calls record
//! against the session they served, attributed to the provider/
//! model that actually ran them, priced by the same honesty
//! rules above; a provider that reports no usage still records
//! nothing, and rows written before the kind column read back
//! as `turn`.
//!
//! Round 275 accounting rule for child steps: the parent
//! session stays the accounting owner (`session_id`, kind
//! `subagent`) and the record additionally names the child
//! session that ran it (`child_session_id`) when that child
//! was stored. Library/all, by-model, by-kind and recent
//! totals count the record exactly once; the parent scope
//! includes it (a turn's cost includes its delegations, as
//! before); the child scope shows the attributed subset, so
//! parent and child scopes overlap by design and must never
//! be added together. Records written before round 275 (or
//! for a run whose child session was not stored) have no
//! attribution and stay parent-only — which child ran them
//! is not guessed after the fact.
//!
//! Round 287: the cache/reasoning split is recorded
//! beside the totals when the provider reports it
//! (`cached_tokens` / `cache_write_tokens` inside
//! `prompt_tokens`, `reasoning_tokens` inside
//! `completion_tokens` — see
//! [`crate::provider::Usage`]). Not reported stays
//! `None` per record and is counted, never read as
//! 0, so a sum names how many calls it covers.
//! Rows written before round 287 have no split and
//! none is reconstructed. Cost is unchanged: no
//! cache price is known here (the fetched catalog
//! is never billed from), so the estimate still
//! prices every prompt token at the input rate —
//! an upper bound on a cache hit, stated wherever
//! the split shows — and reasoning needs no second
//! price because it already sits inside completion.
//!
//! Round 286: tool outcomes are counted beside usage
//! (`tool_events`, behind `boc stats --tools` and the
//! desktop slice's tool table). Only the tool name and
//! ok/error are recorded — never arguments, outputs,
//! paths or error text — and a model-invented name
//! outside the built-in/MCP label shape is counted
//! under a sentinel, not stored verbatim
//! ([`recorded_tool_name`]). Outcomes before round 286
//! were not recorded and are not reconstructed from
//! transcripts (compaction/forks/rewrites would make
//! such counts fiction), so the table starts empty and
//! says so.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::provider::Usage;
use crate::types::ModelCostTier;

/// USD per million input/output tokens for one model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelPricing {
    pub input_per_million: f64,
    pub output_per_million: f64,
    /// Round 315: configured cache-read price
    /// (OpenCode `cost.cache_read`), USD per
    /// million tokens. Absent = cache tokens
    /// price at the input rate (the standing
    /// upper bound, stated on surfaces).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_per_million: Option<f64>,
    /// Round 315: configured cache-write price
    /// (OpenCode `cost.cache_write`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_per_million: Option<f64>,
    /// Round 316: context-tiered bands; the
    /// highest band whose threshold is below
    /// the prompt token count prices the whole
    /// request. Empty = flat pricing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cost_tiers: Vec<ModelCostTier>,
}

impl ModelPricing {
    pub fn free() -> Self {
        Self {
            input_per_million: 0.0,
            output_per_million: 0.0,
            cache_read_per_million: None,
            cache_write_per_million: None,
            cost_tiers: Vec::new(),
        }
    }

    pub fn is_free(&self) -> bool {
        self.input_per_million == 0.0
            && self.output_per_million == 0.0
            && self.cost_tiers.iter().all(|tier| {
                tier.input_price_per_million == 0.0
                    && tier.output_price_per_million == 0.0
                    && tier.cache_read_price_per_million.is_none_or(|v| v == 0.0)
                    && tier.cache_write_price_per_million.is_none_or(|v| v == 0.0)
            })
    }

    fn is_valid(&self) -> bool {
        let price_ok = |v: f64| v.is_finite() && v >= 0.0;
        price_ok(self.input_per_million)
            && price_ok(self.output_per_million)
            && self.cache_read_per_million.is_none_or(price_ok)
            && self.cache_write_per_million.is_none_or(price_ok)
            && self.cost_tiers.len() <= crate::provider::MAX_MODEL_COST_TIERS
            && self.cost_tiers.iter().all(|tier| {
                tier.context_over_tokens > 0
                    && tier.context_over_tokens <= crate::provider::MAX_MODEL_CONTEXT_TOKENS
                    && price_ok(tier.input_price_per_million)
                    && price_ok(tier.output_price_per_million)
                    && tier.cache_read_price_per_million.is_none_or(price_ok)
                    && tier.cache_write_price_per_million.is_none_or(price_ok)
            })
    }

    /// Estimated USD cost of one usage report. `None` when the
    /// report lacks the token counts a price needs (a total-only
    /// report cannot be split into input/output rates).
    pub fn cost_usd(&self, usage: &Usage) -> Option<f64> {
        if self.is_free() {
            return Some(0.0);
        }
        let prompt = usage.prompt_tokens?;
        let completion = usage.completion_tokens?;
        // Round 316: the highest context band
        // whose threshold the prompt exceeds
        // prices the whole request; its cache
        // rates, when declared, replace the base
        // cache rates, and an undeclared cache
        // rate keeps the base cache/input rule
        // with the band's input rate.
        let band = self
            .cost_tiers
            .iter()
            .filter(|tier| prompt > tier.context_over_tokens)
            .max_by_key(|tier| tier.context_over_tokens);
        let input_rate = band.map_or(self.input_per_million, |t| t.input_price_per_million);
        let output_rate = band.map_or(self.output_per_million, |t| t.output_price_per_million);
        let band_cache_read = band.and_then(|t| t.cache_read_price_per_million);
        let band_cache_write = band.and_then(|t| t.cache_write_price_per_million);
        // Round 315: when the provider reported the
        // cache split and a cache price is
        // configured, cached tokens price at the
        // cache rate and the rest at the input
        // rate. No split reported (or no cache
        // price) keeps the standing rule: every
        // prompt token at the input rate, an upper
        // bound on a cache hit.
        let cached = usage.cached_tokens.unwrap_or(0).min(prompt);
        let cache_write = usage
            .cache_write_tokens
            .unwrap_or(0)
            .min(prompt.saturating_sub(cached));
        let uncached = prompt - cached - cache_write;
        let read_rate = band_cache_read
            .or(self.cache_read_per_million)
            .unwrap_or(input_rate);
        let write_rate = band_cache_write
            .or(self.cache_write_per_million)
            .unwrap_or(input_rate);
        Some(
            uncached as f64 * input_rate / 1_000_000.0
                + cached as f64 * read_rate / 1_000_000.0
                + cache_write as f64 * write_rate / 1_000_000.0
                + completion as f64 * output_rate / 1_000_000.0,
        )
    }
}

/// The usage-record kinds (rounds 272/273): primary
/// steps, subagent-child steps, and the three hidden
/// system agents' jobs.
pub const USAGE_KINDS: [&str; 5] = ["turn", "subagent", "title", "compaction", "summary"];

/// Whether `kind` is a recordable usage kind.
/// Anything else is refused at record time rather
/// than stored as a label no surface understands.
pub fn valid_usage_kind(kind: &str) -> bool {
    USAGE_KINDS.contains(&kind)
}

fn default_usage_kind() -> String {
    "turn".to_string()
}

/// One recorded provider step's usage (persisted in SQLite).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageRecord {
    pub id: i64,
    pub session_id: String,
    /// `turn` / `subagent` / `title` / `compaction` / `summary`
    /// (round 272; older rows and payloads without
    /// the field read as `turn`).
    #[serde(default = "default_usage_kind")]
    pub kind: String,
    /// Round 275: the subagent child session that ran
    /// this step, when it was stored. Attribution only:
    /// `session_id` (the parent) remains the accounting
    /// owner, so library totals count the record once
    /// while the child scope can show its subset.
    /// `None` for non-child records, pre-275 rows and
    /// child runs that were not stored. Older payloads
    /// without the field read as `None`.
    #[serde(default)]
    pub child_session_id: Option<String>,
    /// Provider preset id (`inferway`, `opencode-zen`, …).
    pub preset: String,
    pub model: String,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    /// Round 287 split, as reported (subsets of
    /// prompt/completion). `None` = the provider did
    /// not report it, or the row predates recording;
    /// older payloads without the fields read `None`.
    #[serde(default)]
    pub cached_tokens: Option<u64>,
    #[serde(default)]
    pub cache_write_tokens: Option<u64>,
    #[serde(default)]
    pub reasoning_tokens: Option<u64>,
    /// Estimated USD at record time, when pricing was known.
    /// Stored (not recomputed) so a later pricing change does
    /// not rewrite history; `None` = pricing was unknown.
    pub cost_usd: Option<f64>,
    /// Unix epoch milliseconds.
    pub created_at: i64,
}

impl UsageRecord {
    pub fn usage(&self) -> Usage {
        Usage {
            prompt_tokens: self.prompt_tokens,
            completion_tokens: self.completion_tokens,
            total_tokens: self.total_tokens,
            cached_tokens: self.cached_tokens,
            cache_write_tokens: self.cache_write_tokens,
            reasoning_tokens: self.reasoning_tokens,
        }
    }

    /// Total tokens, deriving from prompt+completion when the
    /// provider omitted the total.
    pub fn effective_total(&self) -> u64 {
        self.total_tokens.unwrap_or_else(|| {
            self.prompt_tokens.unwrap_or(0) + self.completion_tokens.unwrap_or(0)
        })
    }
}

/// Aggregated usage for a scope (one session, all sessions, or
/// one model). `cost_usd` sums only calls with known pricing;
/// `unknown_cost_calls` says how many calls that excludes, so a
/// total is never silently partial.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageTotals {
    pub calls: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// Round 287 split sums over the calls that
    /// reported each field; the `*_reported_calls`
    /// counts say how many calls each sum covers, so
    /// an unreported split never reads as a real 0.
    /// Older payloads without them read 0.
    #[serde(default)]
    pub cached_tokens: u64,
    #[serde(default)]
    pub cache_write_tokens: u64,
    #[serde(default)]
    pub reasoning_tokens: u64,
    #[serde(default)]
    pub cache_read_reported_calls: u64,
    #[serde(default)]
    pub cache_write_reported_calls: u64,
    #[serde(default)]
    pub reasoning_reported_calls: u64,
    /// Prompt tokens of just the calls that reported
    /// cache read — the honest denominator for the
    /// cached share (mixing in non-reporting calls'
    /// prompt tokens would understate it).
    #[serde(default)]
    pub cache_read_reported_prompt_tokens: u64,
    pub cost_usd: f64,
    pub unknown_cost_calls: u64,
}

impl UsageTotals {
    pub fn add(&mut self, record: &UsageRecord) {
        self.calls += 1;
        self.prompt_tokens += record.prompt_tokens.unwrap_or(0);
        self.completion_tokens += record.completion_tokens.unwrap_or(0);
        self.total_tokens += record.effective_total();
        if let Some(cached) = record.cached_tokens {
            self.cached_tokens += cached;
            self.cache_read_reported_calls += 1;
            self.cache_read_reported_prompt_tokens += record.prompt_tokens.unwrap_or(0);
        }
        if let Some(written) = record.cache_write_tokens {
            self.cache_write_tokens += written;
            self.cache_write_reported_calls += 1;
        }
        if let Some(reasoning) = record.reasoning_tokens {
            self.reasoning_tokens += reasoning;
            self.reasoning_reported_calls += 1;
        }
        match record.cost_usd {
            Some(cost) => self.cost_usd += cost,
            None => self.unknown_cost_calls += 1,
        }
    }
}

impl UsageTotals {
    /// Cached share of prompt tokens, over only the
    /// calls that reported cache read (round 287).
    /// `None` when no call reported it or those calls
    /// reported no prompt tokens — never a made-up 0%.
    pub fn cached_input_share(&self) -> Option<f64> {
        if self.cache_read_reported_calls == 0 || self.cache_read_reported_prompt_tokens == 0 {
            return None;
        }
        Some(self.cached_tokens as f64 / self.cache_read_reported_prompt_tokens as f64)
    }
}

/// Per-model row for the usage panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelUsage {
    pub preset: String,
    pub model: String,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// Per-kind row (round 272): how much of the total
/// is turn steps vs each system-agent job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KindUsage {
    pub kind: String,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

/// The whole usage-panel payload: all-time totals, the current
/// session's totals (when asked), per-model breakdown, and the
/// most recent calls.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageSummary {
    pub all: UsageTotals,
    pub session: Option<UsageTotals>,
    pub by_model: Vec<ModelUsage>,
    /// Round 272: per-kind breakdown, in
    /// [`USAGE_KINDS`] order, kinds with no calls
    /// omitted. Older payloads without it read empty.
    #[serde(default)]
    pub by_kind: Vec<KindUsage>,
    pub recent: Vec<UsageRecord>,
}

/// Aggregate records (any order) into a summary. `session_id`
/// scopes the `session` totals; `recent_limit` caps the recent
/// list (newest first).
pub fn summarize(
    records: &[UsageRecord],
    session_id: Option<&str>,
    recent_limit: usize,
) -> UsageSummary {
    let mut summary = UsageSummary {
        session: session_id.map(|_| UsageTotals::default()),
        ..Default::default()
    };
    let mut by_model: BTreeMap<(String, String), UsageTotals> = BTreeMap::new();
    let mut by_kind: BTreeMap<String, UsageTotals> = BTreeMap::new();
    for record in records {
        by_kind.entry(record.kind.clone()).or_default().add(record);
        summary.all.add(record);
        if let (Some(want), Some(totals)) = (session_id, summary.session.as_mut()) {
            // Round 275: a child scope shows the
            // records attributed to it (owned by its
            // parent); a parent scope shows its own,
            // child steps included. One `add` either
            // way, so a record matching both fields
            // still counts once in the scope — and
            // `all` above counts it once regardless.
            if record.session_id == want || record.child_session_id.as_deref() == Some(want) {
                totals.add(record);
            }
        }
        by_model
            .entry((record.preset.clone(), record.model.clone()))
            .or_default()
            .add(record);
    }
    summary.by_model = by_model
        .into_iter()
        .map(|((preset, model), totals)| ModelUsage {
            preset,
            model,
            totals,
        })
        .collect();
    summary
        .by_model
        .sort_by_key(|row| std::cmp::Reverse(row.totals.total_tokens));
    summary.by_kind = USAGE_KINDS
        .iter()
        .filter_map(|kind| {
            by_kind.remove(*kind).map(|totals| KindUsage {
                kind: kind.to_string(),
                totals,
            })
        })
        .collect();
    let mut recent: Vec<UsageRecord> = records.to_vec();
    recent.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
    recent.truncate(recent_limit);
    summary.recent = recent;
    summary
}

/// Milliseconds in one UTC day; stats windows are UTC
/// calendar days (round 284), because this app carries no
/// timezone database and a stated UTC boundary beats a
/// guessed local one.
pub const DAY_MS: i64 = 86_400_000;

/// Start of an OpenCode-style `--days <n>` stats window
/// (round 284): UTC midnight at the start of today for
/// `n` 0 or 1 ("today"), and `n - 1` UTC days before
/// that for larger `n`, so `--days 7` covers today plus
/// the previous six UTC days. The caller pairs this
/// with `now` as the inclusive end, so a future-dated
/// record (clock skew) is outside a days window rather
/// than counted as recent spend.
pub fn stats_window_start_ms(now_ms: i64, days: u32) -> i64 {
    let today_start = now_ms.div_euclid(DAY_MS).saturating_mul(DAY_MS);
    let back = i64::from(days.saturating_sub(1)).saturating_mul(DAY_MS);
    today_start.saturating_sub(back)
}

/// Inclusive `[start_ms, end_ms]` for an OpenCode-style
/// `--year <YYYY>` stats window (round 288): the whole
/// UTC calendar year, 1 Jan 00:00 UTC to 31 Dec
/// 23:59:59.999 UTC. UTC, like `--days` — no timezone
/// database here, and the label says so. Unlike a days
/// window (which ends at `now`), a year window is the
/// calendar slice asked for, so a future-dated record
/// inside that year counts in it; the current year is
/// therefore "so far" only as far as records exist.
/// The caller bounds `year` (1970..=9999 at the CLI /
/// desktop validation); the window math is exact for
/// leap years via `crate::time::year_start_ms_utc`.
pub fn stats_year_window_ms(year: u32) -> (i64, i64) {
    let start = crate::time::year_start_ms_utc(i64::from(year));
    let end = crate::time::year_start_ms_utc(i64::from(year) + 1) - 1;
    (start, end)
}

/// Year range accepted for a stats year window
/// (round 288): four-digit years from the epoch year.
/// Records cannot predate the epoch here (`now_ms`
/// floors at 0), and a future year is an honest empty
/// scope, not an error.
pub const STATS_YEAR_MIN: u32 = 1970;
pub const STATS_YEAR_MAX: u32 = 9999;

/// Windowed/project-scoped usage statistics (round 284,
/// behind `boc stats`): the same recorded calls
/// [`summarize`] aggregates, sliced by an inclusive
/// `created_at` window and/or a set of owning session
/// ids (the project filter resolves sessions to ids in
/// `sessions.rs`; a child step's owner is its parent,
/// so it counts once under the parent's project).
/// `sessions` counts distinct owning sessions with a
/// record in scope; `active_days` counts distinct UTC
/// days with a record. Cost honesty is unchanged:
/// `totals.cost_usd` sums only priced calls and
/// `unknown_cost_calls` names the rest.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageStats {
    pub totals: UsageTotals,
    pub sessions: u64,
    pub active_days: u64,
    pub by_model: Vec<ModelUsage>,
    #[serde(default)]
    pub by_kind: Vec<KindUsage>,
    /// Round 286: per-tool outcome counts in the
    /// same slice (filled by the session store from
    /// `tool_events`; [`summarize_stats`] over usage
    /// records alone leaves it empty — tool outcomes
    /// are recorded separately, below). Older
    /// payloads without the field read as no tool
    /// rows, never as an error.
    #[serde(default)]
    pub by_tool: Vec<ToolUsage>,
}

/// One recorded tool outcome (round 286, behind
/// `boc stats --tools` — OpenCode's stats flag is
/// "number of tools to show", a per-tool usage
/// breakdown). Privacy shape, deliberately minimal:
/// the tool's name and whether it errored, owned by
/// the session it ran in (a subagent child's tools
/// are owned by the parent and attributed to the
/// stored child, exactly like usage records).
/// Arguments, outputs, file paths and error text
/// are never recorded here — the transcript already
/// holds what the user chose to save; this table
/// only counts. Errors include permission denials
/// and plan-mode refusals (the agent loop reports
/// those as error tool results), so the error count
/// is "did not run clean", stated on every surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolOutcomeRecord {
    pub id: i64,
    /// Owning session (the parent, for a child's
    /// tools).
    pub session_id: String,
    /// Stored child session that ran the tool, when
    /// known (round 275 attribution shape).
    #[serde(default)]
    pub child_session_id: Option<String>,
    pub tool: String,
    pub is_error: bool,
    pub created_at: i64,
}

/// Per-tool outcome counts in a stats slice.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolUsage {
    pub tool: String,
    pub calls: u64,
    pub ok: u64,
    pub errors: u64,
}

impl ToolUsage {
    /// Errors as a share of calls, 0.0 when the
    /// tool never ran (a row only exists when it
    /// did, so this is just the empty guard).
    pub fn error_rate(&self) -> f64 {
        if self.calls == 0 {
            0.0
        } else {
            self.errors as f64 / self.calls as f64
        }
    }
}

/// Stored name for a tool call whose name is not
/// usable as a label (round 286). Built-in tools
/// are snake_case and MCP names are sanitized to
/// `[A-Za-z0-9_-]` (`mcp__<server>__<tool>`), so a
/// name outside that shape is model-invented text
/// — it is counted under this sentinel, never
/// stored verbatim, so arbitrary model text (which
/// could carry anything) cannot land in the stats
/// table. The parentheses cannot collide with a
/// usable name.
pub const UNUSABLE_TOOL_NAME: &str = "(unusable tool name)";

/// The name a tool outcome is recorded under:
/// `name` itself when it is a usable label
/// (1..=128 chars of `[A-Za-z0-9_-]`), else
/// [`UNUSABLE_TOOL_NAME`].
pub fn recorded_tool_name(name: &str) -> &str {
    let usable = !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if usable {
        name
    } else {
        UNUSABLE_TOOL_NAME
    }
}

/// Aggregate tool outcomes into per-tool rows for
/// the same slice [`summarize_stats`] computes
/// (inclusive window, owning-session set; a
/// child's tools count once under the parent
/// owner). Rows sort by calls descending, then
/// errors descending, then tool name, so equal
/// rows never reorder between runs.
pub fn summarize_tool_stats(
    records: &[ToolOutcomeRecord],
    owner_session_ids: Option<&BTreeSet<String>>,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
) -> Vec<ToolUsage> {
    let mut by_tool: BTreeMap<String, ToolUsage> = BTreeMap::new();
    for record in records {
        if start_ms.is_some_and(|start| record.created_at < start)
            || end_ms.is_some_and(|end| record.created_at > end)
            || owner_session_ids.is_some_and(|owners| !owners.contains(&record.session_id))
        {
            continue;
        }
        let row = by_tool
            .entry(record.tool.clone())
            .or_insert_with(|| ToolUsage {
                tool: record.tool.clone(),
                ..ToolUsage::default()
            });
        row.calls += 1;
        if record.is_error {
            row.errors += 1;
        } else {
            row.ok += 1;
        }
    }
    let mut rows: Vec<ToolUsage> = by_tool.into_values().collect();
    rows.sort_by(|a, b| {
        b.calls
            .cmp(&a.calls)
            .then_with(|| b.errors.cmp(&a.errors))
            .then_with(|| a.tool.cmp(&b.tool))
    });
    rows
}

/// Aggregate `records` into [`UsageStats`], keeping
/// only records inside the inclusive
/// `[start_ms, end_ms]` window (either bound `None` =
/// open) and, when `owner_session_ids` is given, only
/// records owned by one of those sessions. Per-model
/// rows sort by total tokens descending, then
/// preset/model, so equal rows never reorder between
/// runs.
pub fn summarize_stats(
    records: &[UsageRecord],
    owner_session_ids: Option<&BTreeSet<String>>,
    start_ms: Option<i64>,
    end_ms: Option<i64>,
) -> UsageStats {
    let mut stats = UsageStats::default();
    let mut sessions: BTreeSet<&str> = BTreeSet::new();
    let mut days: BTreeSet<i64> = BTreeSet::new();
    let mut by_model: BTreeMap<(String, String), UsageTotals> = BTreeMap::new();
    let mut by_kind: BTreeMap<String, UsageTotals> = BTreeMap::new();
    for record in records {
        if start_ms.is_some_and(|start| record.created_at < start)
            || end_ms.is_some_and(|end| record.created_at > end)
            || owner_session_ids.is_some_and(|owners| !owners.contains(&record.session_id))
        {
            continue;
        }
        stats.totals.add(record);
        sessions.insert(record.session_id.as_str());
        days.insert(record.created_at.div_euclid(DAY_MS));
        by_model
            .entry((record.preset.clone(), record.model.clone()))
            .or_default()
            .add(record);
        by_kind.entry(record.kind.clone()).or_default().add(record);
    }
    stats.sessions = sessions.len() as u64;
    stats.active_days = days.len() as u64;
    stats.by_model = by_model
        .into_iter()
        .map(|((preset, model), totals)| ModelUsage {
            preset,
            model,
            totals,
        })
        .collect();
    stats.by_model.sort_by(|a, b| {
        b.totals
            .total_tokens
            .cmp(&a.totals.total_tokens)
            .then_with(|| a.preset.cmp(&b.preset))
            .then_with(|| a.model.cmp(&b.model))
    });
    stats.by_kind = USAGE_KINDS
        .iter()
        .filter_map(|kind| {
            by_kind.remove(*kind).map(|totals| KindUsage {
                kind: kind.to_string(),
                totals,
            })
        })
        .collect();
    stats
}

/// Desktop stats-slice report (round 285): the
/// [`UsageStats`] a `boc stats` slice computes, plus
/// the window it was sliced by, so the panel can label
/// exactly what it shows. `project_scoped` is a flag,
/// not the path — the UI already knows the folder it
/// asked about, and a path need not cross back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageStatsReport {
    /// `None` = all time (stated, never a silent
    /// year-to-date); `Some(0|1)` = today UTC.
    pub days: Option<u32>,
    /// Round 288: `Some(year)` = that whole UTC
    /// calendar year (mutually exclusive with
    /// `days`); older payloads without the field
    /// read as no year, so a panel asking for a
    /// year can tell an older shell's slice apart
    /// and refuse to mislabel it.
    #[serde(default)]
    pub year: Option<u32>,
    pub all_time: bool,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub project_scoped: bool,
    #[serde(flatten)]
    pub stats: UsageStats,
}

/// Inclusive `[start_ms, end_ms]` for a stats slice
/// (round 285, shared by CLI semantics and the
/// desktop panel): a days window ends at `now_ms`
/// (future-dated records fall outside it), a year
/// window (round 288) is that whole UTC calendar
/// year, all time is open at both ends. `days` and
/// `year` are mutually exclusive (validation
/// refuses both); if both somehow arrive, the year
/// wins rather than silently widening to all time.
pub fn usage_stats_window(
    now_ms: i64,
    days: Option<u32>,
    year: Option<u32>,
) -> (Option<i64>, Option<i64>) {
    if let Some(year) = year {
        let (start, end) = stats_year_window_ms(year);
        return (Some(start), Some(end));
    }
    match days {
        Some(days) => (Some(stats_window_start_ms(now_ms, days)), Some(now_ms)),
        None => (None, None),
    }
}

/// Validate a desktop stats-slice request (round 285)
/// before any database read: `days` mirrors the CLI
/// range (0..=3650, `None` = all time), `year`
/// (round 288) mirrors `--year` (1970..=9999, whole
/// UTC calendar year, mutually exclusive with
/// `days`), and `project` must be a non-blank path
/// without control characters. Refusals name the
/// field only — the rejected value is never echoed
/// back.
/// A validated desktop stats-slice request:
/// `(days, year, project)` with at most one window.
pub type UsageStatsRequest = (Option<u32>, Option<u32>, Option<String>);

pub fn validate_usage_stats_request(
    days: Option<i64>,
    year: Option<i64>,
    project: Option<&str>,
) -> Result<UsageStatsRequest, String> {
    if days.is_some() && year.is_some() {
        return Err("usage stats days and year both given \u{2014} pick one window".to_string());
    }
    let days =
        match days {
            None => None,
            Some(days) if (0..=3650).contains(&days) => Some(days as u32),
            Some(_) => return Err(
                "usage stats days is out of range \u{2014} use 0 to 3650, or no days for all time"
                    .to_string(),
            ),
        };
    let year = match year {
        None => None,
        Some(year) if (i64::from(STATS_YEAR_MIN)..=i64::from(STATS_YEAR_MAX)).contains(&year) => {
            Some(year as u32)
        }
        Some(_) => {
            return Err(format!(
                "usage stats year is out of range \u{2014} use {STATS_YEAR_MIN} to {STATS_YEAR_MAX}"
            ))
        }
    };
    let project = match project {
        None => None,
        Some(project) => {
            let trimmed = project.trim();
            if trimmed.is_empty()
                || trimmed.chars().count() > 4096
                || trimmed.chars().any(|c| c.is_control())
            {
                return Err(
                    "usage stats project needs a folder path (non-blank, no control characters)"
                        .to_string(),
                );
            }
            Some(trimmed.to_string())
        }
    };
    Ok((days, year, project))
}

/// Resolve pricing for a preset/model: user config override
/// first, then provider-reported pricing from the model catalog,
/// then the catalog's free flag. `None` = pricing unknown.
///
/// `overrides` is `AppConfig::model_pricing`; keys may be
/// `"<preset>::<model>"`, `"<preset>/<model>"`, or a bare model
/// id. `catalog` is the preset's known models (static or live).
pub fn resolve_pricing(
    preset: &str,
    model: &str,
    overrides: &BTreeMap<String, ModelPricing>,
    catalog: &[crate::types::ModelInfo],
) -> Option<ModelPricing> {
    for key in [
        format!("{preset}::{model}"),
        format!("{preset}/{model}"),
        model.to_string(),
    ] {
        if let Some(pricing) = overrides.get(&key) {
            if pricing.is_valid() {
                return Some(pricing.clone());
            }
        }
    }
    if let Some(info) = catalog.iter().find(|m| m.id == model) {
        if let (Some(input), Some(output)) =
            (info.input_price_per_million, info.output_price_per_million)
        {
            let pricing = ModelPricing {
                input_per_million: input,
                output_per_million: output,
                cache_read_per_million: info.cache_read_price_per_million,
                cache_write_per_million: info.cache_write_price_per_million,
                cost_tiers: info.cost_tiers.clone(),
            };
            if pricing.is_valid() {
                return Some(pricing);
            }
        }
        if info.free {
            return Some(ModelPricing::free());
        }
    }
    // A `:free` suffix is the provider's own free marker even
    // when the live catalog was never fetched.
    if model.ends_with(":free") {
        return Some(ModelPricing::free());
    }
    None
}

/// Format a USD amount for display: free is `$0.00`, sub-cent
/// amounts keep enough digits to not read as free.
pub fn format_usd(amount: f64) -> String {
    if amount == 0.0 {
        "$0.00".to_string()
    } else if amount.abs() < 0.01 {
        format!("${amount:.4}")
    } else {
        format!("${amount:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ModelInfo;

    fn record(
        session: &str,
        preset: &str,
        model: &str,
        p: u64,
        c: u64,
        cost: Option<f64>,
        at: i64,
    ) -> UsageRecord {
        UsageRecord {
            id: at,
            session_id: session.into(),
            kind: "turn".into(),
            child_session_id: None,
            preset: preset.into(),
            model: model.into(),
            prompt_tokens: Some(p),
            completion_tokens: Some(c),
            total_tokens: Some(p + c),
            cached_tokens: None,
            cache_write_tokens: None,
            reasoning_tokens: None,
            cost_usd: cost,
            created_at: at,
        }
    }

    #[test]
    fn cost_math_and_unknowns() {
        let pricing = ModelPricing {
            input_per_million: 3.0,
            output_per_million: 15.0,
            cache_read_per_million: None,
            cache_write_per_million: None,
            cost_tiers: Vec::new(),
        };
        let usage = Usage {
            prompt_tokens: Some(1_000_000),
            completion_tokens: Some(100_000),
            total_tokens: Some(1_100_000),
            ..Default::default()
        };
        assert_eq!(pricing.cost_usd(&usage), Some(4.5));
        // Total-only report cannot be priced at split rates…
        let total_only = Usage {
            prompt_tokens: None,
            completion_tokens: None,
            total_tokens: Some(500),
            ..Default::default()
        };
        assert_eq!(pricing.cost_usd(&total_only), None);
        // …but free is free regardless.
        assert_eq!(ModelPricing::free().cost_usd(&total_only), Some(0.0));
        assert_eq!(format_usd(0.0), "$0.00");
        assert_eq!(format_usd(0.0012), "$0.0012");
        assert_eq!(format_usd(4.5), "$4.50");
    }

    #[test]
    fn cache_pricing_prices_the_reported_split() {
        // Round 315: configured cache prices price
        // the reported split; no split reported
        // keeps every prompt token at the input
        // rate (the stated upper bound).
        let pricing = ModelPricing {
            input_per_million: 2.0,
            output_per_million: 10.0,
            cache_read_per_million: Some(0.2),
            cache_write_per_million: Some(2.5),
            cost_tiers: Vec::new(),
        };
        let usage = Usage {
            prompt_tokens: Some(1_000_000),
            completion_tokens: Some(100_000),
            total_tokens: Some(1_100_000),
            cached_tokens: Some(800_000),
            cache_write_tokens: Some(100_000),
            reasoning_tokens: None,
        };
        // 100k uncached @2 + 800k read @0.2 +
        // 100k write @2.5 + 100k out @10, per M.
        let cost = pricing.cost_usd(&usage).unwrap();
        assert!((cost - (0.2 + 0.16 + 0.25 + 1.0)).abs() < 1e-9, "{cost}");
        let no_split = Usage {
            cached_tokens: None,
            cache_write_tokens: None,
            ..usage
        };
        assert_eq!(pricing.cost_usd(&no_split), Some(3.0));
    }

    #[test]
    fn split_totals_count_only_reporting_calls() {
        // Round 287: sums cover reporting calls only,
        // the share's denominator is those calls'
        // prompt tokens, and no report = no share.
        let mut a = record("s1", "p", "m", 1000, 200, Some(0.0), 1);
        a.cached_tokens = Some(640);
        a.cache_write_tokens = Some(100);
        a.reasoning_tokens = Some(150);
        let b = record("s1", "p", "m", 500, 50, Some(0.0), 2);
        let mut c = record("s1", "p", "m", 300, 40, Some(0.0), 3);
        c.cached_tokens = Some(60);
        let summary = summarize(&[a, b, c], Some("s1"), 10);
        let t = &summary.all;
        assert_eq!(t.cached_tokens, 700);
        assert_eq!(t.cache_read_reported_calls, 2);
        assert_eq!(t.cache_read_reported_prompt_tokens, 1300);
        assert_eq!(t.cache_write_tokens, 100);
        assert_eq!(t.cache_write_reported_calls, 1);
        assert_eq!(t.reasoning_tokens, 150);
        assert_eq!(t.reasoning_reported_calls, 1);
        let share = t.cached_input_share().unwrap();
        assert!((share - 700.0 / 1300.0).abs() < 1e-12);
        // The split never inflates the totals.
        assert_eq!(t.total_tokens, 2090);
        let none = summarize(&[record("s1", "p", "m", 10, 5, None, 1)], None, 10);
        assert_eq!(none.all.cached_input_share(), None);
        assert_eq!(none.all.cache_read_reported_calls, 0);
        // Older payloads without the split fields read
        // as not reported, not as an error.
        let old: UsageTotals = serde_json::from_str(
            r#"{"calls":1,"prompt_tokens":10,"completion_tokens":5,
                "total_tokens":15,"cost_usd":0.0,"unknown_cost_calls":0}"#,
        )
        .unwrap();
        assert_eq!(old.cached_tokens, 0);
        assert_eq!(old.cached_input_share(), None);
        let old: UsageRecord = serde_json::from_str(
            r#"{"id":1,"session_id":"s","preset":"p","model":"m",
                "prompt_tokens":10,"completion_tokens":5,
                "total_tokens":15,"cost_usd":null,"created_at":1}"#,
        )
        .unwrap();
        assert_eq!(old.cached_tokens, None);
        assert_eq!(old.reasoning_tokens, None);
    }

    #[test]
    fn desktop_stats_request_validation_and_window() {
        // Round 285: the desktop slice mirrors the
        // CLI ranges; refusals name the field and
        // never echo the rejected value.
        assert_eq!(
            validate_usage_stats_request(None, None, None).unwrap(),
            (None, None, None)
        );
        assert_eq!(
            validate_usage_stats_request(Some(7), None, Some(" /tmp/proj ")).unwrap(),
            (Some(7), None, Some("/tmp/proj".to_string()))
        );
        assert_eq!(
            validate_usage_stats_request(Some(0), None, None).unwrap().0,
            Some(0)
        );
        assert_eq!(
            validate_usage_stats_request(Some(3650), None, None)
                .unwrap()
                .0,
            Some(3650)
        );
        for bad in [Some(-1), Some(3651)] {
            let err = validate_usage_stats_request(bad, None, None).unwrap_err();
            assert!(err.contains("days"), "{err}");
        }
        for bad in ["", "   ", "/tmp/\u{7}bell"] {
            let err = validate_usage_stats_request(None, None, Some(bad)).unwrap_err();
            assert!(err.contains("project"), "{err}");
            assert!(!err.contains("bell"), "value never echoed: {err}");
        }
        let now = 10 * DAY_MS + 12 * 3_600_000;
        assert_eq!(usage_stats_window(now, None, None), (None, None));
        assert_eq!(
            usage_stats_window(now, Some(7), None),
            (Some(4 * DAY_MS), Some(now))
        );
        assert_eq!(
            usage_stats_window(now, Some(1), None),
            (Some(10 * DAY_MS), Some(now))
        );
        // Round 288: year window + validation.
        assert_eq!(
            validate_usage_stats_request(None, Some(2026), None).unwrap(),
            (None, Some(2026), None)
        );
        for bad in [Some(1969), Some(10000), Some(-2026)] {
            let err = validate_usage_stats_request(None, bad, None).unwrap_err();
            assert!(err.contains("year"), "{err}");
            assert!(!err.contains("1969"), "value never echoed: {err}");
        }
        let err = validate_usage_stats_request(Some(7), Some(2026), None).unwrap_err();
        assert!(err.contains("days and year"), "{err}");
        let (start, end) = stats_year_window_ms(2026);
        assert_eq!(
            crate::time::format_datetime_utc(start).unwrap(),
            "2026-01-01T00:00:00Z"
        );
        assert_eq!(
            crate::time::format_datetime_utc(end).unwrap(),
            "2026-12-31T23:59:59Z"
        );
        assert_eq!(end - start + 1, 365 * DAY_MS);
        let (leap_start, leap_end) = stats_year_window_ms(2024);
        assert_eq!(leap_end - leap_start + 1, 366 * DAY_MS);
        assert_eq!(
            usage_stats_window(now, None, Some(2026)),
            (Some(start), Some(end))
        );
        // The report serializes flat for the panel:
        // window metadata beside the stats fields.
        let report = UsageStatsReport {
            days: Some(7),
            year: None,
            all_time: false,
            start_ms: Some(4 * DAY_MS),
            end_ms: Some(now),
            project_scoped: true,
            stats: UsageStats::default(),
        };
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["days"], 7);
        assert_eq!(value["all_time"], false);
        assert_eq!(value["project_scoped"], true);
        assert_eq!(value["sessions"], 0);
        assert!(value.get("project").is_none(), "no path crosses back");
    }

    #[test]
    fn context_tier_pricing_prices_whole_request_above_threshold() {
        // Round 316: at/below the threshold the
        // base band prices; above it the highest
        // exceeded band prices the whole request,
        // cache split included.
        let pricing = ModelPricing {
            input_per_million: 2.0,
            output_per_million: 10.0,
            cache_read_per_million: Some(0.2),
            cache_write_per_million: None,
            cost_tiers: vec![
                ModelCostTier {
                    context_over_tokens: 180_000,
                    input_price_per_million: 4.0,
                    output_price_per_million: 20.0,
                    cache_read_price_per_million: Some(0.4),
                    cache_write_price_per_million: None,
                },
                ModelCostTier {
                    context_over_tokens: 200_000,
                    input_price_per_million: 6.0,
                    output_price_per_million: 30.0,
                    cache_read_price_per_million: None,
                    cache_write_price_per_million: None,
                },
            ],
        };
        let usage = |prompt: u64, cached: Option<u64>| Usage {
            prompt_tokens: Some(prompt),
            completion_tokens: Some(10_000),
            total_tokens: Some(prompt + 10_000),
            cached_tokens: cached,
            cache_write_tokens: None,
            reasoning_tokens: None,
        };
        // Exactly at the threshold: base band.
        let at = pricing.cost_usd(&usage(180_000, None)).unwrap();
        assert!((at - (0.36 + 0.1)).abs() < 1e-9, "{at}");
        // Above 180k, cache split at band rates:
        // 100k uncached x $4 + 100k cached x $0.4
        // + 10k out x $20, per million.
        let over = pricing.cost_usd(&usage(200_000, Some(100_000))).unwrap();
        assert!((over - (0.4 + 0.04 + 0.2)).abs() < 1e-9, "{over}");
        // Above 200k the higher band wins; its
        // undeclared cache rate keeps the base
        // cache rate.
        let top = pricing.cost_usd(&usage(300_000, Some(100_000))).unwrap();
        assert!((top - (1.2 + 0.02 + 0.3)).abs() < 1e-9, "{top}");
        // Base-$0 with a priced band is not free,
        // and a total-only report cannot price it.
        let mut free_base = pricing.clone();
        free_base.input_per_million = 0.0;
        free_base.output_per_million = 0.0;
        assert!(!free_base.is_free());
        let total_only = Usage {
            prompt_tokens: None,
            completion_tokens: None,
            total_tokens: Some(500_000),
            cached_tokens: None,
            cache_write_tokens: None,
            reasoning_tokens: None,
        };
        assert_eq!(free_base.cost_usd(&total_only), None);
        assert_eq!(ModelPricing::free().cost_usd(&total_only), Some(0.0));
    }

    #[test]
    fn pricing_resolution_order() {
        let catalog = vec![
            ModelInfo {
                id: "free-model".into(),
                name: "free-model".into(),
                provider: "inferway".into(),
                context: None,
                max_output_tokens: None,
                free: true,
                input_price_per_million: None,
                output_price_per_million: None,
                is_default: false,
                input_limit: None,
                cache_read_price_per_million: None,
                cache_write_price_per_million: None,
                tools_supported: None,
                temperature_supported: None,
                input_modalities: Vec::new(),
                output_modalities: Vec::new(),
                cost_tiers: Vec::new(),
                family: None,
                release_date: None,
            },
            ModelInfo {
                id: "paid".into(),
                name: "paid".into(),
                provider: "openrouter".into(),
                context: None,
                max_output_tokens: None,
                free: false,
                input_price_per_million: Some(1.0),
                output_price_per_million: Some(2.0),
                is_default: false,
                input_limit: None,
                cache_read_price_per_million: None,
                cache_write_price_per_million: None,
                tools_supported: None,
                temperature_supported: None,
                input_modalities: Vec::new(),
                output_modalities: Vec::new(),
                cost_tiers: Vec::new(),
                family: None,
                release_date: None,
            },
        ];
        let mut overrides = BTreeMap::new();
        overrides.insert(
            "openrouter/paid".to_string(),
            ModelPricing {
                input_per_million: 0.5,
                output_per_million: 0.5,
                cache_read_per_million: None,
                cache_write_per_million: None,
                cost_tiers: Vec::new(),
            },
        );
        // Override beats provider pricing.
        assert_eq!(
            resolve_pricing("openrouter", "paid", &overrides, &catalog)
                .unwrap()
                .input_per_million,
            0.5
        );
        // Provider pricing, free flag, :free suffix, unknown.
        assert_eq!(
            resolve_pricing("openrouter", "paid", &BTreeMap::new(), &catalog)
                .unwrap()
                .output_per_million,
            2.0
        );
        assert!(
            resolve_pricing("inferway", "free-model", &BTreeMap::new(), &catalog)
                .unwrap()
                .is_free()
        );
        assert!(resolve_pricing("x", "m:free", &BTreeMap::new(), &[])
            .unwrap()
            .is_free());
        assert!(resolve_pricing("opencode-zen", "mystery", &BTreeMap::new(), &catalog).is_none());
    }

    #[test]
    fn summarize_scopes_and_unknown_cost() {
        let records = vec![
            record("s1", "inferway", "qwen", 100, 50, Some(0.0), 1),
            record("s1", "opencode-zen", "big", 1000, 500, None, 2),
            record("s2", "inferway", "qwen", 10, 5, Some(0.0), 3),
        ];
        let summary = summarize(&records, Some("s1"), 2);
        assert_eq!(summary.all.calls, 3);
        assert_eq!(summary.all.total_tokens, 1665);
        assert_eq!(summary.all.unknown_cost_calls, 1);
        let session = summary.session.unwrap();
        assert_eq!(session.calls, 2);
        assert_eq!(session.total_tokens, 1650);
        assert_eq!(summary.by_model.len(), 2);
        assert_eq!(summary.by_model[0].model, "big", "sorted by tokens");
        assert_eq!(summary.recent.len(), 2);
        assert_eq!(summary.recent[0].created_at, 3, "newest first");
        assert!(summarize(&[], None, 5).session.is_none());
    }

    #[test]
    fn by_kind_breakdown_and_legacy_kind_default() {
        // Round 272.
        let mut title = record("s1", "inferway", "small", 10, 5, Some(0.0), 4);
        title.kind = "title".into();
        let summary = summarize(
            &[
                record("s1", "inferway", "qwen", 100, 50, Some(0.0), 1),
                title,
            ],
            None,
            5,
        );
        assert_eq!(summary.by_kind.len(), 2);
        assert_eq!(summary.by_kind[0].kind, "turn");
        assert_eq!(summary.by_kind[0].totals.total_tokens, 150);
        assert_eq!(summary.by_kind[1].kind, "title");
        assert_eq!(summary.by_kind[1].totals.calls, 1);
        // A payload written before the kind field
        // reads back as a turn record.
        let legacy: UsageRecord = serde_json::from_value(serde_json::json!({
            "id": 1, "session_id": "s1", "preset": "inferway", "model": "qwen",
            "prompt_tokens": 1, "completion_tokens": 2, "total_tokens": 3,
            "cost_usd": 0.0, "created_at": 1
        }))
        .unwrap();
        assert_eq!(legacy.kind, "turn");
        assert!(valid_usage_kind("summary"));
        assert!(valid_usage_kind("subagent"));
        assert!(!valid_usage_kind("background"));
    }
    #[test]
    fn child_scope_is_attributed_subset_counted_once() {
        // Round 275: parent owns the record, child is
        // attribution. All/by-kind count it once;
        // parent scope includes it; child scope shows
        // only its subset; an unattributed legacy
        // subagent row stays parent-only.
        let mut child_step = record("parent", "inferway", "qwen", 300, 50, Some(0.0), 2);
        child_step.kind = "subagent".into();
        child_step.child_session_id = Some("child".into());
        let mut legacy_child = record("parent", "inferway", "qwen", 10, 5, Some(0.0), 3);
        legacy_child.kind = "subagent".into();
        let records = vec![
            record("parent", "inferway", "qwen", 100, 50, Some(0.0), 1),
            child_step,
            legacy_child,
        ];
        let parent = summarize(&records, Some("parent"), 10);
        assert_eq!(parent.all.calls, 3, "library counts each record once");
        assert_eq!(parent.all.total_tokens, 515);
        let parent_scope = parent.session.unwrap();
        assert_eq!(parent_scope.calls, 3, "parent includes delegations");
        assert_eq!(parent_scope.total_tokens, 515);
        let child = summarize(&records, Some("child"), 10);
        assert_eq!(child.all.calls, 3, "child scope does not shrink all");
        let child_scope = child.session.unwrap();
        assert_eq!(child_scope.calls, 1, "only the attributed step");
        assert_eq!(child_scope.total_tokens, 350);
        // Older payloads without child_session_id
        // read as unattributed.
        let legacy: UsageRecord = serde_json::from_value(serde_json::json!({
            "id": 1, "session_id": "parent", "kind": "subagent",
            "preset": "inferway", "model": "qwen",
            "prompt_tokens": 1, "completion_tokens": 2, "total_tokens": 3,
            "cost_usd": 0.0, "created_at": 1
        }))
        .unwrap();
        assert_eq!(legacy.child_session_id, None);
    }

    #[test]
    fn stats_window_and_project_slicing() {
        // Round 284: --days is UTC calendar days
        // including today; 0 and 1 both mean today.
        let now = 10 * DAY_MS + 12 * 3_600_000; // day 10, noon UTC
        assert_eq!(stats_window_start_ms(now, 0), 10 * DAY_MS);
        assert_eq!(stats_window_start_ms(now, 1), 10 * DAY_MS);
        assert_eq!(stats_window_start_ms(now, 7), 4 * DAY_MS);
        let mut child_step = record("s1", "inferway", "qwen", 30, 20, Some(0.0), 9 * DAY_MS);
        child_step.kind = "subagent".into();
        child_step.child_session_id = Some("child".into());
        let records = vec![
            record("s1", "inferway", "qwen", 100, 50, Some(0.0), 10 * DAY_MS),
            child_step,
            record(
                "s2",
                "opencode-zen",
                "big",
                1000,
                500,
                None,
                10 * DAY_MS + 1,
            ),
            // Before the 7-day window, and future-dated:
            // neither is recent spend.
            record("s1", "inferway", "qwen", 7, 7, Some(0.0), 3 * DAY_MS),
            record("s1", "inferway", "qwen", 7, 7, Some(0.0), now + DAY_MS),
        ];
        let week = summarize_stats(
            &records,
            None,
            Some(stats_window_start_ms(now, 7)),
            Some(now),
        );
        assert_eq!(week.totals.calls, 3);
        assert_eq!(week.totals.total_tokens, 1700);
        assert_eq!(week.totals.unknown_cost_calls, 1);
        assert_eq!(week.sessions, 2, "distinct owning sessions");
        assert_eq!(week.active_days, 2);
        assert_eq!(week.by_model[0].model, "big", "tokens descending");
        assert_eq!(week.by_kind.len(), 2);
        assert_eq!(week.by_kind[1].kind, "subagent");
        // Project slice = owning-session set; the
        // child step counts under its parent owner.
        let owners: BTreeSet<String> = ["s1".to_string()].into_iter().collect();
        let project = summarize_stats(
            &records,
            Some(&owners),
            Some(stats_window_start_ms(now, 7)),
            Some(now),
        );
        assert_eq!(project.totals.calls, 2);
        assert_eq!(project.sessions, 1);
        // All-time/open window keeps everything,
        // future-dated included (existing boc usage
        // behaviour); empty scope is zeroes, not error.
        let all = summarize_stats(&records, None, None, None);
        assert_eq!(all.totals.calls, 5);
        let empty = summarize_stats(&[], None, Some(0), Some(now));
        assert_eq!(empty.totals.calls, 0);
        assert_eq!(empty.sessions, 0);
        assert!(empty.by_model.is_empty());
        // Round 288: a calendar-year slice keeps
        // exactly that year's records — boundary
        // instants inclusive, neighbours outside.
        let (y_start, y_end) = stats_year_window_ms(2026);
        let dated = vec![
            record("s1", "p", "m", 1, 1, Some(0.0), y_start - 1),
            record("s1", "p", "m", 2, 2, Some(0.0), y_start),
            record("s1", "p", "m", 4, 4, Some(0.0), y_end),
            record("s1", "p", "m", 8, 8, Some(0.0), y_end + 1),
        ];
        let year = summarize_stats(&dated, None, Some(y_start), Some(y_end));
        assert_eq!(year.totals.calls, 2);
        assert_eq!(year.totals.total_tokens, 12);
        assert_eq!(year.active_days, 2);
        // Tool outcomes slice by the same window.
        let tools = vec![
            ToolOutcomeRecord {
                id: 1,
                session_id: "s1".into(),
                child_session_id: None,
                tool: "read_file".into(),
                is_error: false,
                created_at: y_end,
            },
            ToolOutcomeRecord {
                id: 2,
                session_id: "s1".into(),
                child_session_id: None,
                tool: "read_file".into(),
                is_error: true,
                created_at: y_end + 1,
            },
        ];
        let tool_rows = summarize_tool_stats(&tools, None, Some(y_start), Some(y_end));
        assert_eq!(tool_rows.len(), 1);
        assert_eq!(tool_rows[0].calls, 1);
        assert_eq!(tool_rows[0].errors, 0);
    }

    #[test]
    fn tool_outcome_names_and_slicing() {
        // Round 286: usable labels record as-is;
        // anything else (spaces, punctuation, empty,
        // overlong) counts under the sentinel and
        // the original text is never stored.
        assert_eq!(recorded_tool_name("read_file"), "read_file");
        assert_eq!(
            recorded_tool_name("mcp__filesystem__read-file2"),
            "mcp__filesystem__read-file2"
        );
        for bad in ["", "read file", "bash; rm", "tool.name", "a/b"] {
            assert_eq!(recorded_tool_name(bad), UNUSABLE_TOOL_NAME, "{bad:?}");
        }
        assert_eq!(
            recorded_tool_name(&"x".repeat(129)),
            UNUSABLE_TOOL_NAME,
            "overlong names are not stored verbatim"
        );
        let outcome = |session: &str, tool: &str, is_error: bool, at: i64| ToolOutcomeRecord {
            id: 0,
            session_id: session.into(),
            child_session_id: None,
            tool: tool.into(),
            is_error,
            created_at: at,
        };
        let records = vec![
            outcome("s1", "read_file", false, 10 * DAY_MS),
            outcome("s1", "read_file", true, 10 * DAY_MS + 1),
            outcome("s1", "bash", true, 9 * DAY_MS),
            outcome("s2", "bash", false, 10 * DAY_MS),
            // Outside the 7-day window / future-dated.
            outcome("s1", "search", false, 3 * DAY_MS),
            outcome("s1", "search", false, 12 * DAY_MS),
        ];
        let now = 10 * DAY_MS + 12 * 3_600_000;
        let week = summarize_tool_stats(
            &records,
            None,
            Some(stats_window_start_ms(now, 7)),
            Some(now),
        );
        assert_eq!(week.len(), 2, "search rows fall outside the window");
        assert_eq!(
            week[0].tool, "bash",
            "calls tie breaks on errors, then name"
        );
        assert_eq!((week[0].calls, week[0].ok, week[0].errors), (2, 1, 1));
        assert_eq!(week[0].error_rate(), 0.5);
        assert_eq!(week[1].tool, "read_file");
        // Project slice = owning-session set.
        let owners: BTreeSet<String> = ["s1".to_string()].into_iter().collect();
        let project = summarize_tool_stats(
            &records,
            Some(&owners),
            Some(stats_window_start_ms(now, 7)),
            Some(now),
        );
        assert_eq!(project.len(), 2);
        assert_eq!(project[0].tool, "read_file");
        assert_eq!(project[1].calls, 1, "s2's bash is out of scope");
        assert!(summarize_tool_stats(&[], None, None, None).is_empty());
        // Older stats payloads without by_tool read
        // as no tool rows.
        let legacy: UsageStats = serde_json::from_value(serde_json::json!({
            "totals": {"calls": 0, "prompt_tokens": 0, "completion_tokens": 0,
                       "total_tokens": 0, "cost_usd": 0.0, "unknown_cost_calls": 0},
            "sessions": 0, "active_days": 0, "by_model": []
        }))
        .unwrap();
        assert!(legacy.by_tool.is_empty());
    }
}
