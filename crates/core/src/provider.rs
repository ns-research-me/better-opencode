//! OpenAI-compatible chat provider client.
//!
//! One client works against any endpoint speaking the OpenAI
//! `/chat/completions` + `/models` dialect: OpenCode Zen, Inferway,
//! UncensoredLabs, Experiential Labs, OpenRouter, or a
//! user-supplied custom base URL.
//! Streaming uses Server-Sent Events; the SSE parser is pure (no I/O)
//! so it is unit-tested directly.

use crate::types::{Message, ModelCostTier, ModelInfo, Role, ToolCall};
use anyhow::{anyhow, Context};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// Presets / model picker data
// ---------------------------------------------------------------------------

/// Round 309: one provider timeout setting
/// (OpenCode `options.timeout` /
/// `options.headerTimeout` / `options.chunkTimeout`,
/// native V2 `settings.timeout` /
/// `settings.headerTimeout` / `settings.chunkTimeout`):
/// a whole number of milliseconds, or `false` to
/// disable that limit. Serializes exactly as written
/// (number or `false`) so native config, summaries
/// and listings all show the same shape; any other
/// shape (`true`, a string, a float) fails to
/// deserialize by field name, never echoing a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderTimeout {
    Ms(u64),
    Disabled,
}

/// Smallest honoured provider timeout. Below this a
/// value is a typo (seconds written as milliseconds
/// is the usual one), not a usable limit — the same
/// floor the MCP timeouts use.
pub const PROVIDER_TIMEOUT_MIN_MS: u64 = 100;
/// Largest honoured provider timeout (24 hours).
/// OpenCode states no bound; a day is past any real
/// request, and an unbounded value would silently
/// disable the hang protection the setting exists
/// to tune. `false` is the explicit disable.
pub const PROVIDER_TIMEOUT_MAX_MS: u64 = 86_400_000;

impl ProviderTimeout {
    /// The limit as a duration, when this setting is
    /// an in-range millisecond value. `false` and an
    /// out-of-range hand-edited number both resolve
    /// to no limit here; the out-of-range case is
    /// named by [`ProviderTimeouts::problem`] and by
    /// config inspection, never silently honoured.
    pub fn duration(self) -> Option<Duration> {
        match self {
            ProviderTimeout::Ms(ms)
                if (PROVIDER_TIMEOUT_MIN_MS..=PROVIDER_TIMEOUT_MAX_MS).contains(&ms) =>
            {
                Some(Duration::from_millis(ms))
            }
            _ => None,
        }
    }

    /// Whether this setting is usable as written.
    pub fn is_usable(self) -> bool {
        matches!(self, ProviderTimeout::Disabled) || self.duration().is_some()
    }

    /// Listing form: `600000ms` or `off`.
    pub fn label(self) -> String {
        match self {
            ProviderTimeout::Ms(ms) => format!("{ms}ms"),
            ProviderTimeout::Disabled => "off".to_string(),
        }
    }
}

impl Serialize for ProviderTimeout {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            ProviderTimeout::Ms(ms) => serializer.serialize_u64(*ms),
            ProviderTimeout::Disabled => serializer.serialize_bool(false),
        }
    }
}

impl<'de> Deserialize<'de> for ProviderTimeout {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Number-or-false only. The visitor's
        // expecting text names the shape; the value
        // itself is never echoed.
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = ProviderTimeout;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a whole number of milliseconds or false")
            }
            fn visit_u64<E: serde::de::Error>(self, ms: u64) -> Result<ProviderTimeout, E> {
                Ok(ProviderTimeout::Ms(ms))
            }
            fn visit_i64<E: serde::de::Error>(self, ms: i64) -> Result<ProviderTimeout, E> {
                u64::try_from(ms)
                    .map(ProviderTimeout::Ms)
                    .map_err(|_| E::custom("provider timeout must not be negative"))
            }
            fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<ProviderTimeout, E> {
                if value {
                    Err(E::custom(
                        "provider timeout true is not a limit; use milliseconds or false",
                    ))
                } else {
                    Ok(ProviderTimeout::Disabled)
                }
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// Round 309: the three provider-wide timeouts.
/// `timeout` bounds one whole request attempt (send
/// to completed body; retry backoff sits outside
/// it), `header_timeout` bounds the wait for
/// response headers, `chunk_timeout` bounds the gap
/// between streamed/body chunks. Absent keeps this
/// client's standing behaviour (15s connect, 300s
/// read silence, no total/header deadline) — a
/// stated deviation from OpenCode's defaults, kept
/// so adding the keys changes nothing for configs
/// that never set them. Provider-wide, never
/// per-model or per-variant, as in OpenCode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderTimeouts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<ProviderTimeout>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "headerTimeout"
    )]
    pub header_timeout: Option<ProviderTimeout>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "chunkTimeout"
    )]
    pub chunk_timeout: Option<ProviderTimeout>,
}

impl ProviderTimeouts {
    pub fn is_empty(&self) -> bool {
        self.timeout.is_none() && self.header_timeout.is_none() && self.chunk_timeout.is_none()
    }

    /// Why a hand-edited native value is unusable,
    /// naming the field only. Merged/import parsing
    /// drops unusable values with a warning before
    /// they reach here; this covers config.json
    /// edited directly.
    pub fn problem(&self) -> Option<String> {
        for (field, value) in [
            ("timeout", self.timeout),
            ("headerTimeout", self.header_timeout),
            ("chunkTimeout", self.chunk_timeout),
        ] {
            if let Some(value) = value {
                if !value.is_usable() {
                    return Some(format!(
                        "timeouts.{field} is outside {PROVIDER_TIMEOUT_MIN_MS}..={PROVIDER_TIMEOUT_MAX_MS}ms and was ignored (use false to disable that limit)"
                    ));
                }
            }
        }
        None
    }

    /// Drop unusable values (hand-edited native
    /// config), keeping the usable fields.
    pub fn sanitized(&self) -> Self {
        Self {
            timeout: self.timeout.filter(|v| v.is_usable()),
            header_timeout: self.header_timeout.filter(|v| v.is_usable()),
            chunk_timeout: self.chunk_timeout.filter(|v| v.is_usable()),
        }
    }

    /// Compact listing form, configured fields only:
    /// `timeout 600000ms, headerTimeout off`.
    pub fn label(&self) -> String {
        let clean = self.sanitized();
        [
            ("timeout", clean.timeout),
            ("headerTimeout", clean.header_timeout),
            ("chunkTimeout", clean.chunk_timeout),
        ]
        .into_iter()
        .filter_map(|(field, value)| value.map(|value| format!("{field} {}", value.label())))
        .collect::<Vec<_>>()
        .join(", ")
    }
}

/// Round 317/318: OpenCode `compatibility`
/// request/response quirks this OpenAI-Chat
/// client can honour — `reasoningField` (the
/// assistant-message field streamed/non-streamed
/// reasoning arrives in and prior reasoning is
/// restored under), `requireReasoning` (that
/// field on every prior assistant message, empty
/// when none), `maxTokensField` (`max_tokens` or
/// `max_completion_tokens`, the field a stated
/// output cap is sent as), `requireFinishReason`
/// (a stream ending without one is an incomplete
/// response error), `requireAssistantAfterTool`
/// (an assistant message inserted between a tool
/// result and the next user message),
/// `supportsPromptCacheKey` (`false` withholds
/// `prompt_cache_key` even with `setCacheKey`),
/// `streamUsage` (`stream_options.include_usage`
/// on streamed requests), and `cacheFormat`
/// (`anthropic`/`alibaba` prompt-cache markers;
/// `alibaba` skips tool definitions).
/// Provider-level values apply to every model; a
/// model's own values override field-for-field.
/// Fields read by other APIs (`mediaInput`,
/// `requireSignature`, …) warn as not applied
/// instead of being guessed. Trusted/user layers
/// only; never applied for Experiential Labs
/// (standing free identity/route).
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCompatibility {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "reasoningField"
    )]
    pub reasoning_field: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "maxTokensField"
    )]
    pub max_tokens_field: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "requireReasoning"
    )]
    pub require_reasoning: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "requireFinishReason"
    )]
    pub require_finish_reason: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "requireAssistantAfterTool"
    )]
    pub require_assistant_after_tool: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "supportsPromptCacheKey"
    )]
    pub supports_prompt_cache_key: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "streamUsage"
    )]
    pub stream_usage: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "cacheFormat"
    )]
    pub cache_format: Option<String>,
}

impl ProviderCompatibility {
    pub fn is_empty(&self) -> bool {
        self.reasoning_field.is_none()
            && self.max_tokens_field.is_none()
            && self.require_reasoning.is_none()
            && self.require_finish_reason.is_none()
            && self.require_assistant_after_tool.is_none()
            && self.supports_prompt_cache_key.is_none()
            && self.stream_usage.is_none()
            && self.cache_format.is_none()
    }

    /// Drop unusable fields, so a hand-edited
    /// native config gets the same treatment as
    /// a parsed OpenCode layer. A reasoning field
    /// may not shadow a structural message field
    /// (`role`/`content`/`tool_calls`/…), the
    /// output-cap field is one of the two names
    /// endpoints actually use, and the cache
    /// format is `anthropic` or `alibaba`.
    pub fn sanitized(&self) -> Self {
        Self {
            reasoning_field: self
                .reasoning_field
                .as_deref()
                .map(str::trim)
                .filter(|field| usable_reasoning_field(field))
                .map(str::to_string),
            max_tokens_field: self
                .max_tokens_field
                .as_deref()
                .map(str::trim)
                .filter(|field| matches!(*field, "max_tokens" | "max_completion_tokens"))
                .map(str::to_string),
            require_reasoning: self.require_reasoning,
            require_finish_reason: self.require_finish_reason,
            require_assistant_after_tool: self.require_assistant_after_tool,
            supports_prompt_cache_key: self.supports_prompt_cache_key,
            stream_usage: self.stream_usage,
            cache_format: self
                .cache_format
                .as_deref()
                .map(str::trim)
                .filter(|field| matches!(*field, "anthropic" | "alibaba"))
                .map(str::to_string),
        }
    }

    /// Field-for-field overlay: a more specific
    /// (model) or higher trusted layer replaces
    /// the fields it names and keeps the rest.
    pub fn overlay(&mut self, over: &Self) {
        let over = over.sanitized();
        if over.reasoning_field.is_some() {
            self.reasoning_field = over.reasoning_field;
        }
        if over.max_tokens_field.is_some() {
            self.max_tokens_field = over.max_tokens_field;
        }
        if over.require_reasoning.is_some() {
            self.require_reasoning = over.require_reasoning;
        }
        if over.require_finish_reason.is_some() {
            self.require_finish_reason = over.require_finish_reason;
        }
        if over.require_assistant_after_tool.is_some() {
            self.require_assistant_after_tool = over.require_assistant_after_tool;
        }
        if over.supports_prompt_cache_key.is_some() {
            self.supports_prompt_cache_key = over.supports_prompt_cache_key;
        }
        if over.stream_usage.is_some() {
            self.stream_usage = over.stream_usage;
        }
        if over.cache_format.is_some() {
            self.cache_format = over.cache_format;
        }
    }

    /// Listing form, configured fields only:
    /// `reasoningField thinking_text,
    /// requireReasoning true, cacheFormat
    /// anthropic`. Field names and booleans
    /// only — nothing secret rides.
    pub fn label(&self) -> String {
        let clean = self.sanitized();
        let bool_label = |value: Option<bool>| value.map(|v| v.to_string());
        [
            ("reasoningField", clean.reasoning_field),
            ("requireReasoning", bool_label(clean.require_reasoning)),
            ("maxTokensField", clean.max_tokens_field),
            (
                "requireFinishReason",
                bool_label(clean.require_finish_reason),
            ),
            (
                "requireAssistantAfterTool",
                bool_label(clean.require_assistant_after_tool),
            ),
            (
                "supportsPromptCacheKey",
                bool_label(clean.supports_prompt_cache_key),
            ),
            ("streamUsage", bool_label(clean.stream_usage)),
            ("cacheFormat", clean.cache_format),
        ]
        .into_iter()
        .filter_map(|(field, value)| value.map(|value| format!("{field} {value}")))
        .collect::<Vec<_>>()
        .join(", ")
    }
}

impl std::fmt::Debug for ProviderCompatibility {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderCompatibility")
            .field("label", &self.label())
            .finish()
    }
}

/// Round 317: a usable `reasoningField` name —
/// a plain field name that cannot overwrite the
/// structural parts of an assistant message.
pub fn usable_reasoning_field(field: &str) -> bool {
    !field.is_empty()
        && field.len() <= 64
        && field
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        && !matches!(
            field,
            "role"
                | "content"
                | "tool_calls"
                | "tool_call_id"
                | "name"
                | "function_call"
                | "refusal"
                | "audio"
        )
}

/// Round 317: parse one `compatibility` object.
/// Returns the usable fields plus problem
/// strings naming fields only (values never
/// echoed); the caller prefixes source/provider/
/// model. Unknown fields warn as not applied.
pub fn parse_compatibility(value: &Value) -> (ProviderCompatibility, Vec<String>) {
    let mut out = ProviderCompatibility::default();
    let mut problems = Vec::new();
    let Some(obj) = value.as_object() else {
        problems.push("compatibility is not an object and was ignored".to_string());
        return (out, problems);
    };
    match obj.get("reasoningField") {
        None => {}
        Some(Value::String(field)) if usable_reasoning_field(field.trim()) => {
            out.reasoning_field = Some(field.trim().to_string());
        }
        Some(_) => problems
            .push("compatibility.reasoningField is not a usable field name and was ignored".into()),
    }
    match obj.get("maxTokensField") {
        None => {}
        Some(Value::String(field))
            if matches!(field.trim(), "max_tokens" | "max_completion_tokens") =>
        {
            out.max_tokens_field = Some(field.trim().to_string());
        }
        Some(_) => problems.push(
            "compatibility.maxTokensField is not max_tokens or max_completion_tokens and was ignored"
                .into(),
        ),
    }
    // Round 318: the remaining OpenAI-Chat
    // compatibility fields. Booleans must be
    // booleans; `cacheFormat` is `anthropic` or
    // `alibaba`. Anything else warns by field
    // name, value never echoed.
    for (key, slot) in [
        ("requireReasoning", &mut out.require_reasoning),
        ("requireFinishReason", &mut out.require_finish_reason),
        (
            "requireAssistantAfterTool",
            &mut out.require_assistant_after_tool,
        ),
        ("supportsPromptCacheKey", &mut out.supports_prompt_cache_key),
        ("streamUsage", &mut out.stream_usage),
    ] {
        match obj.get(key) {
            None => {}
            Some(Value::Bool(value)) => *slot = Some(*value),
            Some(_) => problems.push(format!(
                "compatibility.{key} is not true or false and was ignored"
            )),
        }
    }
    match obj.get("cacheFormat") {
        None => {}
        Some(Value::String(field)) if matches!(field.trim(), "anthropic" | "alibaba") => {
            out.cache_format = Some(field.trim().to_string());
        }
        Some(_) => problems
            .push("compatibility.cacheFormat is not anthropic or alibaba and was ignored".into()),
    }
    for key in obj.keys() {
        if !matches!(
            key.as_str(),
            "reasoningField"
                | "maxTokensField"
                | "requireReasoning"
                | "requireFinishReason"
                | "requireAssistantAfterTool"
                | "supportsPromptCacheKey"
                | "streamUsage"
                | "cacheFormat"
        ) {
            if usable_body_key(key) {
                problems.push(format!(
                    "compatibility.{key} is not applied here and was ignored"
                ));
            } else {
                problems.push(
                    "compatibility has a field that is not applied here and was ignored".into(),
                );
            }
        }
    }
    (out, problems)
}

/// Round 319: a usable `settings.cache.ttl`
/// duration — a positive whole number plus
/// `ms`/`s`/`m`/`h`/`d` (OpenCode Models docs,
/// read 2026-12-18: sent as given, so use a
/// value the provider accepts; this client only
/// bounds the shape so a typo cannot ride).
pub fn usable_cache_ttl(value: &str) -> bool {
    let value = value.trim();
    let digits = value.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 7 || value.starts_with('0') {
        return false;
    }
    matches!(&value[digits..], "ms" | "s" | "m" | "h" | "d")
}

/// Round 319: parse `settings.cache` from one
/// provider/model/variant `settings` object.
/// Only `ttl` applies here; sibling keys
/// (`warming`, parked) warn by name as not
/// applied, values never echoed.
pub fn parse_cache_ttl(settings: &serde_json::Map<String, Value>) -> (Option<String>, Vec<String>) {
    let mut problems = Vec::new();
    let Some(cache) = settings.get("cache") else {
        return (None, problems);
    };
    let Some(cache) = cache.as_object() else {
        problems.push("settings.cache is not an object and was ignored".into());
        return (None, problems);
    };
    let ttl = match cache.get("ttl") {
        None => None,
        Some(Value::String(value)) if usable_cache_ttl(value) => Some(value.trim().to_string()),
        Some(_) => {
            problems.push(
                "settings.cache.ttl is not a usable duration (number + ms/s/m/h/d) and was ignored"
                    .into(),
            );
            None
        }
    };
    for key in cache.keys() {
        if key != "ttl" {
            if usable_body_key(key) {
                problems.push(format!(
                    "settings.cache.{key} is not applied here and was ignored"
                ));
            } else {
                problems.push(
                    "settings.cache has a field that is not applied here and was ignored".into(),
                );
            }
        }
    }
    (ttl, problems)
}

/// Round 326: OpenCode cache warming
/// (`warming` top-level, provider/model
/// `settings.cache.warming`; Warming docs read
/// 2026-12-18: disabled by default, `true` or
/// an object with `prompt`/`interval`/
/// `duration` enables periodic real model
/// requests that keep a prompt cache warm —
/// billed, rate-limited, model overrides
/// provider overrides top-level, `interval`
/// defaults to `"auto"`, durations must be
/// finite, positive, interval shorter than
/// duration). Warming requests are parked
/// here: `false` applies exactly (no warming,
/// the standing behaviour) and an enabled
/// value is carried and listed as not applied
/// with a warning, so no billed warming
/// request is ever sent and warming is never
/// claimed. The `prompt` text is never stored
/// or echoed — only its presence is accepted
/// at the top level; provider/model objects
/// take the same values except `prompt`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheWarming {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<String>,
}

impl CacheWarming {
    /// Drop unusable timing fields, so a
    /// hand-edited native config gets the same
    /// treatment as a parsed OpenCode layer.
    /// `None` when the value cannot stand
    /// (explicit interval not shorter than an
    /// explicit duration).
    pub fn sanitized(&self) -> Option<Self> {
        let interval = self
            .interval
            .as_deref()
            .filter(|v| *v == "auto" || usable_warming_duration(v))
            .map(str::to_string);
        let duration = self
            .duration
            .as_deref()
            .filter(|v| usable_warming_duration(v))
            .map(str::to_string);
        if let (Some(i), Some(d)) = (&interval, &duration) {
            if let (Some(i_ms), Some(d_ms)) = (warming_duration_ms(i), warming_duration_ms(d)) {
                if i_ms >= d_ms {
                    return None;
                }
            }
        }
        Some(Self {
            enabled: self.enabled,
            interval,
            duration,
        })
    }

    /// Listing form: `disabled`, or `enabled
    /// (not applied \u{2014} no warming requests
    /// sent)` plus any usable timing, so a
    /// listing never claims warming this build
    /// does not send.
    pub fn label(&self) -> String {
        let Some(clean) = self.sanitized() else {
            return String::new();
        };
        if !clean.enabled {
            return "disabled".to_string();
        }
        let mut label = "enabled (not applied \u{2014} no warming requests sent)".to_string();
        if let Some(interval) = &clean.interval {
            label.push_str(&format!(", interval {interval}"));
        }
        if let Some(duration) = &clean.duration {
            label.push_str(&format!(", duration {duration}"));
        }
        label
    }
}

impl std::fmt::Debug for CacheWarming {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CacheWarming")
            .field("label", &self.label())
            .finish()
    }
}

/// Round 326: a usable warming duration — a
/// positive number (decimals allowed, as in
/// `4.5m`) plus `ms`/`s`/`m`/`h`/`d`, bounded
/// so a typo cannot ride.
pub fn usable_warming_duration(value: &str) -> bool {
    warming_duration_ms(value).is_some()
}

fn warming_duration_ms(value: &str) -> Option<f64> {
    if value.trim() != value || value.len() > 16 {
        return None;
    }
    let split = value
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let amount: f64 = number.parse().ok()?;
    let factor = match unit {
        "ms" => 1.0,
        "s" => 1_000.0,
        "m" => 60_000.0,
        "h" => 3_600_000.0,
        "d" => 86_400_000.0,
        _ => return None,
    };
    let ms = amount * factor;
    (amount.is_finite() && amount > 0.0 && ms.is_finite() && ms <= 2_147_483_647.0).then_some(ms)
}

/// Round 326: parse one warming value
/// (`false`/`true`/object). `prefix` names
/// the field in warnings (`warming` or
/// `settings.cache.warming`); values are
/// never echoed and the object `prompt` is
/// accepted only where `allow_prompt` (the
/// top level) and never stored. An enabled
/// value warns as not applied: warming
/// requests are billed and parked, so none
/// is sent. An unusable value warns and
/// overrides nothing (the caller keeps the
/// lower layer, as OpenCode falls back).
pub fn parse_warming_value(
    value: &Value,
    prefix: &str,
    allow_prompt: bool,
) -> (Option<CacheWarming>, Vec<String>) {
    let enabled_warning = || {
        vec![format!(
            "{prefix} enabled is not applied here \u{2014} warming requests are billed and parked, so none is sent"
        )]
    };
    match value {
        Value::Bool(false) => (
            Some(CacheWarming {
                enabled: false,
                interval: None,
                duration: None,
            }),
            Vec::new(),
        ),
        Value::Bool(true) => (
            Some(CacheWarming {
                enabled: true,
                interval: None,
                duration: None,
            }),
            enabled_warning(),
        ),
        Value::Object(obj) => {
            let mut problems = Vec::new();
            let mut warming = CacheWarming {
                enabled: true,
                interval: None,
                duration: None,
            };
            match obj.get("interval") {
                None => {}
                Some(Value::String(v)) if v == "auto" || usable_warming_duration(v) => {
                    warming.interval = Some(v.clone());
                }
                Some(_) => problems.push(format!(
                    "{prefix}.interval is not a usable duration or auto and was ignored"
                )),
            }
            match obj.get("duration") {
                None => {}
                Some(Value::String(v)) if usable_warming_duration(v) => {
                    warming.duration = Some(v.clone());
                }
                Some(_) => problems.push(format!(
                    "{prefix}.duration is not a usable duration and was ignored"
                )),
            }
            if obj.contains_key("prompt") && !allow_prompt {
                problems.push(format!(
                    "{prefix}.prompt is not applied here and was ignored"
                ));
            }
            for key in obj.keys() {
                if !matches!(key.as_str(), "prompt" | "interval" | "duration") {
                    if usable_body_key(key) {
                        problems.push(format!(
                            "{prefix}.{key} is not applied here and was ignored"
                        ));
                    } else {
                        problems.push(format!(
                            "{prefix} has a field that is not applied here and was ignored"
                        ));
                    }
                }
            }
            if warming.sanitized().is_none() {
                problems.push(format!(
                    "{prefix}.interval is not shorter than its duration and the setting was ignored"
                ));
                return (None, problems);
            }
            problems.extend(enabled_warning());
            (Some(warming), problems)
        }
        _ => (
            None,
            vec![format!(
                "{prefix} is not true, false or an object and was ignored"
            )],
        ),
    }
}

/// Round 326: parse provider/model
/// `settings.cache` (`ttl` plus `warming`).
/// Sibling keys warn by name as not applied,
/// values never echoed. The variant spelling
/// keeps using [`parse_cache_ttl`], where
/// `warming` warns as not applied (warming
/// is provider/model in OpenCode).
pub fn parse_cache_settings(
    settings: &serde_json::Map<String, Value>,
) -> (Option<String>, Option<CacheWarming>, Vec<String>) {
    let mut problems = Vec::new();
    let Some(cache) = settings.get("cache") else {
        return (None, None, problems);
    };
    let Some(cache) = cache.as_object() else {
        problems.push("settings.cache is not an object and was ignored".into());
        return (None, None, problems);
    };
    let ttl = match cache.get("ttl") {
        None => None,
        Some(Value::String(value)) if usable_cache_ttl(value) => Some(value.trim().to_string()),
        Some(_) => {
            problems.push(
                "settings.cache.ttl is not a usable duration (number + ms/s/m/h/d) and was ignored"
                    .into(),
            );
            None
        }
    };
    let warming = match cache.get("warming") {
        None => None,
        Some(value) => {
            let (warming, found) = parse_warming_value(value, "settings.cache.warming", false);
            problems.extend(found);
            warming
        }
    };
    for key in cache.keys() {
        if key != "ttl" && key != "warming" {
            if usable_body_key(key) {
                problems.push(format!(
                    "settings.cache.{key} is not applied here and was ignored"
                ));
            } else {
                problems.push(
                    "settings.cache has a field that is not applied here and was ignored".into(),
                );
            }
        }
    }
    (ttl, warming, problems)
}

/// Round 320: whether a `settings.reasoningEffort`
/// value is a level this client may send (the
/// standing minimal/low/medium/high/max set;
/// exact lowercase, never normalised).
pub fn usable_reasoning_effort(value: &str) -> bool {
    matches!(value.trim(), "minimal" | "low" | "medium" | "high" | "max") && value.trim() == value
}

/// Round 320: parse `settings.reasoningEffort`
/// from one provider/model `settings` object
/// (OpenCode Models docs, read 2026-12-18:
/// provider values first, model second, selected
/// variant last). An unusable value warns by
/// field name, value never echoed, and
/// overrides nothing.
pub fn parse_settings_reasoning_effort(
    settings: &serde_json::Map<String, Value>,
) -> (Option<String>, Vec<String>) {
    match settings.get("reasoningEffort") {
        None => (None, Vec::new()),
        Some(Value::String(value)) if usable_reasoning_effort(value) => {
            (Some(value.clone()), Vec::new())
        }
        Some(_) => (
            None,
            vec![
                "settings.reasoningEffort is not a usable level (minimal/low/medium/high/max) and was ignored"
                    .into(),
            ],
        ),
    }
}

/// Round 321: whether a `settings.textVerbosity`
/// value is a level this client may send (the
/// standing low/medium/high set; exact
/// lowercase, never normalised).
pub fn usable_text_verbosity(value: &str) -> bool {
    matches!(value, "low" | "medium" | "high")
}

/// Round 321: parse `textVerbosity` from one
/// provider/model `settings` (or v1 `options`)
/// object (OpenCode Models docs, read
/// 2026-12-18: V1 documents model
/// `options.textVerbosity`, V2 settings overlay
/// provider then model then selected variant).
/// An unusable value warns by field name, value
/// never echoed, and overrides nothing. The
/// caller rewrites the `settings.` prefix for
/// the v1 spelling, as with reasoning effort.
pub fn parse_settings_text_verbosity(
    settings: &serde_json::Map<String, Value>,
) -> (Option<String>, Vec<String>) {
    match settings.get("textVerbosity") {
        None => (None, Vec::new()),
        Some(Value::String(value)) if usable_text_verbosity(value) => {
            (Some(value.clone()), Vec::new())
        }
        Some(_) => (
            None,
            vec![
                "settings.textVerbosity is not a usable level (low/medium/high) and was ignored"
                    .into(),
            ],
        ),
    }
}

/// Round 329: whether a `settings.serviceTier`
/// value is a tier this client may send on the
/// OpenAI-Chat wire as `service_tier` (OpenAI
/// Chat Completions reference, read 2026-12-18:
/// `auto`/`default`/`flex`/`scale`/`priority`,
/// plus `fast` as the Fast-mode spelling the
/// response reports back as `priority`; unset
/// behaves as `auto`). Exact lowercase, never
/// normalised or remapped — `fast` is sent as
/// written, as OpenCode's tier variants name
/// the tier they ask for.
pub fn usable_service_tier(value: &str) -> bool {
    matches!(
        value,
        "auto" | "default" | "flex" | "scale" | "priority" | "fast"
    )
}

/// Round 329: parse `serviceTier` from one
/// provider/model/variant `settings` (or v1
/// `options`) object. Provider values first,
/// model second, selected variant last (the
/// standing settings overlay). An unusable
/// value warns by field name, value never
/// echoed, and overrides nothing. The caller
/// rewrites the `settings.` prefix for the v1
/// spelling, as with reasoning effort. A tier
/// can change what a turn costs (`priority`/
/// `fast` usually more, `flex` usually less),
/// so only trusted/user config may set one —
/// a project provider entry is ignored whole,
/// and no agent option exists for it, so a
/// checkout cannot raise a turn's billing.
pub fn parse_settings_service_tier(
    settings: &serde_json::Map<String, Value>,
) -> (Option<String>, Vec<String>) {
    match settings.get("serviceTier") {
        None => (None, Vec::new()),
        Some(Value::String(value)) if usable_service_tier(value) => {
            (Some(value.clone()), Vec::new())
        }
        Some(_) => (
            None,
            vec![
                "settings.serviceTier is not a usable tier (auto/default/flex/scale/priority/fast) and was ignored"
                    .into(),
            ],
        ),
    }
}

/// Round 330: parse `parallelToolCalls` from
/// one provider/model `settings` (or v1
/// `options`) object. Provider values first,
/// model second (the standing settings
/// overlay); a selected variant / agent /
/// flag / config turn value is explicit
/// sampling and wins over both. Only a JSON
/// boolean is usable. An unusable value warns
/// by field name, value never echoed, and
/// overrides nothing. The caller rewrites the
/// `settings.` prefix for the v1 spelling, as
/// with reasoning effort. Trusted/user config
/// only — a project provider entry is ignored
/// whole, so a checkout cannot change tool
/// behaviour.
pub fn parse_settings_parallel_tool_calls(
    settings: &serde_json::Map<String, Value>,
) -> (Option<bool>, Vec<String>) {
    match settings.get("parallelToolCalls") {
        None => (None, Vec::new()),
        Some(Value::Bool(value)) => (Some(*value), Vec::new()),
        Some(_) => (
            None,
            vec![
                "settings.parallelToolCalls is not a usable boolean (true/false) and was ignored"
                    .into(),
            ],
        ),
    }
}

/// Round 331: whether a temperature value is
/// one this client may send (the standing
/// OpenAI-compatible 0..=2 bound every surface
/// validates against).
pub fn usable_temperature(value: f32) -> bool {
    validate_temperature(value).is_ok()
}

/// Round 331: parse `temperature` from one
/// provider/model `settings` (or v1 `options`)
/// object. Provider values first, model second
/// (the standing settings overlay a selected
/// variant's own temperature already rides);
/// explicit turn/agent/flag/config sampling
/// wins over both. Only a finite JSON number
/// in 0..=2 is usable. An unusable value warns
/// by field name, value never echoed, and
/// overrides nothing. The caller rewrites the
/// `settings.` prefix for the v1 spelling, as
/// with reasoning effort. Trusted/user config
/// only \u{2014} a project provider entry is
/// ignored whole, so a checkout cannot change
/// how a turn samples.
pub fn parse_settings_temperature(
    settings: &serde_json::Map<String, Value>,
) -> (Option<f32>, Vec<String>) {
    match settings.get("temperature") {
        None => (None, Vec::new()),
        Some(value) => match value
            .as_f64()
            .filter(|n| n.is_finite())
            .map(|n| n as f32)
            .and_then(|n| validate_temperature(n).ok())
        {
            Some(value) => (Some(value), Vec::new()),
            None => (
                None,
                vec![
                    "settings.temperature is not a usable number from 0 to 2 and was ignored"
                        .into(),
                ],
            ),
        },
    }
}

/// Round 332: whether a top-p value is one
/// this client may send (the standing
/// OpenAI-compatible 0..=1 bound every
/// surface validates against).
pub fn usable_top_p(value: f32) -> bool {
    validate_top_p(value).is_ok()
}

/// Round 332: parse `topP` from one
/// provider/model `settings` (or v1
/// `options`) object. Provider values first,
/// model second (the standing settings
/// overlay a selected variant's own topP
/// already rides); explicit
/// turn/agent/flag/config sampling wins over
/// both. Only a finite JSON number in
/// 0..=1 is usable. An unusable value warns
/// by field name, value never echoed, and
/// overrides nothing. The caller rewrites
/// the `settings.` prefix for the v1
/// spelling, as with temperature.
/// Trusted/user config only \u{2014} a
/// project provider entry is ignored whole,
/// so a checkout cannot change how a turn
/// samples.
pub fn parse_settings_top_p(
    settings: &serde_json::Map<String, Value>,
) -> (Option<f32>, Vec<String>) {
    match settings.get("topP") {
        None => (None, Vec::new()),
        Some(value) => match value
            .as_f64()
            .filter(|n| n.is_finite())
            .map(|n| n as f32)
            .and_then(|n| validate_top_p(n).ok())
        {
            Some(value) => (Some(value), Vec::new()),
            None => (
                None,
                vec!["settings.topP is not a usable number from 0 to 1 and was ignored".into()],
            ),
        },
    }
}

/// Round 333: whether a penalty value is
/// one this client may send (the standing
/// OpenAI-compatible -2..=2 bound every
/// surface validates against).
pub fn usable_frequency_penalty(value: f32) -> bool {
    validate_frequency_penalty(value).is_ok()
}

/// Round 333: presence-penalty twin of
/// [`usable_frequency_penalty`].
pub fn usable_presence_penalty(value: f32) -> bool {
    validate_presence_penalty(value).is_ok()
}

/// Round 333: parse one penalty key from a
/// provider/model `settings` (or v1
/// `options`) object. Only a finite JSON
/// number in -2..=2 is usable; zero is a
/// real value (sent when configured, like
/// the turn-level penalty). An unusable
/// value warns by field name, value never
/// echoed, and overrides nothing.
fn parse_settings_penalty(
    settings: &serde_json::Map<String, Value>,
    key: &str,
    validate: fn(f32) -> Result<f32, String>,
) -> (Option<f32>, Vec<String>) {
    match settings.get(key) {
        None => (None, Vec::new()),
        Some(value) => match value
            .as_f64()
            .filter(|n| n.is_finite())
            .map(|n| n as f32)
            .and_then(|n| validate(n).ok())
        {
            Some(value) => (Some(value), Vec::new()),
            None => (
                None,
                vec![format!(
                    "settings.{key} is not a usable number from -2 to 2 and was ignored"
                )],
            ),
        },
    }
}

/// Round 333: parse `frequencyPenalty` from
/// one provider/model `settings` (or v1
/// `options`) object. Provider values
/// first, model second (the standing
/// settings overlay a selected variant's
/// own frequencyPenalty already rides);
/// explicit turn/agent/flag/config
/// sampling wins over both. Trusted/user
/// config only \u{2014} a project provider
/// entry is ignored whole, so a checkout
/// cannot change how a turn samples.
pub fn parse_settings_frequency_penalty(
    settings: &serde_json::Map<String, Value>,
) -> (Option<f32>, Vec<String>) {
    parse_settings_penalty(settings, "frequencyPenalty", validate_frequency_penalty)
}

/// Round 333: parse `presencePenalty`, the
/// presence twin of
/// [`parse_settings_frequency_penalty`].
pub fn parse_settings_presence_penalty(
    settings: &serde_json::Map<String, Value>,
) -> (Option<f32>, Vec<String>) {
    parse_settings_penalty(settings, "presencePenalty", validate_presence_penalty)
}

/// Round 334: whether a top-k value is one
/// this client may send (the standing
/// 1..=1000 bound every surface validates
/// against; zero is refused, unset spells
/// no field).
pub fn usable_top_k(value: u32) -> bool {
    validate_top_k(value).is_ok()
}

/// Round 334: whether a min-p value is one
/// this client may send (above 0, at most
/// 1; zero is refused, unset spells no
/// field).
pub fn usable_min_p(value: f32) -> bool {
    validate_min_p(value).is_ok()
}

/// Round 334: parse `topK` from one
/// provider/model `settings` (or v1
/// `options`) object. Provider values
/// first, model second (the standing
/// settings overlay a selected variant's
/// own topK already rides); explicit
/// turn/agent/flag/config sampling wins
/// over both. Only a JSON whole number
/// in 1..=1000 is usable \u{2014} a
/// fractional or string value warns by
/// field name, value never echoed, and
/// overrides nothing. Trusted/user
/// config only \u{2014} a project
/// provider entry is ignored whole, so
/// a checkout cannot change how a turn
/// samples. `top_k` is not in the OpenAI
/// spec; endpoints that accept it take
/// the Chat `top_k` field, a strict
/// endpoint may reject it, which is why
/// it is opt-in only.
pub fn parse_settings_top_k(
    settings: &serde_json::Map<String, Value>,
) -> (Option<u32>, Vec<String>) {
    match settings.get("topK") {
        None => (None, Vec::new()),
        Some(value) => match value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .and_then(|n| validate_top_k(n).ok())
        {
            Some(value) => (Some(value), Vec::new()),
            None => (
                None,
                vec![
                    "settings.topK is not a usable whole number from 1 to 1000 and was ignored"
                        .into(),
                ],
            ),
        },
    }
}

/// Round 334: parse `minP` from one
/// provider/model `settings` (or v1
/// `options`) object, the min-p twin of
/// [`parse_settings_top_k`]. Only a
/// finite JSON number above 0 and at
/// most 1 is usable; zero warns (it
/// would disable the floor, which unset
/// already spells) and overrides
/// nothing.
pub fn parse_settings_min_p(
    settings: &serde_json::Map<String, Value>,
) -> (Option<f32>, Vec<String>) {
    match settings.get("minP") {
        None => (None, Vec::new()),
        Some(value) => match value
            .as_f64()
            .filter(|n| n.is_finite())
            .map(|n| n as f32)
            .and_then(|n| validate_min_p(n).ok())
        {
            Some(value) => (Some(value), Vec::new()),
            None => (
                None,
                vec![
                    "settings.minP is not a usable number above 0 and at most 1 and was ignored"
                        .into(),
                ],
            ),
        },
    }
}

/// Round 335: whether a seed value is one
/// this client may send (the standing
/// 0..=2^31-1 bound every surface validates
/// against; zero is a real seed, unset
/// spells no field).
pub fn usable_seed(value: i64) -> bool {
    validate_seed(value).is_ok()
}

/// Round 335: parse `seed` from one
/// provider/model `settings` (or v1
/// `options`) object. Provider values
/// first, model second (the standing
/// settings overlay a selected variant's
/// own seed already rides); explicit
/// turn/agent/flag/config sampling wins
/// over both. Only a JSON whole number
/// in 0..=2147483647 is usable \u{2014} a
/// fractional, negative or string value
/// warns by field name, value never
/// echoed, and overrides nothing.
/// Trusted/user config only \u{2014} a
/// project provider entry is ignored
/// whole, so a checkout cannot pin how
/// a turn samples. `seed` asks the
/// endpoint for best-effort deterministic
/// sampling; determinism is not
/// guaranteed, and an endpoint without
/// seed support may ignore or reject it,
/// which is why it is opt-in only.
pub fn parse_settings_seed(
    settings: &serde_json::Map<String, Value>,
) -> (Option<i64>, Vec<String>) {
    match settings.get("seed") {
        None => (None, Vec::new()),
        Some(value) => match value
            .as_i64()
            .and_then(|n| validate_seed(n).ok())
        {
            Some(value) => (Some(value), Vec::new()),
            None => (
                None,
                vec![
                    "settings.seed is not a usable whole number from 0 to 2147483647 and was ignored"
                        .into(),
                ],
            ),
        },
    }
}

/// Round 336: whether a max-tokens value
/// is one this client may send (the
/// standing 1..=1000000 bound every
/// surface validates against; zero
/// would forbid any reply, unset
/// spells no field).
pub fn usable_max_tokens(value: u32) -> bool {
    validate_max_output_tokens(value).is_ok()
}

/// Round 336: parse `maxTokens` from one
/// provider/model `settings` (or v1
/// `options`) object. Provider values
/// first, model second (the standing
/// settings overlay a selected
/// variant's own maxTokens already
/// rides); explicit turn/agent/flag/
/// config sampling wins over both, and
/// a declared `limit.output` still caps
/// the filled value on the wire. Only
/// a JSON whole number in
/// 1..=1000000 is usable \u{2014} a
/// fractional, zero or string value
/// warns by field name, value never
/// echoed, and overrides nothing.
/// Trusted/user config only \u{2014} a
/// project provider entry is ignored
/// whole, so a checkout cannot cap (or
/// raise) how much a turn may spend.
/// `maxTokens` is the semantic
/// output-token limit; it is sent as
/// the Chat `max_tokens` field (or
/// `max_completion_tokens` when
/// `compatibility.maxTokensField`
/// names that spelling).
pub fn parse_settings_max_tokens(
    settings: &serde_json::Map<String, Value>,
) -> (Option<u32>, Vec<String>) {
    match settings.get("maxTokens") {
        None => (None, Vec::new()),
        Some(value) => match value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .and_then(|n| validate_max_output_tokens(n).ok())
        {
            Some(value) => (Some(value), Vec::new()),
            None => (
                None,
                vec![
                    "settings.maxTokens is not a usable whole number from 1 to 1000000 and was ignored"
                        .into(),
                ],
            ),
        },
    }
}

/// Round 337: whether stop sequences are
/// usable on the wire (the standing
/// 1..=4 sequences, each non-empty and
/// bounded, no duplicates — see
/// [`validate_stop_sequences`]).
pub fn usable_stop_sequences(values: &[String]) -> bool {
    validate_stop_sequences(values).is_ok()
}

/// Round 337: parse `stopSequences` (or
/// the Chat spelling `stop`) from one
/// provider/model `settings` (or v1
/// `options`) object. Provider values
/// first, model second (the standing
/// settings overlay a selected variant's
/// own stop already rides); explicit
/// turn/agent/flag/config sampling wins
/// over both. Only an array of 1..=4
/// usable sequences applies — anything
/// else warns by field name, values
/// never echoed (a sequence is user
/// text), and overrides nothing.
/// Trusted/user config only — a project
/// provider entry is ignored whole, so
/// a checkout cannot truncate replies.
/// Sent as the Chat `stop` field; the
/// endpoint decides whether it halts
/// and whether the sequence is excluded.
pub fn parse_settings_stop_sequences(
    settings: &serde_json::Map<String, Value>,
) -> (Option<Vec<String>>, Vec<String>) {
    let (key, value) = match settings.get("stopSequences") {
        Some(value) => ("stopSequences", value),
        None => match settings.get("stop") {
            Some(value) => ("stop", value),
            None => return (None, Vec::new()),
        },
    };
    let sequences: Option<Vec<String>> = match value {
        Value::Array(items) => items
            .iter()
            .map(|item| item.as_str().map(str::to_string))
            .collect(),
        _ => None,
    };
    match sequences.and_then(|seq| validate_stop_sequences(&seq).ok()) {
        Some(seq) => (Some(seq), Vec::new()),
        None => (
            None,
            vec![format!(
                "settings.{key} is not a usable list of 1 to 4 stop sequences and was ignored"
            )],
        ),
    }
}

/// Round 339: bounds for a provider/model
/// `json_schema` response-format default. A
/// schema is a document, so it is capped like a
/// configured `body`: 16 KiB serialized, 16
/// levels deep, 512 nodes. Anything larger
/// warns by field name and applies nothing.
pub const MAX_RESPONSE_SCHEMA_BYTES: usize = 16 * 1024;
pub const MAX_RESPONSE_SCHEMA_DEPTH: usize = 16;
pub const MAX_RESPONSE_SCHEMA_NODES: usize = 512;

fn response_schema_value_usable(value: &Value, depth: usize, nodes: &mut usize) -> bool {
    *nodes += 1;
    if *nodes > MAX_RESPONSE_SCHEMA_NODES || depth > MAX_RESPONSE_SCHEMA_DEPTH {
        return false;
    }
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => true,
        Value::String(text) => text.chars().count() <= 4096 && !text.contains('\0'),
        Value::Array(items) => items
            .iter()
            .all(|item| response_schema_value_usable(item, depth + 1, nodes)),
        Value::Object(map) => map.iter().all(|(key, item)| {
            key.chars().count() <= 256
                && !key.contains('\0')
                // An external $ref would ask the
                // endpoint to fetch a document this
                // client never vetted; only local
                // fragment refs ride.
                && (key != "$ref" || item.as_str().is_some_and(|r| r.starts_with('#')))
                && response_schema_value_usable(item, depth + 1, nodes)
        }),
    }
}

/// Round 339: whether a stored wire
/// `response_format` object is the exact
/// documented Chat `json_schema` shape this
/// client may send: outer keys exactly
/// `type`/`json_schema`, inner keys only
/// `name`/`description`/`schema`/`strict`,
/// a 1-64 char `[A-Za-z0-9_-]` name, a bounded
/// description, `strict` boolean or null, and
/// a bounded object schema with no external
/// `$ref`. The provider still validates its
/// own schema subset and may reject keywords
/// it does not support; nothing here claims
/// the reply will validate locally.
pub fn usable_response_schema(value: &Value) -> bool {
    let Some(outer) = value.as_object() else {
        return false;
    };
    if outer.len() != 2 || outer.get("type").and_then(Value::as_str) != Some("json_schema") {
        return false;
    }
    let Some(inner) = outer.get("json_schema").and_then(Value::as_object) else {
        return false;
    };
    if inner.is_empty()
        || !inner
            .keys()
            .all(|k| matches!(k.as_str(), "name" | "description" | "schema" | "strict"))
    {
        return false;
    }
    let Some(name) = inner.get("name").and_then(Value::as_str) else {
        return false;
    };
    if name.is_empty()
        || name.len() > 64
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return false;
    }
    match inner.get("description") {
        None => {}
        Some(Value::String(text)) if text.chars().count() <= 1024 && !text.contains('\0') => {}
        Some(_) => return false,
    }
    match inner.get("strict") {
        None | Some(Value::Null) | Some(Value::Bool(_)) => {}
        Some(_) => return false,
    }
    let Some(schema) = inner.get("schema") else {
        return false;
    };
    if !schema.is_object() {
        return false;
    }
    if serde_json::to_string(value).map_or(true, |text| text.len() > MAX_RESPONSE_SCHEMA_BYTES) {
        return false;
    }
    let mut nodes = 0;
    response_schema_value_usable(schema, 0, &mut nodes)
}

/// Round 339: whether a provider/model
/// response-format default pair may apply:
/// `text`/`json` with no schema object, or
/// `json_schema` with a usable one. A stray
/// schema beside text/json, or a schema
/// label with no usable object, applies
/// nothing (never half-applied).
pub fn usable_response_format_default(format: Option<&str>, schema: Option<&Value>) -> bool {
    match (format, schema) {
        (Some("text" | "json"), None) => true,
        (Some("json_schema"), Some(value)) => usable_response_schema(value),
        _ => false,
    }
}

/// Round 339: the wire `response_format`
/// object for a usable provider/model
/// default pair, or `None`.
pub fn response_format_wire(format: Option<&str>, schema: Option<&Value>) -> Option<Value> {
    if !usable_response_format_default(format, schema) {
        return None;
    }
    match format {
        Some("text") => Some(json!({ "type": "text" })),
        Some("json") => Some(json!({ "type": "json_object" })),
        Some("json_schema") => schema.cloned(),
        _ => None,
    }
}

/// Round 338/339: whether a response-format
/// value is one this client may send (the
/// standing text/json spellings every
/// surface validates against; unset spells
/// no field). `json_schema` is deliberately
/// not in this set: it is only a
/// provider/model default paired with a
/// validated schema object (see
/// [`usable_response_format_default`]),
/// never a flag/agent/variant value.
pub fn usable_response_format(value: &str) -> bool {
    matches!(value, "text" | "json")
}

/// Round 338/339: parse `responseFormat` (or
/// the Chat spelling `response_format`)
/// from one provider/model `settings` (or
/// v1 `options`) object. Provider values
/// first, model second; explicit
/// turn/agent/flag/config sampling wins
/// over both. A string `text`/`json` (the
/// Chat `json_object` spelling
/// canonicalises to `json`, as agent
/// options already do), an object naming
/// only `{"type": …}` with one of those
/// values, or (round 339) the exact
/// documented `json_schema` object shape
/// applies; every other value warns by
/// field name, value never echoed, and
/// overrides nothing. Trusted/user config
/// only — a project provider entry is
/// ignored whole, so a checkout cannot
/// reshape replies. Sent as the Chat
/// `response_format` object; internal
/// prose jobs (titles, summaries) never
/// carry the default, and listings name
/// only `json_schema`, never the schema,
/// its name, or its description.
pub fn parse_settings_response_format(
    settings: &serde_json::Map<String, Value>,
) -> (Option<String>, Option<Value>, Vec<String>) {
    let (key, value) = match settings.get("responseFormat") {
        Some(value) => ("responseFormat", value),
        None => match settings.get("response_format") {
            Some(value) => ("response_format", value),
            None => return (None, None, Vec::new()),
        },
    };
    let canonical = |text: &str| match text {
        "text" => Some("text".to_string()),
        "json" | "json_object" => Some("json".to_string()),
        _ => None,
    };
    let parsed: Option<(String, Option<Value>)> = match value {
        Value::String(text) => canonical(text).map(|v| (v, None)),
        Value::Object(map) if map.len() == 1 => map
            .get("type")
            .and_then(Value::as_str)
            .and_then(canonical)
            .map(|v| (v, None)),
        Value::Object(_) if usable_response_schema(value) => {
            Some(("json_schema".to_string(), Some(value.clone())))
        }
        _ => None,
    };
    match parsed {
        Some((value, schema)) => (Some(value), schema, Vec::new()),
        None => (
            None,
            None,
            vec![format!(
                "settings.{key} is not a usable response format (text/json/json_schema) and was ignored"
            )],
        ),
    }
}

/// Round 338: whether a tool-choice value
/// is one this client may send (the
/// standing auto/none/required spellings;
/// unset keeps the pre-existing `auto`
/// beside offered tools). Round 340 adds
/// the label `tool` for the specific-tool
/// default, which is only usable paired
/// with a validated name (see
/// [`usable_tool_choice_default`]) and is
/// never a turn/agent/flag value.
pub fn usable_tool_choice(value: &str) -> bool {
    matches!(value, "auto" | "none" | "required" | "tool")
}

/// Round 340: a usable specific-tool name —
/// the plain function-name shape endpoints
/// accept (letters, digits, `_`, `-`),
/// bounded so a config cannot smuggle a
/// payload into every request. The name is
/// never listed or debugged; listings name
/// only the label `tool`.
pub fn usable_tool_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// Round 340: whether a stored tool-choice
/// default pair may apply — a string
/// choice carries no name, and the `tool`
/// label needs exactly one usable name.
pub fn usable_tool_choice_default(choice: Option<&str>, name: Option<&str>) -> bool {
    match (choice, name) {
        (Some("auto" | "none" | "required"), None) => true,
        (Some("tool"), Some(name)) => usable_tool_name(name),
        _ => false,
    }
}

/// Round 338/340: parse `toolChoice` (or
/// the Chat spelling `tool_choice`) from
/// one provider/model `settings` (or v1
/// `options`) object, the tool-choice
/// twin of [`parse_settings_response_format`].
/// The strings `auto`/`none`/`required`
/// apply as before, and (round 340) the
/// exact specific-tool objects apply too:
/// the AI-SDK shape
/// `{"type": "tool", "toolName": "..."}`
/// and the Chat shape
/// `{"type": "function", "function":
/// {"name": "..."}}`, each with no extra
/// keys and a usable name. The stored
/// pair is the label `tool` plus the
/// name; listings name the label only.
/// Every other value warns by field name,
/// value never echoed, and overrides
/// nothing. Trusted/user config only, so
/// a checkout cannot force or forbid tool
/// calls. Sent as the Chat `tool_choice`
/// only beside tools actually present in
/// the final body; the specific-tool form
/// additionally only when that named tool
/// is among them and only on a turn's
/// opening call (last message from the
/// user), so it cannot force a tool loop
/// or resurrect a withheld tool — after
/// tool results the standing `auto`
/// returns and the turn can finish.
pub fn parse_settings_tool_choice(
    settings: &serde_json::Map<String, Value>,
) -> (Option<String>, Option<String>, Vec<String>) {
    let (key, value) = match settings.get("toolChoice") {
        Some(value) => ("toolChoice", value),
        None => match settings.get("tool_choice") {
            Some(value) => ("tool_choice", value),
            None => return (None, None, Vec::new()),
        },
    };
    let parsed: Option<(String, Option<String>)> = match value {
        Value::String(text) if matches!(text.as_str(), "auto" | "none" | "required") => {
            Some((text.clone(), None))
        }
        Value::Object(map) if map.len() == 2 => {
            let name = match (
                map.get("type").and_then(Value::as_str),
                map.get("toolName").and_then(Value::as_str),
                map.get("function").and_then(Value::as_object),
            ) {
                (Some("tool"), Some(name), None) => Some(name),
                (Some("function"), None, Some(function)) if function.len() == 1 => {
                    function.get("name").and_then(Value::as_str)
                }
                _ => None,
            };
            name.filter(|name| usable_tool_name(name))
                .map(|name| ("tool".to_string(), Some(name.to_string())))
        }
        _ => None,
    };
    match parsed {
        Some((choice, name)) => (Some(choice), name, Vec::new()),
        None => (
            None,
            None,
            vec![format!(
                "settings.{key} is not a usable tool choice (auto/none/required/tool) and was ignored"
            )],
        ),
    }
}

/// Round 323: whether a `settings.encoding`
/// value is one this client may send (OpenCode
/// Providers docs, read 2026-12-18:
/// `settings.encoding` compresses HTTP request
/// bodies with `"zstd"` or `"gzip"`, or sends
/// plain JSON with `"none"`; provider, model or
/// variant, most specific wins). Exact
/// lowercase, never normalised.
pub fn usable_encoding(value: &str) -> bool {
    matches!(value, "none" | "gzip" | "zstd")
}

/// Round 323: parse `settings.encoding` from one
/// provider/model/variant `settings` object. An
/// unusable value warns by field name, value
/// never echoed, and overrides nothing.
pub fn parse_settings_encoding(
    settings: &serde_json::Map<String, Value>,
) -> (Option<String>, Vec<String>) {
    match settings.get("encoding") {
        None => (None, Vec::new()),
        Some(Value::String(value)) if usable_encoding(value) => (Some(value.clone()), Vec::new()),
        Some(_) => (
            None,
            vec![
                "settings.encoding is not a usable encoding (none/gzip/zstd) and was ignored"
                    .into(),
            ],
        ),
    }
}

/// Round 324: whether a `settings.transport`
/// value is one this client recognises
/// (OpenCode Providers docs, read 2026-12-18:
/// provider `settings.transport: "websocket"`
/// enables the session WebSocket, `"http"`
/// disables it; `"websocket"` on a route
/// without a WebSocket channel logs a warning
/// and falls back to HTTP). Exact lowercase,
/// never normalised. Provider-wide only, like
/// the timeouts — a model/variant spelling
/// still warns as not applied.
pub fn usable_transport(value: &str) -> bool {
    matches!(value, "http" | "websocket")
}

/// Round 324: parse `settings.transport` from
/// one provider `settings` object. `"http"`
/// applies exactly — this client is HTTP, so
/// requests stay byte-identical. `"websocket"`
/// is carried so listings/import name it, and
/// warns by name: this OpenAI-Chat client has
/// no WebSocket channel for any route, so
/// requests fall back to HTTP (OpenCode's own
/// stated fallback), never silently and never
/// claimed as a WebSocket. Any other value
/// warns by field name, value never echoed,
/// and overrides nothing.
pub fn parse_settings_transport(
    settings: &serde_json::Map<String, Value>,
) -> (Option<String>, Vec<String>) {
    match settings.get("transport") {
        None => (None, Vec::new()),
        Some(Value::String(value)) if value == "http" => (Some(value.clone()), Vec::new()),
        Some(Value::String(value)) if value == "websocket" => (
            Some(value.clone()),
            vec![
                "settings.transport websocket is not applied here — no WebSocket channel for this route; requests fall back to HTTP"
                    .into(),
            ],
        ),
        Some(_) => (
            None,
            vec![
                "settings.transport is not a usable transport (http/websocket) and was ignored"
                    .into(),
            ],
        ),
    }
}

/// Round 325: whether a `settings.compaction`
/// type is one this client recognises
/// (OpenCode Compaction/Config docs, read
/// 2026-12-18: provider or model
/// `settings.compaction: {type: "native" |
/// "summary"}`, a model setting overriding the
/// provider setting; `summary` is OpenCode's
/// own local summary, `native` is the
/// provider's compaction endpoint, supported
/// for OpenAI Responses models). Exact
/// lowercase, never normalised.
pub fn usable_compaction_type(value: &str) -> bool {
    matches!(value, "summary" | "native")
}

/// Round 325: listing form for a compaction
/// type — `summary`, or `native (falls back
/// to summary)` so a listing never claims a
/// provider compaction endpoint this
/// OpenAI-Chat client does not call.
pub fn compaction_type_label(value: Option<&str>) -> String {
    match value {
        Some("summary") => "summary".to_string(),
        Some("native") => "native (falls back to summary)".to_string(),
        _ => String::new(),
    }
}

/// Round 325: parse `settings.compaction`
/// from one provider/model `settings` object.
/// `summary` applies exactly — local summary
/// compaction is this client's only kind, so
/// requests and compaction stay as they are.
/// `native` is carried so listings/import
/// name it, and warns by name: this
/// OpenAI-Chat client has no Responses
/// compaction endpoint to call, so compaction
/// falls back to the local summary, never
/// silently and never claimed as native (and
/// no billed compaction request is sent).
/// Any other shape/value warns by field name,
/// value never echoed, and overrides
/// nothing. Sibling keys warn as not applied.
pub fn parse_settings_compaction(
    settings: &serde_json::Map<String, Value>,
) -> (Option<String>, Vec<String>) {
    let Some(compaction) = settings.get("compaction") else {
        return (None, Vec::new());
    };
    let Some(compaction) = compaction.as_object() else {
        return (
            None,
            vec!["settings.compaction is not an object and was ignored".into()],
        );
    };
    let mut problems = Vec::new();
    let parsed = match compaction.get("type") {
        None => {
            problems.push("settings.compaction has no type and was ignored".into());
            None
        }
        Some(Value::String(value)) if value == "summary" => Some(value.clone()),
        Some(Value::String(value)) if value == "native" => {
            problems.push(
                "settings.compaction.type native is not applied here — no provider compaction endpoint for this route; compaction falls back to the local summary"
                    .into(),
            );
            Some(value.clone())
        }
        Some(_) => {
            problems.push(
                "settings.compaction.type is not a usable type (summary/native) and was ignored"
                    .into(),
            );
            None
        }
    };
    for key in compaction.keys() {
        if key != "type" {
            if usable_body_key(key) {
                problems.push(format!(
                    "settings.compaction.{key} is not applied here and was ignored"
                ));
            } else {
                problems.push(
                    "settings.compaction has a field that is not applied here and was ignored"
                        .into(),
                );
            }
        }
    }
    (parsed, problems)
}

/// Round 323: encode one JSON request body for
/// the wire. `none`/unset returns the bytes
/// unchanged with no header (byte-identical to
/// the standing plain-JSON request); `gzip`
/// returns a real DEFLATE-compressed gzip member
/// (fixed-Huffman LZ77, std-only — no new
/// dependency for one transport knob); `zstd`
/// returns a valid zstd frame whose blocks are
/// stored, not entropy-coded, so it satisfies
/// an endpoint that requires the encoding but
/// does not shrink the body in this build (a
/// stated limit, never claimed as compression).
/// The second value is the `Content-Encoding`
/// header value to send, if any.
pub fn encode_request_body(encoding: Option<&str>, body: &[u8]) -> (Vec<u8>, Option<&'static str>) {
    match encoding {
        Some("gzip") => (gzip_encode(body), Some("gzip")),
        Some("zstd") => (zstd_encode(body), Some("zstd")),
        _ => (body.to_vec(), None),
    }
}

/// Round 323: the `Content-Encoding` header
/// map for an encoded body (empty for plain
/// JSON, so unset/`none` sends no such header).
fn content_encoding_headers(encoding: Option<&'static str>) -> reqwest::header::HeaderMap {
    let mut headers = reqwest::header::HeaderMap::new();
    if let Some(encoding) = encoding {
        headers.insert(
            reqwest::header::CONTENT_ENCODING,
            reqwest::header::HeaderValue::from_static(encoding),
        );
    }
    headers
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    bits: u32,
}

impl BitWriter {
    fn write_bits(&mut self, value: u32, count: u32) {
        self.acc |= value << self.bits;
        self.bits += count;
        while self.bits >= 8 {
            self.out.push((self.acc & 0xff) as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }
    /// Huffman codes are packed most-significant
    /// bit first (RFC 1951 §3.1.1), unlike the
    /// extra-bits fields above.
    fn write_code(&mut self, code: u32, count: u32) {
        self.write_bits(code.reverse_bits() >> (32 - count), count);
    }
    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push((self.acc & 0xff) as u8);
        }
        self.out
    }
}

fn fixed_literal_code(symbol: u16) -> (u32, u32) {
    match symbol {
        0..=143 => (0x30 + u32::from(symbol), 8),
        144..=255 => (0x190 + u32::from(symbol - 144), 9),
        256..=279 => (u32::from(symbol - 256), 7),
        _ => (0xc0 + u32::from(symbol - 280), 8),
    }
}

const LENGTH_BASE: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// Round 323: gzip member (RFC 1952) around one
/// fixed-Huffman DEFLATE block (RFC 1951) with
/// greedy hash-chain LZ77 matching. Request
/// bodies are JSON text, which this compresses
/// well; no dynamic table is built.
fn gzip_encode(data: &[u8]) -> Vec<u8> {
    let mut writer = BitWriter {
        out: Vec::with_capacity(data.len() / 2 + 64),
        acc: 0,
        bits: 0,
    };
    writer.write_bits(1, 1); // BFINAL
    writer.write_bits(0b01, 2); // BTYPE: fixed Huffman
    const HASH_BITS: u32 = 15;
    const HASH_SIZE: usize = 1 << HASH_BITS;
    let hash = |i: usize| -> usize {
        let v = (u32::from(data[i]) << 16) ^ (u32::from(data[i + 1]) << 8) ^ u32::from(data[i + 2]);
        ((v.wrapping_mul(0x9e37_79b1)) >> (32 - HASH_BITS)) as usize
    };
    let mut head = vec![usize::MAX; HASH_SIZE];
    let mut prev = vec![usize::MAX; data.len()];
    let mut i = 0usize;
    while i < data.len() {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if i + 3 <= data.len() {
            let mut candidate = head[hash(i)];
            let mut chain = 0;
            while candidate != usize::MAX && i - candidate <= 32768 && chain < 32 {
                let max_len = (data.len() - i).min(258);
                let mut len = 0usize;
                while len < max_len && data[candidate + len] == data[i + len] {
                    len += 1;
                }
                if len >= 3 && len > best_len {
                    best_len = len;
                    best_dist = i - candidate;
                    if len >= max_len {
                        break;
                    }
                }
                candidate = prev[candidate];
                chain += 1;
            }
        }
        if best_len >= 3 {
            let slot = LENGTH_BASE
                .iter()
                .rposition(|&base| base <= best_len)
                .unwrap_or(0);
            let (code, bits) = fixed_literal_code(257 + slot as u16);
            writer.write_code(code, bits);
            if LENGTH_EXTRA[slot] > 0 {
                writer.write_bits((best_len - LENGTH_BASE[slot]) as u32, LENGTH_EXTRA[slot]);
            }
            let dslot = DIST_BASE
                .iter()
                .rposition(|&base| base <= best_dist)
                .unwrap_or(0);
            writer.write_code(dslot as u32, 5);
            if DIST_EXTRA[dslot] > 0 {
                writer.write_bits((best_dist - DIST_BASE[dslot]) as u32, DIST_EXTRA[dslot]);
            }
            for (j, slot_prev) in prev.iter_mut().enumerate().skip(i).take(best_len) {
                if j + 3 <= data.len() {
                    let h = hash(j);
                    *slot_prev = head[h];
                    head[h] = j;
                }
            }
            i += best_len;
        } else {
            let (code, bits) = fixed_literal_code(u16::from(data[i]));
            writer.write_code(code, bits);
            if i + 3 <= data.len() {
                let h = hash(i);
                prev[i] = head[h];
                head[h] = i;
            }
            i += 1;
        }
    }
    let (code, bits) = fixed_literal_code(256);
    writer.write_code(code, bits);
    let deflate = writer.finish();
    let mut out = Vec::with_capacity(deflate.len() + 18);
    out.extend_from_slice(&[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff]);
    out.extend_from_slice(&deflate);
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

/// Round 323: one zstd frame (RFC 8878) with
/// raw (stored) blocks of at most 128 KiB, a
/// 4-byte frame content size and an 8 MiB
/// window descriptor. Valid for any conforming
/// decoder; not entropy-coded, so the frame is
/// a few bytes larger than the body — see
/// [`encode_request_body`] for the stated limit.
fn zstd_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    out.extend_from_slice(&[0x28, 0xb5, 0x2f, 0xfd]);
    out.push(0x80); // frame header: 4-byte content size, window descriptor follows
    out.push(0x68); // window descriptor: 8 MiB window
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    if data.is_empty() {
        out.extend_from_slice(&1u32.to_le_bytes()[..3]);
        return out;
    }
    let mut offset = 0usize;
    while offset < data.len() {
        let chunk = &data[offset..(offset + 131_072).min(data.len())];
        let last = u32::from(offset + chunk.len() == data.len());
        let header = last | ((chunk.len() as u32) << 3); // raw block type 0
        out.extend_from_slice(&header.to_le_bytes()[..3]);
        out.extend_from_slice(chunk);
        offset += chunk.len();
    }
    out
}

/// Parse one OpenCode timeout value (round 309):
/// `false` disables, a whole in-range millisecond
/// count limits, anything else is unusable and the
/// caller warns by field name without echoing it.
pub fn parse_provider_timeout(value: &Value) -> Option<ProviderTimeout> {
    let parsed = match value {
        Value::Bool(false) => ProviderTimeout::Disabled,
        Value::Number(number) => ProviderTimeout::Ms(number.as_u64()?),
        _ => return None,
    };
    parsed.is_usable().then_some(parsed)
}

/// A known provider endpoint. `api_key_env` names the environment variable
/// the API key is read from when no explicit key is supplied.
#[derive(Clone, Serialize, Deserialize)]
pub struct ProviderPreset {
    pub id: String,
    pub name: String,
    /// Base URL *without* a trailing slash, e.g. `https://opencode.ai/zen/v1`.
    /// Empty for the `custom` preset until the user fills it in.
    pub base_url: String,
    pub api_key_env: Option<String>,
    /// Round 299: ordered fallback credential
    /// variable names (OpenCode `env` array entries
    /// after the first). Resolution walks
    /// `api_key_env` then these, first set
    /// non-empty wins, at use time — a variable
    /// set after config load still counts, and
    /// names only ever reach listing surfaces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub api_key_env_fallbacks: Vec<String>,
    /// Static fallback model list for the picker, used before (or instead
    /// of) a live `GET /models`. Empty where we do not hard-code model ids.
    #[serde(default)]
    pub models: Vec<ModelInfo>,
    /// Extra request headers from config (round 226).
    /// Values may carry `{env:NAME}` references,
    /// resolved when a client is built and never
    /// printed (names only on listing surfaces).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// Round 309: provider-wide request timeouts
    /// from trusted/user config (OpenCode
    /// `options`/`settings` timeout keys). Absent
    /// keeps the client's standing limits.
    #[serde(default, skip_serializing_if = "ProviderTimeouts::is_empty")]
    pub timeouts: ProviderTimeouts,
    /// Round 310: OpenCode `options.setCacheKey` /
    /// V2 `settings.setCacheKey`. `Some(true)` asks
    /// the client to always send a stable
    /// `prompt_cache_key`; `Some(false)` and absent
    /// send nothing (the standing behaviour — a
    /// stated deviation from OpenCode, which sets a
    /// key for designated providers unless disabled,
    /// kept so existing configs send byte-identical
    /// requests and strict endpoints never see an
    /// unasked field).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "setCacheKey"
    )]
    pub set_cache_key: Option<bool>,
    /// Round 311: OpenCode provider `body` — JSON
    /// fields merged into every chat/stream request
    /// body (gateway routing and the like), from
    /// trusted/user config only. Reserved keys
    /// (model/messages/stream/tools/tool_choice/
    /// parallel_tool_calls/prompt_cache_key) are
    /// refused at parse and again at send, a field
    /// the turn itself set always wins, values are
    /// never printed (names only on surfaces), and
    /// nothing is sent to Experiential Labs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub body: BTreeMap<String, Value>,
    /// Round 312: per-model `headers`/`body`
    /// overrides (OpenCode `models.<id>.*`),
    /// applied after the provider values above.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_request: BTreeMap<String, ModelRequestConfig>,
    /// Round 313: per-variant `headers`/`body`
    /// overrides (OpenCode
    /// `models.<id>.variants[].headers` / `.body`),
    /// model id -> variant name -> overrides,
    /// applied after provider and model values
    /// only when that variant is selected for the
    /// request. Derived from trusted/user config
    /// declarations in `resolve_provider`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant_request: BTreeMap<String, BTreeMap<String, ModelRequestConfig>>,
    /// Round 314: selectable model id -> wire
    /// model id (OpenCode `models.<id>.modelID`).
    /// The map key is what the user selects,
    /// stores in sessions and declares variants /
    /// per-model overrides against; the value is
    /// the only part sent as the request `model`.
    /// Trusted/user layers only; never applied
    /// for Experiential Labs (its exact free model
    /// identity cannot be remapped by config).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_wire_ids: BTreeMap<String, String>,
    /// Round 315: configured model metadata
    /// (OpenCode `models.<id>.name` / `.limit` /
    /// `.cost` / `.capabilities`), applied onto
    /// `models` in `resolve_provider` and keyed
    /// by exact selectable id for the client's
    /// capability guards. Trusted/user layers
    /// only; never applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_metadata: BTreeMap<String, ModelMetadata>,
    /// Round 317: provider-level `compatibility`
    /// (`reasoningField` / `maxTokensField`),
    /// applied to every model unless the model's
    /// own compatibility overrides a field.
    /// Trusted/user layers only; never applied
    /// for Experiential Labs.
    #[serde(default, skip_serializing_if = "ProviderCompatibility::is_empty")]
    pub compatibility: ProviderCompatibility,
    /// Round 319: provider `settings.cache.ttl`
    /// prompt-cache lifetime, applied to every
    /// model unless the model's (then the
    /// selected variant's) own ttl overrides it.
    /// Trusted/user layers only; never applied
    /// for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "cacheTtl")]
    pub cache_ttl: Option<String>,
    /// Round 320: provider
    /// `settings.reasoningEffort` default level,
    /// applied to every model unless the model's
    /// own level (then the turn's sampling /
    /// selected variant) overrides it. Trusted/
    /// user layers only; never applied for
    /// Experiential Labs (its low/high/max
    /// variants are chosen per turn, not reshaped
    /// by provider config).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "reasoningEffort"
    )]
    pub reasoning_effort: Option<String>,
    /// Round 321: provider
    /// `settings.textVerbosity` default level,
    /// applied to every model unless the model's
    /// own level (then the turn's sampling /
    /// selected variant) overrides it. Trusted/
    /// user layers only; never applied for
    /// Experiential Labs (its exact free route
    /// is not reshaped by provider config).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "textVerbosity"
    )]
    pub text_verbosity: Option<String>,
    /// Round 329: provider
    /// `settings.serviceTier` (or v1
    /// `options.serviceTier`), sent as the Chat
    /// `service_tier` field unless the model's
    /// own tier (then the selected variant's)
    /// overrides it. Trusted/user layers only —
    /// a tier can change turn cost, so a project
    /// checkout never sets one; never applied
    /// for Experiential Labs.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "serviceTier"
    )]
    pub service_tier: Option<String>,
    /// Round 330: provider
    /// `settings.parallelToolCalls` (or v1
    /// `options.parallelToolCalls`), sent as
    /// the Chat `parallel_tool_calls` field
    /// only when tools are present and the
    /// turn set none, unless the model's own
    /// value overrides it. Trusted/user layers
    /// only; never applied for Experiential
    /// Labs. Native spelling
    /// `parallel_tool_calls`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
    /// Round 331: provider
    /// `settings.temperature` (or v1
    /// `options.temperature`), sent as the Chat
    /// `temperature` field only when the turn
    /// set none, unless the model's own value
    /// overrides it. Trusted/user layers only;
    /// never applied for Experiential Labs.
    /// Native spelling `temperature`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Round 332: provider `settings.topP`
    /// (or v1 `options.topP`), sent as the
    /// Chat `top_p` field only when the turn
    /// set none, unless the model's own value
    /// overrides it. Trusted/user layers
    /// only; never applied for Experiential
    /// Labs. Native spelling `top_p`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    /// Round 333: provider
    /// `settings.frequencyPenalty` (or v1
    /// `options.frequencyPenalty`), sent as
    /// the Chat `frequency_penalty` field
    /// only when the turn set none, unless
    /// the model's own value overrides it.
    /// Trusted/user layers only; never
    /// applied for Experiential Labs.
    /// Native spelling `frequency_penalty`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f32>,
    /// Round 333: provider
    /// `settings.presencePenalty` (or v1
    /// `options.presencePenalty`), sent as
    /// the Chat `presence_penalty` field
    /// only when the turn set none, unless
    /// the model's own value overrides it.
    /// Trusted/user layers only; never
    /// applied for Experiential Labs.
    /// Native spelling `presence_penalty`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
    /// Round 334: provider `settings.topK`
    /// (or v1 `options.topK`), sent as the
    /// Chat `top_k` field only when the
    /// turn set none, unless the model's
    /// own value overrides it. Trusted/user
    /// layers only; never applied for
    /// Experiential Labs. Native spelling
    /// `top_k`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    /// Round 334: provider `settings.minP`
    /// (or v1 `options.minP`), sent as the
    /// Chat `min_p` field only when the
    /// turn set none, unless the model's
    /// own value overrides it. Trusted/user
    /// layers only; never applied for
    /// Experiential Labs. Native spelling
    /// `min_p`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f32>,
    /// Round 335: provider `settings.seed`
    /// (or v1 `options.seed`), sent as the
    /// Chat `seed` field only when the
    /// turn set none, unless the model's
    /// own value overrides it. Trusted/user
    /// layers only; never applied for
    /// Experiential Labs. Native spelling
    /// `seed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// Round 336: provider
    /// `settings.maxTokens` (or v1
    /// `options.maxTokens`), sent as the
    /// Chat `max_tokens` field only when
    /// the turn set none, unless the
    /// model's own value overrides it.
    /// Trusted/user layers only; never
    /// applied for Experiential Labs.
    /// Native spelling `max_tokens`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// Round 337: provider
    /// `settings.stopSequences` (or v1
    /// `options.stopSequences`, Chat
    /// spelling `stop`), sent as the Chat
    /// `stop` field only when the turn set
    /// none, unless the model's own value
    /// overrides it. Trusted/user layers
    /// only; never applied for
    /// Experiential Labs. Native spelling
    /// `stop_sequences`; listings name the
    /// count only, never the sequences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_sequences: Option<Vec<String>>,
    /// Round 338: provider
    /// `settings.responseFormat` (or v1
    /// `options.responseFormat`), sent as
    /// the Chat `response_format` object
    /// only when the turn set none, unless
    /// the model's own value overrides it.
    /// Trusted/user layers only; never
    /// applied for Experiential Labs.
    /// Native spelling `response_format`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
    /// Round 339: the validated wire
    /// `json_schema` object paired with
    /// `response_format: "json_schema"`.
    /// Never listed or debugged by value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_schema: Option<Value>,
    /// Round 338: provider
    /// `settings.toolChoice` (or v1
    /// `options.toolChoice`), sent as the
    /// Chat `tool_choice` only beside tools
    /// and only when the turn set none,
    /// unless the model's own value
    /// overrides it. Trusted/user layers
    /// only; never applied for Experiential
    /// Labs. Native spelling `tool_choice`;
    /// the specific-tool form stores the
    /// label `tool` here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<String>,
    /// Round 340: the validated name paired
    /// with `tool_choice: "tool"`. Native
    /// spelling `tool_choice_name`; never
    /// listed or debugged by value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice_name: Option<String>,
    /// Round 323: provider `settings.encoding`
    /// request-body encoding, applied to every
    /// model unless the model's own encoding
    /// (then the selected variant's) overrides
    /// it. Trusted/user layers only; never
    /// applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// Round 324: provider `settings.transport`
    /// (`http`/`websocket`), provider-wide.
    /// `http` applies exactly; `websocket` is
    /// carried for listings/import and falls
    /// back to HTTP with a warning (no
    /// WebSocket channel here). Trusted/user
    /// layers only; never applied for
    /// Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport: Option<String>,
    /// Round 325: provider
    /// `settings.compaction.type`
    /// (`summary`/`native`), applied to every
    /// model unless the model's own type
    /// overrides it. `summary` applies exactly
    /// (local summary compaction); `native` is
    /// carried for listings/import and falls
    /// back to the local summary with a warning
    /// (no Responses compaction endpoint here,
    /// no billed request sent). Trusted/user
    /// layers only; never applied for
    /// Experiential Labs.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "compactionType"
    )]
    pub compaction_type: Option<String>,
    /// Round 326: provider
    /// `settings.cache.warming`, applied to
    /// every model unless the model's own
    /// warming overrides it. `false` applies
    /// exactly; enabled is carried for
    /// listings/import and warned as not
    /// applied (billed warming requests are
    /// parked, none is sent). Trusted/user
    /// layers only; never applied for
    /// Experiential Labs.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "cacheWarming"
    )]
    pub cache_warming: Option<CacheWarming>,
}

impl ProviderPreset {
    /// Round 326: warming in force for one
    /// model \u{2014} the model's own
    /// `settings.cache.warming` wins over the
    /// provider value. Never for Experiential
    /// Labs (its route cannot be reshaped).
    pub fn cache_warming_for(&self, model: &str) -> Option<&CacheWarming> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(warming) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.cache_warming.as_ref())
            .filter(|w| w.sanitized().is_some())
        {
            return Some(warming);
        }
        self.cache_warming
            .as_ref()
            .filter(|w| w.sanitized().is_some())
    }

    /// Round 330: parallel-tool-calls default
    /// in force for one model — the model's own
    /// `settings.parallelToolCalls` wins over
    /// the provider value. Never for
    /// Experiential Labs.
    pub fn parallel_tool_calls_for(&self, model: &str) -> Option<bool> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.parallel_tool_calls)
        {
            return Some(value);
        }
        self.parallel_tool_calls
    }

    /// Round 331: temperature default in force
    /// for one model \u{2014} the model's own
    /// `settings.temperature` wins over the
    /// provider value. Never for Experiential
    /// Labs.
    pub fn temperature_for(&self, model: &str) -> Option<f32> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.temperature)
            .filter(|v| usable_temperature(*v))
        {
            return Some(value);
        }
        self.temperature.filter(|v| usable_temperature(*v))
    }

    /// Round 332: top-p default in force for
    /// one model \u{2014} the model's own
    /// `settings.topP` wins over the provider
    /// value. Never for Experiential Labs.
    pub fn top_p_for(&self, model: &str) -> Option<f32> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.top_p)
            .filter(|v| usable_top_p(*v))
        {
            return Some(value);
        }
        self.top_p.filter(|v| usable_top_p(*v))
    }

    /// Round 333: frequency-penalty default
    /// in force for one model \u{2014} the
    /// model's own `settings.frequencyPenalty`
    /// wins over the provider value. Never
    /// for Experiential Labs.
    pub fn frequency_penalty_for(&self, model: &str) -> Option<f32> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.frequency_penalty)
            .filter(|v| usable_frequency_penalty(*v))
        {
            return Some(value);
        }
        self.frequency_penalty
            .filter(|v| usable_frequency_penalty(*v))
    }

    /// Round 333: presence-penalty default
    /// in force for one model \u{2014} the
    /// model's own `settings.presencePenalty`
    /// wins over the provider value. Never
    /// for Experiential Labs.
    pub fn presence_penalty_for(&self, model: &str) -> Option<f32> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.presence_penalty)
            .filter(|v| usable_presence_penalty(*v))
        {
            return Some(value);
        }
        self.presence_penalty
            .filter(|v| usable_presence_penalty(*v))
    }

    /// Round 334: top-k default in force
    /// for one model \u{2014} the model's
    /// own `settings.topK` wins over the
    /// provider value. Never for
    /// Experiential Labs.
    pub fn top_k_for(&self, model: &str) -> Option<u32> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.top_k)
            .filter(|v| usable_top_k(*v))
        {
            return Some(value);
        }
        self.top_k.filter(|v| usable_top_k(*v))
    }

    /// Round 334: min-p default in force
    /// for one model \u{2014} the model's
    /// own `settings.minP` wins over the
    /// provider value. Never for
    /// Experiential Labs.
    pub fn min_p_for(&self, model: &str) -> Option<f32> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.min_p)
            .filter(|v| usable_min_p(*v))
        {
            return Some(value);
        }
        self.min_p.filter(|v| usable_min_p(*v))
    }

    /// Round 335: seed default in force
    /// for one model \u{2014} the model's
    /// own `settings.seed` wins over the
    /// provider value. Never for
    /// Experiential Labs.
    pub fn seed_for(&self, model: &str) -> Option<i64> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.seed)
            .filter(|v| usable_seed(*v))
        {
            return Some(value);
        }
        self.seed.filter(|v| usable_seed(*v))
    }

    /// Round 336: max-tokens default in
    /// force for one model \u{2014} the
    /// model's own `settings.maxTokens`
    /// wins over the provider value.
    /// Never for Experiential Labs.
    pub fn max_tokens_for(&self, model: &str) -> Option<u32> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.max_tokens)
            .filter(|v| usable_max_tokens(*v))
        {
            return Some(value);
        }
        self.max_tokens.filter(|v| usable_max_tokens(*v))
    }

    /// Round 337: stop-sequences default
    /// in force for one model — the
    /// model's own `settings.stopSequences`
    /// wins over the provider value.
    /// Never for Experiential Labs.
    pub fn stop_sequences_for(&self, model: &str) -> Option<Vec<String>> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.stop_sequences.as_ref())
            .filter(|v| usable_stop_sequences(v))
        {
            return Some(value.clone());
        }
        self.stop_sequences
            .as_ref()
            .filter(|v| usable_stop_sequences(v))
            .cloned()
    }

    /// Round 338: response-format default
    /// in force for one model — the
    /// model's own `settings.responseFormat`
    /// wins over the provider value.
    /// Never for Experiential Labs.
    pub fn response_format_for(&self, model: &str) -> Option<Value> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(metadata) = self.model_metadata.get(model) {
            if let Some(wire) = response_format_wire(
                metadata.response_format.as_deref(),
                metadata.response_schema.as_ref(),
            ) {
                return Some(wire);
            }
        }
        response_format_wire(
            self.response_format.as_deref(),
            self.response_schema.as_ref(),
        )
    }

    /// Round 338/340: tool-choice default
    /// label in force for one model — the
    /// model's own `settings.toolChoice`
    /// wins over the provider value; the
    /// specific-tool form labels as `tool`
    /// only. Never for Experiential Labs.
    pub fn tool_choice_for(&self, model: &str) -> Option<&str> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(metadata) = self.model_metadata.get(model) {
            if usable_tool_choice_default(
                metadata.tool_choice.as_deref(),
                metadata.tool_choice_name.as_deref(),
            ) {
                return metadata.tool_choice.as_deref();
            }
        }
        usable_tool_choice_default(
            self.tool_choice.as_deref(),
            self.tool_choice_name.as_deref(),
        )
        .then_some(self.tool_choice.as_deref())
        .flatten()
    }

    /// Round 325: compaction type in force for
    /// one model — the model's own
    /// `settings.compaction.type` wins over the
    /// provider value. Never for Experiential
    /// Labs (its route cannot be reshaped).
    pub fn compaction_type_for(&self, model: &str) -> Option<&str> {
        if self.id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(kind) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.compaction_type.as_deref())
            .filter(|v| usable_compaction_type(v))
        {
            return Some(kind);
        }
        self.compaction_type
            .as_deref()
            .filter(|v| usable_compaction_type(v))
    }
}

/// Round 311: `Debug` for a preset shows body and
/// header names only — values can be secrets and
/// must never reach a log or panic message.
impl std::fmt::Debug for ProviderPreset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderPreset")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("base_url", &self.base_url)
            .field("api_key_env", &self.api_key_env)
            .field("api_key_env_fallbacks", &self.api_key_env_fallbacks)
            .field("models", &self.models)
            .field("header_names", &self.headers.keys().collect::<Vec<_>>())
            .field("timeouts", &self.timeouts)
            .field("set_cache_key", &self.set_cache_key)
            .field("body_keys", &self.body.keys().collect::<Vec<_>>())
            .field("model_request", &model_request_labels(&self.model_request))
            .field(
                "variant_request",
                &variant_request_labels(&self.variant_request),
            )
            .field("model_wire_ids", &model_wire_labels(&self.model_wire_ids))
            .field(
                "model_metadata",
                &model_metadata_labels(&self.model_metadata),
            )
            .field("compatibility", &self.compatibility.label())
            .field("cache_ttl", &self.cache_ttl)
            .field("reasoning_effort", &self.reasoning_effort)
            .field("text_verbosity", &self.text_verbosity)
            .field("service_tier", &self.service_tier)
            .field("parallel_tool_calls", &self.parallel_tool_calls)
            .field("temperature", &self.temperature)
            .field("top_p", &self.top_p)
            .field("frequency_penalty", &self.frequency_penalty)
            .field("presence_penalty", &self.presence_penalty)
            .field("top_k", &self.top_k)
            .field("min_p", &self.min_p)
            .field("seed", &self.seed)
            .field("max_tokens", &self.max_tokens)
            .field(
                "stop_sequence_count",
                &self.stop_sequences.as_ref().map(Vec::len),
            )
            .field(
                "response_format",
                &usable_response_format_default(
                    self.response_format.as_deref(),
                    self.response_schema.as_ref(),
                )
                .then_some(self.response_format.as_deref())
                .flatten(),
            )
            .field(
                "tool_choice",
                &usable_tool_choice_default(
                    self.tool_choice.as_deref(),
                    self.tool_choice_name.as_deref(),
                )
                .then_some(self.tool_choice.as_deref())
                .flatten(),
            )
            .field("encoding", &self.encoding)
            .field("transport", &self.transport)
            .field("compaction_type", &self.compaction_type)
            .field("cache_warming", &self.cache_warming)
            .finish()
    }
}

/// Round 311: request-body fields a configured
/// provider `body` may never set — the turn owns
/// the model, history, streaming and tools, and
/// `parallel_tool_calls` / `prompt_cache_key` keep
/// their standing guards (never sent to
/// Experiential Labs; cache key derived only).
pub const RESERVED_BODY_KEYS: &[&str] = &[
    "model",
    "messages",
    "stream",
    "stream_options",
    "tools",
    "tool_choice",
    "parallel_tool_calls",
    "prompt_cache_key",
];

/// Round 311: bounds for a configured provider
/// `body` — at most 32 fields, nesting 8 deep,
/// 16 KiB serialized. A gateway routing object
/// fits easily; a config cannot smuggle a second
/// prompt or an unbounded payload into every
/// request.
pub const MAX_BODY_KEYS: usize = 32;
pub const MAX_BODY_BYTES: usize = 16 * 1024;
const MAX_BODY_DEPTH: usize = 8;

fn body_value_depth(value: &Value) -> usize {
    match value {
        Value::Array(items) => 1 + items.iter().map(body_value_depth).max().unwrap_or(0),
        Value::Object(map) => 1 + map.values().map(body_value_depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// Round 311: whether a `body` field name is safe
/// to carry and to name on a surface.
pub fn usable_body_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Round 311: split a configured provider `body`
/// into the fields that may be sent and the field
/// names refused (reserved, unusable name, too
/// deep, or past the count/size bounds). Refused
/// names are returned only when usable — an
/// unusable name is counted by the caller, never
/// echoed. Values are never returned in a
/// refusal, so warnings can name fields safely.
pub fn sanitize_provider_body(
    body: &BTreeMap<String, Value>,
) -> (BTreeMap<String, Value>, Vec<String>, usize) {
    let mut kept = BTreeMap::new();
    let mut refused: Vec<String> = Vec::new();
    let mut unusable = 0usize;
    let mut bytes = 2usize;
    for (key, value) in body {
        if !usable_body_key(key) {
            unusable += 1;
            continue;
        }
        let size = key.len()
            + serde_json::to_string(value)
                .map(|s| s.len())
                .unwrap_or(usize::MAX);
        if RESERVED_BODY_KEYS.contains(&key.as_str())
            || body_value_depth(value) > MAX_BODY_DEPTH
            || kept.len() >= MAX_BODY_KEYS
            || bytes.saturating_add(size) > MAX_BODY_BYTES
        {
            refused.push(key.clone());
            continue;
        }
        bytes += size + 2;
        kept.insert(key.clone(), value.clone());
    }
    (kept, refused, unusable)
}

/// Round 311: resolve `{env:NAME}` references in
/// `body` string values (nested included) at
/// client-build time, like headers. A field whose
/// reference is unset or malformed is dropped
/// whole rather than sent literal — the problem
/// is named by discovery/inspection beforehand.
pub fn resolve_provider_body(
    body: &BTreeMap<String, Value>,
    env: &dyn Fn(&str) -> Option<String>,
) -> BTreeMap<String, Value> {
    fn resolve(value: &Value, env: &dyn Fn(&str) -> Option<String>) -> Option<Value> {
        match value {
            Value::String(text) => crate::config::substitute_env_refs(text, env)
                .ok()
                .map(Value::String),
            Value::Array(items) => items
                .iter()
                .map(|item| resolve(item, env))
                .collect::<Option<Vec<_>>>()
                .map(Value::Array),
            Value::Object(map) => map
                .iter()
                .map(|(key, item)| resolve(item, env).map(|v| (key.clone(), v)))
                .collect::<Option<serde_json::Map<_, _>>>()
                .map(Value::Object),
            other => Some(other.clone()),
        }
    }
    let (kept, _, _) = sanitize_provider_body(body);
    kept.into_iter()
        .filter_map(|(key, value)| resolve(&value, env).map(|v| (key, v)))
        .collect()
}

/// Round 312: per-model request overrides
/// (OpenCode `models.<id>.headers` / `.body`):
/// applied after provider values, before the
/// turn's own fields. Trusted/user layers only;
/// values never printed (names only on surfaces).
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelRequestConfig {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub body: BTreeMap<String, Value>,
    /// Round 319: variant `settings.cache.ttl`,
    /// overriding model/provider when selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_ttl: Option<String>,
    /// Round 323: variant `settings.encoding`,
    /// overriding model/provider when selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// Round 329: variant `settings.serviceTier`,
    /// overriding model/provider when selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
}

impl ModelRequestConfig {
    pub fn is_empty(&self) -> bool {
        self.headers.is_empty()
            && self.body.is_empty()
            && self
                .cache_ttl
                .as_deref()
                .is_none_or(|v| !usable_cache_ttl(v))
            && self.encoding.as_deref().is_none_or(|v| !usable_encoding(v))
            && self
                .service_tier
                .as_deref()
                .is_none_or(|v| !usable_service_tier(v))
    }
}

/// Round 312: `Debug` shows names only.
impl std::fmt::Debug for ModelRequestConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelRequestConfig")
            .field("header_names", &self.headers.keys().collect::<Vec<_>>())
            .field("body_keys", &self.body.keys().collect::<Vec<_>>())
            .field("cache_ttl", &self.cache_ttl)
            .field("encoding", &self.encoding)
            .field("service_tier", &self.service_tier)
            .finish()
    }
}

/// Round 312: name-only labels for per-model
/// overrides, e.g. `qwen3-coder body metadata;
/// headers X-Team`. Reserved/unusable names are
/// omitted (they are refused elsewhere by name);
/// values never enter a label.
pub fn model_request_labels(model_request: &BTreeMap<String, ModelRequestConfig>) -> Vec<String> {
    let mut out = Vec::new();
    for (model, request) in model_request {
        if model.trim().is_empty()
            || model.chars().count() > 256
            || model.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            continue;
        }
        let mut parts = Vec::new();
        let body_keys: Vec<String> = sanitize_provider_body(&request.body)
            .0
            .keys()
            .cloned()
            .collect();
        if !body_keys.is_empty() {
            parts.push(format!("body {}", body_keys.join(", ")));
        }
        let header_names: Vec<&str> = request
            .headers
            .keys()
            .map(String::as_str)
            .filter(|name| {
                crate::config::valid_header_name(name)
                    && !matches!(
                        name.to_ascii_lowercase().as_str(),
                        "authorization"
                            | "content-type"
                            | "host"
                            | "content-length"
                            | "content-encoding"
                    )
            })
            .collect();
        if !header_names.is_empty() {
            parts.push(format!("headers {}", header_names.join(", ")));
        }
        if let Some(ttl) = request.cache_ttl.as_deref().filter(|v| usable_cache_ttl(v)) {
            parts.push(format!("cache ttl {}", ttl.trim()));
        }
        if let Some(encoding) = request.encoding.as_deref().filter(|v| usable_encoding(v)) {
            parts.push(format!("encoding {encoding}"));
        }
        if let Some(tier) = request
            .service_tier
            .as_deref()
            .filter(|v| usable_service_tier(v))
        {
            parts.push(format!("serviceTier {tier}"));
        }
        if !parts.is_empty() {
            out.push(format!("{model} {}", parts.join("; ")));
        }
    }
    out
}

/// Round 313: name-only labels for per-variant
/// overrides, e.g. `acme-1#deep body metadata;
/// headers X-Team`. Values never enter a label.
pub fn variant_request_labels(
    variant_request: &BTreeMap<String, BTreeMap<String, ModelRequestConfig>>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (model, variants) in variant_request {
        for (variant, request) in variants {
            let labels = model_request_labels(&BTreeMap::from([(
                format!("{model}#{variant}"),
                request.clone(),
            )]));
            out.extend(labels);
        }
    }
    out
}

/// Round 314: whether a selectable or wire model
/// id is safe to carry, select and name on a
/// surface. Model ids may contain `/` (gateway
/// names), `:` (free-route suffixes), `.`, `-`,
/// `_` and `@`; whitespace/control characters, a
/// `#` (the variant separator in a selector) and
/// braces (an unresolved `{env:…}`/`{file:…}`
/// reference, which this field does not resolve)
/// refuse. The value is never echoed in a refusal.
pub fn usable_model_id(model: &str) -> bool {
    !model.is_empty()
        && model.trim() == model
        && model.chars().count() <= 256
        && !model
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '#' | '{' | '}'))
}

/// Round 314: alias labels for listings, e.g.
/// `coding-default -> gpt-6.1-sol`. Only usable,
/// actually-different pairs are labelled; an
/// unusable hand-edited entry is named by config
/// inspection and never sent.
pub fn model_wire_labels(model_wire_ids: &BTreeMap<String, String>) -> Vec<String> {
    model_wire_ids
        .iter()
        .filter(|(alias, wire)| usable_model_id(alias) && usable_model_id(wire) && alias != wire)
        .map(|(alias, wire)| format!("{alias} -> {wire}"))
        .collect()
}

/// Round 315: configured model metadata
/// (OpenCode `models.<id>.name` / `.limit` /
/// `.cost` / `.capabilities`), from trusted/user
/// layers only — a project provider entry is
/// ignored whole, so a checkout cannot rename a
/// model, shrink its window, invent a price or
/// strip its tools. Every field is optional and
/// field-for-field on merge; absent stays
/// unknown, never guessed (no OpenCode 200k/32k
/// fallback assumptions are adopted — this build
/// states unknowns instead). Never applied for
/// Experiential Labs, whose exact free identity,
/// display name, 655360 context and 128000 output
/// are standing facts config cannot rewrite.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_limit: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_limit: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_limit: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_price_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_price_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_price_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_price_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools_supported: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_supported: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub input_modalities: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output_modalities: Vec<String>,
    /// Round 316: context-tiered pricing bands
    /// (`cost.tiers` / `cost.context_over_200k`),
    /// sorted by threshold, at most
    /// [`MAX_MODEL_COST_TIERS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cost_tiers: Vec<ModelCostTier>,
    /// Round 317: per-model `compatibility`
    /// (`reasoningField` / `maxTokensField`),
    /// overriding the provider-level values
    /// field-for-field.
    #[serde(default, skip_serializing_if = "ProviderCompatibility::is_empty")]
    pub compatibility: ProviderCompatibility,
    /// Round 319: model `settings.cache.ttl`,
    /// overriding the provider ttl.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_ttl: Option<String>,
    /// Round 320: model
    /// `settings.reasoningEffort`, overriding
    /// the provider level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// Round 321: model
    /// `settings.textVerbosity` (or v1
    /// `options.textVerbosity`), overriding
    /// the provider level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_verbosity: Option<String>,
    /// Round 329: model `settings.serviceTier`
    /// (or v1 `options.serviceTier`), overriding
    /// the provider tier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
    /// Round 330: model
    /// `settings.parallelToolCalls` (or v1
    /// `options.parallelToolCalls`), overriding
    /// the provider default. Native spelling
    /// `parallel_tool_calls`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
    /// Round 331: model
    /// `settings.temperature` (or v1
    /// `options.temperature`), overriding the
    /// provider default. Native spelling
    /// `temperature`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Round 332: model `settings.topP` (or
    /// v1 `options.topP`), overriding the
    /// provider default. Native spelling
    /// `top_p`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    /// Round 333: model
    /// `settings.frequencyPenalty` (or v1
    /// `options.frequencyPenalty`),
    /// overriding the provider default.
    /// Native spelling `frequency_penalty`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f32>,
    /// Round 333: model
    /// `settings.presencePenalty` (or v1
    /// `options.presencePenalty`),
    /// overriding the provider default.
    /// Native spelling `presence_penalty`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
    /// Round 334: model `settings.topK`
    /// (or v1 `options.topK`), overriding
    /// the provider default. Native
    /// spelling `top_k`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    /// Round 334: model `settings.minP`
    /// (or v1 `options.minP`), overriding
    /// the provider default. Native
    /// spelling `min_p`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f32>,
    /// Round 335: model `settings.seed`
    /// (or v1 `options.seed`), overriding
    /// the provider default. Native
    /// spelling `seed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// Round 336: model
    /// `settings.maxTokens` (or v1
    /// `options.maxTokens`), overriding
    /// the provider default. Native
    /// spelling `max_tokens`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// Round 337: model
    /// `settings.stopSequences` (or v1
    /// `options.stopSequences`), overriding
    /// the provider default. Native
    /// spelling `stop_sequences`; labels
    /// name the count only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_sequences: Option<Vec<String>>,
    /// Round 338: model
    /// `settings.responseFormat` (or v1
    /// `options.responseFormat`), overriding
    /// the provider default. Native
    /// spelling `response_format`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
    /// Round 339: validated wire
    /// `json_schema` object paired with
    /// `response_format: "json_schema"`;
    /// labels name the format only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_schema: Option<Value>,
    /// Round 338: model
    /// `settings.toolChoice` (or v1
    /// `options.toolChoice`), overriding
    /// the provider default. Native
    /// spelling `tool_choice`; the
    /// specific-tool form stores `tool`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<String>,
    /// Round 340: validated name paired
    /// with `tool_choice: "tool"`; labels
    /// name the label only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice_name: Option<String>,
    /// Round 323: model `settings.encoding`,
    /// overriding the provider level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// Round 325: model
    /// `settings.compaction.type`, overriding
    /// the provider level (`summary` exact;
    /// `native` falls back to the local
    /// summary with a warning).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction_type: Option<String>,
    /// Round 326: model
    /// `settings.cache.warming`, overriding
    /// the provider value (`false` exact;
    /// enabled carried and warned as not
    /// applied, no billed request sent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_warming: Option<CacheWarming>,
    /// Round 327: model `family` (grouping label
    /// for related models), carried and listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// Round 327: model `type` (`chat` /
    /// `decision` / `image` / `video` /
    /// `realtime` / `embedding` /
    /// `transcription`). Only chat models are
    /// offered for sessions; a declared non-chat
    /// type leaves chat selection and a chat
    /// request naming it refuses pre-send.
    /// Native spelling `model_type`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_type: Option<String>,
    /// Round 327: model `releaseDate`
    /// (`YYYY-MM-DD` or `YYYY-MM`), carried and
    /// listed. Native spelling `release_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_date: Option<String>,
}

/// Round 315: bounds for configured metadata — a
/// typo cannot claim a gigatoken window or a
/// million-dollar rate, and a display name stays
/// a label, not a payload.
pub const MAX_MODEL_CONTEXT_TOKENS: u64 = 100_000_000;
pub const MAX_MODEL_OUTPUT_TOKENS: u64 = 10_000_000;
pub const MAX_MODEL_PRICE_PER_MILLION: f64 = 100_000.0;
/// Round 316: most context price bands one
/// model may declare.
pub const MAX_MODEL_COST_TIERS: usize = 8;
const MODEL_MODALITIES: &[&str] = &["text", "image", "audio", "video", "pdf", "file"];

fn usable_model_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 120
        && !name.chars().any(|c| c.is_control())
}

fn usable_limit(value: u64, max: u64) -> bool {
    (1..=max).contains(&value)
}

fn usable_price(value: f64) -> bool {
    value.is_finite() && (0.0..=MAX_MODEL_PRICE_PER_MILLION).contains(&value)
}

/// Round 327: the model types OpenCode's public
/// Providers documentation names for
/// `models.<id>.type`. Exact lowercase only; a
/// capitalised or unknown value warns un-echoed
/// instead of being normalised or guessed.
pub const MODEL_TYPES: &[&str] = &[
    "chat",
    "decision",
    "image",
    "video",
    "realtime",
    "embedding",
    "transcription",
];

pub fn usable_model_type(value: &str) -> bool {
    MODEL_TYPES.contains(&value)
}

/// Round 327: a usable `releaseDate` — `YYYY-MM`
/// or a real calendar `YYYY-MM-DD` (leap years
/// honoured), year 1900..=9999.
pub fn usable_release_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        range
            .clone()
            .all(|i| bytes[i].is_ascii_digit())
            .then(|| value[range].parse::<u32>().unwrap_or(0))
    };
    if !(bytes.len() == 7 || bytes.len() == 10) || bytes[4] != b'-' {
        return false;
    }
    let (Some(year), Some(month)) = (digits(0..4), digits(5..7)) else {
        return false;
    };
    if !(1900..=9999).contains(&year) || !(1..=12).contains(&month) {
        return false;
    }
    if bytes.len() == 7 {
        return true;
    }
    if bytes[7] != b'-' {
        return false;
    }
    let Some(day) = digits(8..10) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (1..=days).contains(&day)
}

impl ModelMetadata {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Drop every field that is not usable, so a
    /// hand-edited native config gets the same
    /// treatment as a parsed OpenCode layer.
    /// `None` when nothing usable remains.
    pub fn sanitized(&self) -> Option<Self> {
        let modalities = |list: &[String]| {
            let mut out: Vec<String> = Vec::new();
            for item in list {
                let item = item.trim().to_ascii_lowercase();
                if MODEL_MODALITIES.contains(&item.as_str()) && !out.contains(&item) {
                    out.push(item);
                }
            }
            out.truncate(8);
            out
        };
        let mut tiers: Vec<ModelCostTier> = Vec::new();
        for tier in &self.cost_tiers {
            if !usable_limit(tier.context_over_tokens, MAX_MODEL_CONTEXT_TOKENS)
                || !usable_price(tier.input_price_per_million)
                || !usable_price(tier.output_price_per_million)
            {
                continue;
            }
            let clean_tier = ModelCostTier {
                context_over_tokens: tier.context_over_tokens,
                input_price_per_million: tier.input_price_per_million,
                output_price_per_million: tier.output_price_per_million,
                cache_read_price_per_million: tier
                    .cache_read_price_per_million
                    .filter(|v| usable_price(*v)),
                cache_write_price_per_million: tier
                    .cache_write_price_per_million
                    .filter(|v| usable_price(*v)),
            };
            // A later band at the same threshold
            // replaces the earlier one.
            tiers.retain(|t| t.context_over_tokens != clean_tier.context_over_tokens);
            tiers.push(clean_tier);
        }
        tiers.sort_by_key(|t| t.context_over_tokens);
        tiers.truncate(MAX_MODEL_COST_TIERS);
        let clean = Self {
            name: self
                .name
                .as_deref()
                .map(str::trim)
                .filter(|name| usable_model_name(name))
                .map(str::to_string),
            context_limit: self
                .context_limit
                .filter(|v| usable_limit(*v, MAX_MODEL_CONTEXT_TOKENS)),
            input_limit: self
                .input_limit
                .filter(|v| usable_limit(*v, MAX_MODEL_CONTEXT_TOKENS)),
            output_limit: self
                .output_limit
                .filter(|v| usable_limit(*v, MAX_MODEL_OUTPUT_TOKENS)),
            input_price_per_million: self.input_price_per_million.filter(|v| usable_price(*v)),
            output_price_per_million: self.output_price_per_million.filter(|v| usable_price(*v)),
            cache_read_price_per_million: self
                .cache_read_price_per_million
                .filter(|v| usable_price(*v)),
            cache_write_price_per_million: self
                .cache_write_price_per_million
                .filter(|v| usable_price(*v)),
            tools_supported: self.tools_supported,
            temperature_supported: self.temperature_supported,
            input_modalities: modalities(&self.input_modalities),
            output_modalities: modalities(&self.output_modalities),
            cost_tiers: tiers,
            compatibility: self.compatibility.sanitized(),
            cache_ttl: self
                .cache_ttl
                .as_deref()
                .map(str::trim)
                .filter(|v| usable_cache_ttl(v))
                .map(str::to_string),
            reasoning_effort: self
                .reasoning_effort
                .as_deref()
                .filter(|v| usable_reasoning_effort(v))
                .map(str::to_string),
            text_verbosity: self
                .text_verbosity
                .as_deref()
                .filter(|v| usable_text_verbosity(v))
                .map(str::to_string),
            service_tier: self
                .service_tier
                .as_deref()
                .filter(|v| usable_service_tier(v))
                .map(str::to_string),
            parallel_tool_calls: self.parallel_tool_calls,
            temperature: self.temperature.filter(|v| usable_temperature(*v)),
            top_p: self.top_p.filter(|v| usable_top_p(*v)),
            frequency_penalty: self
                .frequency_penalty
                .filter(|v| usable_frequency_penalty(*v)),
            presence_penalty: self
                .presence_penalty
                .filter(|v| usable_presence_penalty(*v)),
            top_k: self.top_k.filter(|v| usable_top_k(*v)),
            min_p: self.min_p.filter(|v| usable_min_p(*v)),
            seed: self.seed.filter(|v| usable_seed(*v)),
            max_tokens: self.max_tokens.filter(|v| usable_max_tokens(*v)),
            stop_sequences: self
                .stop_sequences
                .as_ref()
                .filter(|v| usable_stop_sequences(v))
                .cloned(),
            response_format: usable_response_format_default(
                self.response_format.as_deref(),
                self.response_schema.as_ref(),
            )
            .then(|| self.response_format.clone())
            .flatten(),
            response_schema: (self.response_format.as_deref() == Some("json_schema"))
                .then(|| self.response_schema.clone())
                .flatten()
                .filter(usable_response_schema),
            tool_choice: usable_tool_choice_default(
                self.tool_choice.as_deref(),
                self.tool_choice_name.as_deref(),
            )
            .then(|| self.tool_choice.clone())
            .flatten(),
            tool_choice_name: (self.tool_choice.as_deref() == Some("tool"))
                .then(|| self.tool_choice_name.clone())
                .flatten()
                .filter(|v| usable_tool_name(v)),
            encoding: self
                .encoding
                .as_deref()
                .filter(|v| usable_encoding(v))
                .map(str::to_string),
            compaction_type: self
                .compaction_type
                .as_deref()
                .filter(|v| usable_compaction_type(v))
                .map(str::to_string),
            cache_warming: self.cache_warming.as_ref().and_then(|w| w.sanitized()),
            family: self
                .family
                .as_deref()
                .map(str::trim)
                .filter(|v| usable_model_name(v))
                .map(str::to_string),
            model_type: self
                .model_type
                .as_deref()
                .filter(|v| usable_model_type(v))
                .map(str::to_string),
            release_date: self
                .release_date
                .as_deref()
                .filter(|v| usable_release_date(v))
                .map(str::to_string),
        };
        (!clean.is_empty()).then_some(clean)
    }

    /// Field-for-field overlay: a higher trusted
    /// layer replaces the fields it names and
    /// keeps the rest; omission cannot remove a
    /// lower layer's field (the headers/body rule).
    pub fn overlay(&mut self, over: &Self) {
        macro_rules! take {
            ($field:ident) => {
                if over.$field.is_some() {
                    self.$field = over.$field.clone();
                }
            };
        }
        take!(name);
        take!(context_limit);
        take!(input_limit);
        take!(output_limit);
        take!(input_price_per_million);
        take!(output_price_per_million);
        take!(cache_read_price_per_million);
        take!(cache_write_price_per_million);
        take!(tools_supported);
        take!(temperature_supported);
        take!(cache_ttl);
        take!(reasoning_effort);
        take!(text_verbosity);
        take!(service_tier);
        take!(parallel_tool_calls);
        take!(temperature);
        take!(top_p);
        take!(frequency_penalty);
        take!(presence_penalty);
        take!(top_k);
        take!(min_p);
        take!(seed);
        take!(max_tokens);
        take!(stop_sequences);
        if over.response_format.is_some() {
            self.response_format = over.response_format.clone();
            self.response_schema = over.response_schema.clone();
        }
        if over.tool_choice.is_some() {
            self.tool_choice = over.tool_choice.clone();
            self.tool_choice_name = over.tool_choice_name.clone();
        }
        take!(encoding);
        take!(compaction_type);
        take!(cache_warming);
        take!(family);
        take!(model_type);
        take!(release_date);
        if !over.input_modalities.is_empty() {
            self.input_modalities = over.input_modalities.clone();
        }
        if !over.output_modalities.is_empty() {
            self.output_modalities = over.output_modalities.clone();
        }
        if !over.cost_tiers.is_empty() {
            self.cost_tiers = over.cost_tiers.clone();
        }
        self.compatibility.overlay(&over.compatibility);
    }

    /// Apply onto a catalog entry: display name,
    /// limits, prices (both zero = free; a single
    /// price never invents the other) and
    /// capabilities replace the catalog values
    /// field-for-field.
    pub fn apply_to(&self, info: &mut ModelInfo) {
        let Some(clean) = self.sanitized() else {
            return;
        };
        if let Some(name) = clean.name {
            info.name = name;
        }
        if clean.context_limit.is_some() {
            info.context = clean.context_limit;
        }
        if clean.input_limit.is_some() {
            info.input_limit = clean.input_limit;
        }
        if clean.output_limit.is_some() {
            info.max_output_tokens = clean.output_limit;
        }
        if clean.input_price_per_million.is_some() {
            info.input_price_per_million = clean.input_price_per_million;
        }
        if clean.output_price_per_million.is_some() {
            info.output_price_per_million = clean.output_price_per_million;
        }
        if clean.cache_read_price_per_million.is_some() {
            info.cache_read_price_per_million = clean.cache_read_price_per_million;
        }
        if clean.cache_write_price_per_million.is_some() {
            info.cache_write_price_per_million = clean.cache_write_price_per_million;
        }
        if let (Some(input), Some(output)) =
            (info.input_price_per_million, info.output_price_per_million)
        {
            info.free = input == 0.0 && output == 0.0;
        }
        // Round 328: family/releaseDate ride the
        // catalog entry so listings can group by
        // family and name the date.
        if clean.family.is_some() {
            info.family = clean.family;
        }
        if clean.release_date.is_some() {
            info.release_date = clean.release_date;
        }
        if clean.tools_supported.is_some() {
            info.tools_supported = clean.tools_supported;
        }
        if clean.temperature_supported.is_some() {
            info.temperature_supported = clean.temperature_supported;
        }
        if !clean.input_modalities.is_empty() {
            info.input_modalities = clean.input_modalities;
        }
        if !clean.output_modalities.is_empty() {
            info.output_modalities = clean.output_modalities;
        }
        if !clean.cost_tiers.is_empty() {
            info.cost_tiers = clean.cost_tiers;
            // A priced band above a threshold
            // means the model is not simply free,
            // even when the base band is $0.
            if info.cost_tiers.iter().any(|tier| {
                tier.input_price_per_million != 0.0
                    || tier.output_price_per_million != 0.0
                    || tier.cache_read_price_per_million.is_some_and(|v| v != 0.0)
                    || tier.cache_write_price_per_million.is_some_and(|v| v != 0.0)
            }) {
                info.free = false;
            }
        }
    }

    /// Round 327: whether this model may be
    /// offered for a chat session — undeclared
    /// defaults to chat (OpenCode's stated
    /// default); a declared non-chat type may
    /// not.
    pub fn is_chat_type(&self) -> bool {
        match self.model_type.as_deref() {
            None => true,
            Some(kind) => kind == "chat",
        }
    }

    /// One listing label, e.g. `acme-1 (Acme One)
    /// context 200000, input 180000, output 32000;
    /// cost in $2/M, out $10/M, cache-read
    /// $0.2/M, cache-write $2.5/M; tools yes,
    /// temperature no, input text+image, output
    /// text`. Numbers and the validated display
    /// name only — nothing secret can ride here.
    pub fn label(&self, model: &str) -> Option<String> {
        let clean = self.sanitized()?;
        if !usable_model_id(model) {
            return None;
        }
        let mut parts: Vec<String> = Vec::new();
        if let Some(name) = &clean.name {
            parts.push(format!("({name})"));
        }
        // Round 327: family / type / releaseDate
        // ride the label; a non-chat type names
        // that it is not offered for chat, so a
        // listing never implies it is selectable.
        if let Some(family) = &clean.family {
            parts.push(format!("family {family}"));
        }
        if let Some(kind) = &clean.model_type {
            if kind == "chat" {
                parts.push("type chat".to_string());
            } else {
                parts.push(format!("type {kind} (not offered for chat)"));
            }
        }
        if let Some(date) = &clean.release_date {
            parts.push(format!("releaseDate {date}"));
        }
        let mut limits = Vec::new();
        if let Some(v) = clean.context_limit {
            limits.push(format!("context {v}"));
        }
        if let Some(v) = clean.input_limit {
            limits.push(format!("input {v}"));
        }
        if let Some(v) = clean.output_limit {
            limits.push(format!("output {v}"));
        }
        if !limits.is_empty() {
            parts.push(limits.join(", "));
        }
        let mut cost = Vec::new();
        let price = |v: f64| {
            let text = format!("{v:.6}");
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        if let Some(v) = clean.input_price_per_million {
            cost.push(format!("in ${}/M", price(v)));
        }
        if let Some(v) = clean.output_price_per_million {
            cost.push(format!("out ${}/M", price(v)));
        }
        if let Some(v) = clean.cache_read_price_per_million {
            cost.push(format!("cache-read ${}/M", price(v)));
        }
        if let Some(v) = clean.cache_write_price_per_million {
            cost.push(format!("cache-write ${}/M", price(v)));
        }
        for tier in &clean.cost_tiers {
            let mut band = vec![
                format!("in ${}/M", price(tier.input_price_per_million)),
                format!("out ${}/M", price(tier.output_price_per_million)),
            ];
            if let Some(v) = tier.cache_read_price_per_million {
                band.push(format!("cache-read ${}/M", price(v)));
            }
            if let Some(v) = tier.cache_write_price_per_million {
                band.push(format!("cache-write ${}/M", price(v)));
            }
            cost.push(format!(
                "over {} {}",
                tier.context_over_tokens,
                band.join(", ")
            ));
        }
        if !cost.is_empty() {
            parts.push(format!("cost {}", cost.join(", ")));
        }
        let mut caps = Vec::new();
        if let Some(v) = clean.tools_supported {
            caps.push(format!("tools {}", if v { "yes" } else { "no" }));
        }
        if let Some(v) = clean.temperature_supported {
            caps.push(format!("temperature {}", if v { "yes" } else { "no" }));
        }
        if !clean.input_modalities.is_empty() {
            caps.push(format!("input {}", clean.input_modalities.join("+")));
        }
        if !clean.output_modalities.is_empty() {
            caps.push(format!("output {}", clean.output_modalities.join("+")));
        }
        if !caps.is_empty() {
            parts.push(caps.join(", "));
        }
        if !clean.compatibility.is_empty() {
            parts.push(format!("compatibility {}", clean.compatibility.label()));
        }
        if let Some(ttl) = &clean.cache_ttl {
            parts.push(format!("cache ttl {ttl}"));
        }
        if let Some(effort) = &clean.reasoning_effort {
            parts.push(format!("reasoningEffort {effort}"));
        }
        if let Some(verbosity) = &clean.text_verbosity {
            parts.push(format!("textVerbosity {verbosity}"));
        }
        if let Some(tier) = &clean.service_tier {
            parts.push(format!("serviceTier {tier}"));
        }
        if let Some(value) = clean.parallel_tool_calls {
            parts.push(format!("parallelToolCalls {value}"));
        }
        if let Some(value) = clean.temperature {
            parts.push(format!("temperature {value}"));
        }
        if let Some(value) = clean.top_p {
            parts.push(format!("topP {value}"));
        }
        if let Some(value) = clean.frequency_penalty {
            parts.push(format!("frequencyPenalty {value}"));
        }
        if let Some(value) = clean.presence_penalty {
            parts.push(format!("presencePenalty {value}"));
        }
        if let Some(value) = clean.top_k {
            parts.push(format!("topK {value}"));
        }
        if let Some(value) = clean.min_p {
            parts.push(format!("minP {value}"));
        }
        if let Some(value) = clean.seed {
            parts.push(format!("seed {value}"));
        }
        if let Some(value) = clean.max_tokens {
            parts.push(format!("maxTokens {value}"));
        }
        if let Some(value) = &clean.stop_sequences {
            // Count only — sequences are user
            // text and never ride a listing.
            parts.push(format!("stopSequences {}", value.len()));
        }
        if let Some(value) = &clean.response_format {
            parts.push(format!("responseFormat {value}"));
        }
        if let Some(value) = &clean.tool_choice {
            parts.push(format!("toolChoice {value}"));
        }
        if let Some(encoding) = &clean.encoding {
            parts.push(format!("encoding {encoding}"));
        }
        if clean.compaction_type.is_some() {
            parts.push(format!(
                "compaction {}",
                compaction_type_label(clean.compaction_type.as_deref())
            ));
        }
        if let Some(warming) = &clean.cache_warming {
            parts.push(format!("cache warming {}", warming.label()));
        }
        Some(format!("{model} {}", parts.join("; ")))
    }
}

/// Round 315: metadata labels for listings.
pub fn model_metadata_labels(model_metadata: &BTreeMap<String, ModelMetadata>) -> Vec<String> {
    model_metadata
        .iter()
        .filter_map(|(model, metadata)| metadata.label(model))
        .collect()
}

/// Round 328: group a provider's models by their
/// declared `family` (OpenCode Providers docs,
/// read 2026-12-18: "`family` | Model family used
/// for grouping related models"). Groups keep
/// first-appearance order and models keep their
/// order inside a group; a model with no family
/// keeps its own place as a singleton, so an
/// undeclared listing is byte-for-byte the order
/// it was. No release-date sort is applied — the
/// docs state the date's shape, not a listing
/// order, so none is invented.
pub fn group_models_by_family(models: Vec<ModelInfo>) -> Vec<ModelInfo> {
    let mut groups: Vec<(Option<String>, Vec<ModelInfo>)> = Vec::new();
    for model in models {
        match &model.family {
            Some(family) => {
                if let Some((_, group)) = groups
                    .iter_mut()
                    .find(|(key, _)| key.as_deref() == Some(family.as_str()))
                {
                    group.push(model);
                } else {
                    groups.push((Some(family.clone()), vec![model]));
                }
            }
            None => groups.push((None, vec![model])),
        }
    }
    groups.into_iter().flat_map(|(_, group)| group).collect()
}

/// Round 328: the family groups in a grouped
/// listing, as `(family, model ids)` in listing
/// order — the machine-readable form of the
/// grouping `boc models` prints. Undeclared
/// models belong to no group and are absent.
pub fn model_family_groups(models: &[ModelInfo]) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for model in models {
        if let Some(family) = &model.family {
            if let Some((_, ids)) = groups.iter_mut().find(|(key, _)| key == family) {
                ids.push(model.id.clone());
            } else {
                groups.push((family.clone(), vec![model.id.clone()]));
            }
        }
    }
    groups
}

/// Round 315: parse one model definition's
/// `name` / `limit` / `cost` / `capabilities`
/// (plus the v1 `modalities` spelling).
/// Verified against OpenCode's public Models and
/// Providers docs (read 2026-12-18): `name` is
/// the display name; `limit` carries `context` /
/// `input` / `output` token limits; `cost` is
/// input/output/cache pricing per million tokens
/// (v1 flat `cache_read`/`cache_write`, v2 nested
/// `text.input.price` + `text.input.cache.*` +
/// `text.output.price`); `capabilities` carries
/// `tools`, `temperature`, `input`/`output`
/// media lists and `reasoning` (the reasoning
/// effort levels are variants, parsed in
/// `crate::variants`). Unusable values warn by
/// model + field name, values never echoed.
/// Round 316: `cost.tiers` /
/// `cost.context_over_200k` context bands parse
/// too; `cost.multipliers` warns as not applied.
/// Round 317/318: the OpenAI-Chat
/// `compatibility` fields parse too
/// (other-API compatibility fields warn as
/// not applied). Round 327: `family` / `type` /
/// `releaseDate` parse too (only chat models are
/// offered for sessions; a declared non-chat
/// type leaves chat selection and refuses a
/// chat request pre-send); `capabilities.
/// freeform` still warns as not applied (no
/// freeform tool input here).
pub fn parse_model_metadata(
    definition: &Value,
    source: &str,
    provider: &str,
    model: &str,
    warnings: &mut Vec<String>,
) -> ModelMetadata {
    let mut out = ModelMetadata::default();
    let Some(def) = definition.as_object() else {
        return out;
    };
    let warn = |warnings: &mut Vec<String>, msg: String| {
        warnings.push(format!(
            "{source}: provider {provider:?} model {model:?} {msg}"
        ));
    };
    match def.get("name") {
        None => {}
        Some(Value::String(name)) if usable_model_name(name.trim()) => {
            out.name = Some(name.trim().to_string());
        }
        Some(Value::String(_)) => warn(warnings, "name is not usable and was ignored".into()),
        Some(_) => warn(warnings, "name is not a string and was ignored".into()),
    }
    match def.get("limit") {
        None => {}
        Some(Value::Object(limit)) => {
            for (key, slot, max) in [
                ("context", &mut out.context_limit, MAX_MODEL_CONTEXT_TOKENS),
                ("input", &mut out.input_limit, MAX_MODEL_CONTEXT_TOKENS),
                ("output", &mut out.output_limit, MAX_MODEL_OUTPUT_TOKENS),
            ] {
                match limit.get(key) {
                    None => {}
                    Some(value) => match value.as_u64().filter(|v| usable_limit(*v, max)) {
                        Some(parsed) => *slot = Some(parsed),
                        None => warn(
                            warnings,
                            format!("limit.{key} is not a usable token limit and was ignored"),
                        ),
                    },
                }
            }
            for key in limit.keys() {
                if !matches!(key.as_str(), "context" | "input" | "output") && usable_body_key(key) {
                    warn(
                        warnings,
                        format!("limit.{key} is not applied here and was ignored"),
                    );
                }
            }
        }
        Some(_) => warn(warnings, "limit is not an object and was ignored".into()),
    }
    match def.get("cost") {
        None => {}
        Some(Value::Object(cost)) => {
            // v2 nested text pricing first; a v1 flat
            // field, when present, wins per field.
            let text = cost.get("text");
            let nested = [
                (
                    text.and_then(|t| t.pointer("/input/price")),
                    &mut out.input_price_per_million,
                    "cost.text.input.price",
                ),
                (
                    text.and_then(|t| t.pointer("/output/price")),
                    &mut out.output_price_per_million,
                    "cost.text.output.price",
                ),
                (
                    text.and_then(|t| t.pointer("/input/cache/read")),
                    &mut out.cache_read_price_per_million,
                    "cost.text.input.cache.read",
                ),
                (
                    text.and_then(|t| t.pointer("/input/cache/write")),
                    &mut out.cache_write_price_per_million,
                    "cost.text.input.cache.write",
                ),
            ];
            for (value, slot, field) in nested {
                if let Some(value) = value {
                    match value.as_f64().filter(|v| usable_price(*v)) {
                        Some(parsed) => *slot = Some(parsed),
                        None => warn(
                            warnings,
                            format!("{field} is not a usable price and was ignored"),
                        ),
                    }
                }
            }
            for (key, slot) in [
                ("input", &mut out.input_price_per_million),
                ("output", &mut out.output_price_per_million),
                ("cache_read", &mut out.cache_read_price_per_million),
                ("cache_write", &mut out.cache_write_price_per_million),
            ] {
                match cost.get(key) {
                    None => {}
                    Some(value) => match value.as_f64().filter(|v| usable_price(*v)) {
                        Some(parsed) => *slot = Some(parsed),
                        None => warn(
                            warnings,
                            format!("cost.{key} is not a usable price and was ignored"),
                        ),
                    },
                }
            }
            // Round 316: context-tiered pricing.
            // `cost.tiers[]` pairs flat rates with
            // `tier: {type: "context", size}`; the
            // v1 `cost.context_over_200k` object is
            // the band above 200000 prompt tokens
            // and, naming the same threshold as a
            // tier, wins over it. A band needs
            // usable input and output rates (the
            // catalog schema requires both); cache
            // rates are optional and fall back to
            // the base cache/input rule.
            let parse_band = |band: &Value,
                              threshold: u64,
                              field: &str,
                              warnings: &mut Vec<String>|
             -> Option<ModelCostTier> {
                let obj = band.as_object()?;
                let rate = |key: &str| {
                    obj.get(key)
                        .and_then(Value::as_f64)
                        .filter(|v| usable_price(*v))
                };
                let (Some(input), Some(output)) = (rate("input"), rate("output")) else {
                    warn(
                        warnings,
                        format!("{field} needs usable input and output prices and was ignored"),
                    );
                    return None;
                };
                for key in ["cache_read", "cache_write"] {
                    if obj.contains_key(key) && rate(key).is_none() {
                        warn(
                            warnings,
                            format!("{field}.{key} is not a usable price and was ignored"),
                        );
                    }
                }
                Some(ModelCostTier {
                    context_over_tokens: threshold,
                    input_price_per_million: input,
                    output_price_per_million: output,
                    cache_read_price_per_million: rate("cache_read"),
                    cache_write_price_per_million: rate("cache_write"),
                })
            };
            match cost.get("tiers") {
                None => {}
                Some(Value::Array(tiers)) => {
                    if tiers.len() > MAX_MODEL_COST_TIERS {
                        warn(
                            warnings,
                            format!(
                                "cost.tiers names more than {MAX_MODEL_COST_TIERS} bands; the rest were ignored"
                            ),
                        );
                    }
                    for band in tiers.iter().take(MAX_MODEL_COST_TIERS) {
                        let threshold = band
                            .pointer("/tier/size")
                            .and_then(Value::as_u64)
                            .filter(|v| usable_limit(*v, MAX_MODEL_CONTEXT_TOKENS));
                        let kind_ok =
                            band.pointer("/tier/type").and_then(Value::as_str) == Some("context");
                        match (kind_ok, threshold) {
                            (true, Some(threshold)) => {
                                if let Some(parsed) =
                                    parse_band(band, threshold, "cost.tiers", warnings)
                                {
                                    out.cost_tiers
                                        .retain(|t| t.context_over_tokens != threshold);
                                    out.cost_tiers.push(parsed);
                                }
                            }
                            _ => warn(
                                warnings,
                                "cost.tiers has a band without a usable context size and it was ignored"
                                    .into(),
                            ),
                        }
                    }
                }
                Some(_) => warn(
                    warnings,
                    "cost.tiers is not an array and was ignored".into(),
                ),
            }
            match cost.get("context_over_200k") {
                None => {}
                Some(band @ Value::Object(_)) => {
                    if let Some(parsed) =
                        parse_band(band, 200_000, "cost.context_over_200k", warnings)
                    {
                        out.cost_tiers.retain(|t| t.context_over_tokens != 200_000);
                        out.cost_tiers.push(parsed);
                    }
                }
                Some(_) => warn(
                    warnings,
                    "cost.context_over_200k is not an object and was ignored".into(),
                ),
            }
            out.cost_tiers.sort_by_key(|t| t.context_over_tokens);
            if cost.contains_key("multipliers") {
                warn(
                    warnings,
                    "cost.multipliers is not applied here and was ignored".into(),
                );
            }
            for key in cost.keys() {
                if !matches!(
                    key.as_str(),
                    "input"
                        | "output"
                        | "cache_read"
                        | "cache_write"
                        | "text"
                        | "tiers"
                        | "context_over_200k"
                        | "multipliers"
                ) && usable_body_key(key)
                {
                    warn(
                        warnings,
                        format!("cost.{key} is not applied here and was ignored"),
                    );
                }
            }
        }
        Some(_) => warn(warnings, "cost is not an object and was ignored".into()),
    }
    let parse_modalities =
        |value: &Value, field: &str, warnings: &mut Vec<String>| -> Vec<String> {
            let mut list = Vec::new();
            match value.as_array() {
                Some(items) => {
                    for item in items {
                        match item.as_str().map(|s| s.trim().to_ascii_lowercase()) {
                            Some(item) if MODEL_MODALITIES.contains(&item.as_str()) => {
                                if !list.contains(&item) {
                                    list.push(item);
                                }
                            }
                            _ => warn(
                                warnings,
                                format!(
                                "{field} has an entry that is not a known modality and was ignored"
                            ),
                            ),
                        }
                    }
                }
                None => warn(warnings, format!("{field} is not an array and was ignored")),
            }
            list.truncate(8);
            list
        };
    let parse_supported =
        |value: &Value, field: &str, warnings: &mut Vec<String>| -> Option<bool> {
            match value {
                Value::Bool(v) => Some(*v),
                Value::Object(obj) => match obj.get("supported") {
                    Some(Value::Bool(v)) => Some(*v),
                    _ => {
                        warn(
                            warnings,
                            format!("{field} has no boolean supported and was ignored"),
                        );
                        None
                    }
                },
                _ => {
                    warn(
                        warnings,
                        format!("{field} is not a boolean and was ignored"),
                    );
                    None
                }
            }
        };
    match def.get("capabilities") {
        None => {}
        Some(Value::Object(caps)) => {
            if let Some(value) = caps.get("tools") {
                out.tools_supported = parse_supported(value, "capabilities.tools", warnings);
            }
            if let Some(value) = caps.get("temperature") {
                out.temperature_supported =
                    parse_supported(value, "capabilities.temperature", warnings);
            }
            if let Some(value) = caps.get("input") {
                out.input_modalities = parse_modalities(value, "capabilities.input", warnings);
            }
            if let Some(value) = caps.get("output") {
                out.output_modalities = parse_modalities(value, "capabilities.output", warnings);
            }
            for key in caps.keys() {
                if !matches!(
                    key.as_str(),
                    "tools" | "temperature" | "input" | "output" | "reasoning"
                ) && usable_body_key(key)
                {
                    warn(
                        warnings,
                        format!("capabilities.{key} is not applied here and was ignored"),
                    );
                }
            }
        }
        Some(_) => warn(
            warnings,
            "capabilities is not an object and was ignored".into(),
        ),
    }
    // v1 `modalities` spelling fills only what
    // `capabilities` did not declare.
    match def.get("modalities") {
        None => {}
        Some(Value::Object(modalities)) => {
            if out.input_modalities.is_empty() {
                if let Some(value) = modalities.get("input") {
                    out.input_modalities = parse_modalities(value, "modalities.input", warnings);
                }
            }
            if out.output_modalities.is_empty() {
                if let Some(value) = modalities.get("output") {
                    out.output_modalities = parse_modalities(value, "modalities.output", warnings);
                }
            }
        }
        Some(_) => warn(
            warnings,
            "modalities is not an object and was ignored".into(),
        ),
    }
    // Round 319: model `settings.cache.ttl`
    // applies (overriding the provider ttl).
    // Round 320: model
    // `settings.reasoningEffort` applies too
    // (overriding the provider level); other
    // model `settings` keys are package options
    // this client does not send and warn by name
    // instead of dropping silently.
    // Round 321: model `options.textVerbosity`
    // (the documented V1 spelling) applies
    // first, then `settings.textVerbosity`
    // wins over it; other model `options` keys
    // warn by name the same way.
    // Round 322: model `options.reasoningEffort`
    // (the other documented V1 model option)
    // applies the same way, with a usable
    // `settings.reasoningEffort` winning over
    // it; `reasoningSummary` / `include` stay
    // warn-only (Responses-API fields with no
    // Chat Completions counterpart here).
    match def.get("options") {
        None => {}
        Some(Value::Object(options)) => {
            let (effort, problems) = parse_settings_reasoning_effort(options);
            out.reasoning_effort = effort;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            let (verbosity, problems) = parse_settings_text_verbosity(options);
            out.text_verbosity = verbosity;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 329: model `options.serviceTier`
            // (the v1 spelling) applies the same
            // way, with a usable
            // `settings.serviceTier` winning below.
            let (tier, problems) = parse_settings_service_tier(options);
            out.service_tier = tier;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 330: model
            // `options.parallelToolCalls` (the v1
            // spelling) applies the same way, with
            // a usable
            // `settings.parallelToolCalls` winning
            // below.
            let (parallel, problems) = parse_settings_parallel_tool_calls(options);
            out.parallel_tool_calls = parallel;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 331: model
            // `options.temperature` (the v1
            // spelling) applies the same way, with
            // a usable `settings.temperature`
            // winning below.
            let (temperature, problems) = parse_settings_temperature(options);
            out.temperature = temperature;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 332: model `options.topP`
            // (the v1 spelling) applies the same
            // way, with a usable `settings.topP`
            // winning below.
            let (top_p, problems) = parse_settings_top_p(options);
            out.top_p = top_p;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 333: model
            // `options.frequencyPenalty` /
            // `options.presencePenalty` (the v1
            // spellings) apply the same way,
            // with usable settings values
            // winning below.
            let (frequency_penalty, problems) = parse_settings_frequency_penalty(options);
            out.frequency_penalty = frequency_penalty;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            let (presence_penalty, problems) = parse_settings_presence_penalty(options);
            out.presence_penalty = presence_penalty;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 334: model
            // `options.topK` / `options.minP`
            // (the v1 spellings) apply the
            // same way, with usable settings
            // values winning below.
            let (top_k, problems) = parse_settings_top_k(options);
            out.top_k = top_k;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            let (min_p, problems) = parse_settings_min_p(options);
            out.min_p = min_p;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 335: model `options.seed`
            // (the v1 spelling) applies the
            // same way, with a usable
            // settings value winning below.
            let (seed, problems) = parse_settings_seed(options);
            out.seed = seed;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 336: model
            // `options.maxTokens` (the v1
            // spelling) applies the same
            // way, with a usable settings
            // value winning below.
            let (max_tokens, problems) = parse_settings_max_tokens(options);
            out.max_tokens = max_tokens;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 337: model
            // `options.stopSequences` (the v1
            // spelling) applies the same
            // way, with a usable settings
            // value winning below.
            let (stop_sequences, problems) = parse_settings_stop_sequences(options);
            out.stop_sequences = stop_sequences;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            // Round 338: model
            // `options.responseFormat` /
            // `options.toolChoice` (the v1
            // spellings) apply the same
            // way, with usable settings
            // values winning below.
            let (response_format, response_schema, problems) =
                parse_settings_response_format(options);
            out.response_format = response_format;
            out.response_schema = response_schema;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            let (tool_choice, tool_choice_name, problems) = parse_settings_tool_choice(options);
            out.tool_choice = tool_choice;
            out.tool_choice_name = tool_choice_name;
            for problem in problems {
                warn(warnings, problem.replacen("settings.", "options.", 1));
            }
            for key in options.keys() {
                if key != "reasoningEffort"
                    && key != "textVerbosity"
                    && key != "serviceTier"
                    && key != "parallelToolCalls"
                    && key != "temperature"
                    && key != "topP"
                    && key != "frequencyPenalty"
                    && key != "presencePenalty"
                    && key != "topK"
                    && key != "minP"
                    && key != "seed"
                    && key != "maxTokens"
                    && key != "stopSequences"
                    && key != "stop"
                    && key != "responseFormat"
                    && key != "response_format"
                    && key != "toolChoice"
                    && key != "tool_choice"
                    && usable_body_key(key)
                {
                    warn(
                        warnings,
                        format!("options.{key} is not applied here and was ignored"),
                    );
                }
            }
        }
        Some(_) => warn(warnings, "options is not an object and was ignored".into()),
    }
    match def.get("settings") {
        None => {}
        Some(Value::Object(settings)) => {
            let (ttl, warming, problems) = parse_cache_settings(settings);
            out.cache_ttl = ttl;
            out.cache_warming = warming;
            for problem in problems {
                warn(warnings, problem);
            }
            let (effort, problems) = parse_settings_reasoning_effort(settings);
            if effort.is_some() {
                out.reasoning_effort = effort;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            let (verbosity, problems) = parse_settings_text_verbosity(settings);
            if verbosity.is_some() {
                out.text_verbosity = verbosity;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 329: model
            // `settings.serviceTier` applies too
            // (overriding the provider tier and
            // the v1 options spelling); other
            // keys still warn.
            let (tier, problems) = parse_settings_service_tier(settings);
            if tier.is_some() {
                out.service_tier = tier;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 330: model
            // `settings.parallelToolCalls` applies
            // too (overriding the provider default
            // and the v1 options spelling); other
            // keys still warn.
            let (parallel, problems) = parse_settings_parallel_tool_calls(settings);
            if parallel.is_some() {
                out.parallel_tool_calls = parallel;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 331: model
            // `settings.temperature` applies too
            // (overriding the provider default
            // and the v1 options spelling); other
            // keys still warn.
            let (temperature, problems) = parse_settings_temperature(settings);
            if temperature.is_some() {
                out.temperature = temperature;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 332: model `settings.topP`
            // applies too (overriding the
            // provider default and the v1
            // options spelling); other keys
            // still warn.
            let (top_p, problems) = parse_settings_top_p(settings);
            if top_p.is_some() {
                out.top_p = top_p;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 333: model
            // `settings.frequencyPenalty` /
            // `settings.presencePenalty` apply
            // too (overriding the provider
            // defaults and the v1 options
            // spellings); other keys still warn.
            let (frequency_penalty, problems) = parse_settings_frequency_penalty(settings);
            if frequency_penalty.is_some() {
                out.frequency_penalty = frequency_penalty;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            let (presence_penalty, problems) = parse_settings_presence_penalty(settings);
            if presence_penalty.is_some() {
                out.presence_penalty = presence_penalty;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 334: model
            // `settings.topK` /
            // `settings.minP` apply too
            // (overriding the provider
            // defaults and the v1 options
            // spellings); other keys still
            // warn.
            let (top_k, problems) = parse_settings_top_k(settings);
            if top_k.is_some() {
                out.top_k = top_k;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            let (min_p, problems) = parse_settings_min_p(settings);
            if min_p.is_some() {
                out.min_p = min_p;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 335: model
            // `settings.seed` applies too
            // (overriding the provider
            // default and the v1 options
            // spelling); other keys still
            // warn.
            let (seed, problems) = parse_settings_seed(settings);
            if seed.is_some() {
                out.seed = seed;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 336: model
            // `settings.maxTokens` applies
            // too (overriding the provider
            // default and the v1 options
            // spelling); other keys still
            // warn.
            let (max_tokens, problems) = parse_settings_max_tokens(settings);
            if max_tokens.is_some() {
                out.max_tokens = max_tokens;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 337: model
            // `settings.stopSequences` applies
            // too (overriding the provider
            // default and the v1 options
            // spelling); other keys still
            // warn.
            let (stop_sequences, problems) = parse_settings_stop_sequences(settings);
            if stop_sequences.is_some() {
                out.stop_sequences = stop_sequences;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 338: model
            // `settings.responseFormat` /
            // `settings.toolChoice` apply
            // too (overriding the provider
            // defaults and the v1 options
            // spellings); other keys still
            // warn.
            let (response_format, response_schema, problems) =
                parse_settings_response_format(settings);
            if response_format.is_some() {
                out.response_format = response_format;
                out.response_schema = response_schema;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            let (tool_choice, tool_choice_name, problems) = parse_settings_tool_choice(settings);
            if tool_choice.is_some() {
                out.tool_choice = tool_choice;
                out.tool_choice_name = tool_choice_name;
            }
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 323: model `settings.encoding`
            // applies too (overriding the provider
            // encoding); other keys still warn.
            let (encoding, problems) = parse_settings_encoding(settings);
            out.encoding = encoding;
            for problem in problems {
                warn(warnings, problem);
            }
            // Round 325: model
            // `settings.compaction.type` applies
            // too (overriding the provider type;
            // native falls back to the local
            // summary, warned); other keys still
            // warn.
            let (compaction_type, problems) = parse_settings_compaction(settings);
            out.compaction_type = compaction_type;
            for problem in problems {
                warn(warnings, problem);
            }
            for key in settings.keys() {
                if key != "cache"
                    && key != "reasoningEffort"
                    && key != "textVerbosity"
                    && key != "serviceTier"
                    && key != "parallelToolCalls"
                    && key != "temperature"
                    && key != "topP"
                    && key != "frequencyPenalty"
                    && key != "presencePenalty"
                    && key != "topK"
                    && key != "minP"
                    && key != "seed"
                    && key != "maxTokens"
                    && key != "stopSequences"
                    && key != "stop"
                    && key != "responseFormat"
                    && key != "response_format"
                    && key != "toolChoice"
                    && key != "tool_choice"
                    && key != "encoding"
                    && key != "compaction"
                    && usable_body_key(key)
                {
                    warn(
                        warnings,
                        format!("settings.{key} is not applied here and was ignored"),
                    );
                }
            }
        }
        Some(_) => warn(warnings, "settings is not an object and was ignored".into()),
    }
    if let Some(value) = def.get("compatibility") {
        let (compatibility, problems) = parse_compatibility(value);
        out.compatibility = compatibility;
        for problem in problems {
            warn(warnings, problem);
        }
    }
    // Round 327: `family` (grouping label),
    // `type` (only chat models are offered for
    // sessions) and `releaseDate` parse from the
    // same trusted layer as the rest of the
    // metadata. Unusable values warn by field
    // name, values never echoed, and apply
    // nothing — an unusable type never guesses
    // chat or non-chat.
    match def.get("family") {
        None => {}
        Some(Value::String(family)) if usable_model_name(family.trim()) => {
            out.family = Some(family.trim().to_string());
        }
        Some(Value::String(_)) => warn(warnings, "family is not usable and was ignored".into()),
        Some(_) => warn(warnings, "family is not a string and was ignored".into()),
    }
    match def.get("type") {
        None => {}
        Some(Value::String(kind)) if usable_model_type(kind) => {
            out.model_type = Some(kind.clone());
        }
        Some(Value::String(_)) => warn(
            warnings,
            "type is not a usable model type and was ignored".into(),
        ),
        Some(_) => warn(warnings, "type is not a string and was ignored".into()),
    }
    match def.get("releaseDate") {
        None => {}
        Some(Value::String(date)) if usable_release_date(date) => {
            out.release_date = Some(date.clone());
        }
        Some(Value::String(_)) => warn(
            warnings,
            "releaseDate is not a usable YYYY-MM-DD or YYYY-MM date and was ignored".into(),
        ),
        Some(_) => warn(
            warnings,
            "releaseDate is not a string and was ignored".into(),
        ),
    }
    out
}

/// Round 312: deep-merge configured `body` maps —
/// nested objects merge, later arrays/scalars
/// replace earlier values (OpenCode's stated
/// rule for provider → model → variant). The
/// result is sanitized by the caller, so the
/// combined map keeps the standing bounds.
pub fn merge_body_fields(
    base: &BTreeMap<String, Value>,
    overlay: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    fn merge_value(base: &Value, overlay: &Value) -> Value {
        match (base, overlay) {
            (Value::Object(base_map), Value::Object(overlay_map)) => {
                let mut out = base_map.clone();
                for (key, value) in overlay_map {
                    match out.get(key) {
                        Some(existing) => {
                            let merged = merge_value(existing, value);
                            out.insert(key.clone(), merged);
                        }
                        None => {
                            out.insert(key.clone(), value.clone());
                        }
                    }
                }
                Value::Object(out)
            }
            _ => overlay.clone(),
        }
    }
    let mut out = base.clone();
    for (key, value) in overlay {
        match out.get(key) {
            Some(existing) => {
                let merged = merge_value(existing, value);
                out.insert(key.clone(), merged);
            }
            None => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    out
}

impl ProviderPreset {
    /// Build a user-defined preset pointing at an arbitrary base URL.
    pub fn custom(base_url: impl Into<String>, api_key_env: Option<String>) -> Self {
        Self {
            id: "custom".to_string(),
            name: "Custom".to_string(),
            base_url: trim_base_url(&base_url.into()),
            api_key_env,
            models: Vec::new(),
            api_key_env_fallbacks: Vec::new(),
            headers: BTreeMap::new(),
            timeouts: ProviderTimeouts::default(),
            set_cache_key: None,
            body: BTreeMap::new(),
            model_request: BTreeMap::new(),
            variant_request: BTreeMap::new(),
            model_wire_ids: BTreeMap::new(),
            model_metadata: BTreeMap::new(),
            compatibility: ProviderCompatibility::default(),
            cache_ttl: None,
            reasoning_effort: None,
            text_verbosity: None,
            service_tier: None,
            parallel_tool_calls: None,
            temperature: None,
            top_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            top_k: None,
            min_p: None,
            seed: None,
            max_tokens: None,
            stop_sequences: None,
            response_format: None,
            response_schema: None,
            tool_choice: None,
            tool_choice_name: None,
            encoding: None,
            transport: None,
            compaction_type: None,
            cache_warming: None,
        }
    }
}

/// Experiential Labs preset id (round 83).
pub const EXPERIENTIAL_LABS_PRESET_ID: &str = "experiential-labs";
/// Experiential Labs base URL (round 83).
pub const EXPERIENTIAL_LABS_BASE_URL: &str = "https://api.experientiallabs.ai/v1";
/// The free promo model on that preset (round 83). A
/// free promo currently extended to Friday
/// 2026-12-18 unless Experiential extends it again
/// (round 200 wording update) — not a promise it
/// stays free, or that any account gets any
/// particular daily limit, and busy-provider
/// refusals/429s can occur; the user's own
/// key/account decides.
pub const EXPERIENTIAL_LABS_MODEL_ID: &str = "deepseek-v4.1-flash-1214-uncensored:free";
/// Display name for that model (round 83).
pub const EXPERIENTIAL_LABS_MODEL_NAME: &str =
    "Experiential Labs DeepSeek V4.1 Flash 1214 Abliterated";
/// Context/input limit for that model, tokens (round 83).
pub const EXPERIENTIAL_LABS_CONTEXT_TOKENS: u64 = 655_360;
/// Output limit for that model, tokens (round 83;
/// lowered to 128000 in round 216: Nibal's tested
/// OpenCode config found 128000 works with GitHub
/// MCP while 131072 and the earlier 393216 fail
/// with free-provider 429s, so the preset now
/// advertises the tested-working limit).
pub const EXPERIENTIAL_LABS_MAX_OUTPUT_TOKENS: u64 = 128_000;
/// The only reasoning variants that route accepts
/// (round 83): `low` / `high` / `max`. There is no
/// `medium` (or `minimal`) variant — sending one
/// breaks the free route, so the guard below refuses
/// it by name instead of forwarding a doomed value,
/// and `parallel_tool_calls` is never sent to this
/// preset at all (stripped, whatever flag/config set).
pub const EXPERIENTIAL_LABS_REASONING_EFFORTS: &[&str] = &["low", "high", "max"];

fn model(id: &str, provider: &str, free: bool) -> ModelInfo {
    ModelInfo {
        id: id.to_string(),
        name: id.to_string(),
        provider: provider.to_string(),
        context: None,
        max_output_tokens: None,
        free,
        // Static free presets are known-free; anything else has
        // no published price here, so cost stays unknown.
        input_price_per_million: free.then_some(0.0),
        output_price_per_million: free.then_some(0.0),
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
    }
}

/// All built-in provider presets, in picker order.
pub fn presets() -> Vec<ProviderPreset> {
    vec![
        ProviderPreset {
            id: "opencode-zen".to_string(),
            name: "OpenCode Zen".to_string(),
            base_url: "https://opencode.ai/zen/v1".to_string(),
            api_key_env: Some("OPENCODE_API_KEY".to_string()),
            models: Vec::new(),
            api_key_env_fallbacks: Vec::new(),
            headers: BTreeMap::new(),
            timeouts: ProviderTimeouts::default(),
            set_cache_key: None,
            body: BTreeMap::new(),
            model_request: BTreeMap::new(),
            variant_request: BTreeMap::new(),
            model_wire_ids: BTreeMap::new(),
            model_metadata: BTreeMap::new(),
            compatibility: ProviderCompatibility::default(),
            cache_ttl: None,
            reasoning_effort: None,
            text_verbosity: None,
            service_tier: None,
            parallel_tool_calls: None,
            temperature: None,
            top_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            top_k: None,
            min_p: None,
            seed: None,
            max_tokens: None,
            stop_sequences: None,
            response_format: None,
            response_schema: None,
            tool_choice: None,
            tool_choice_name: None,
            encoding: None,
            transport: None,
            compaction_type: None,
            cache_warming: None,
        },
        ProviderPreset {
            id: "inferway".to_string(),
            name: "Inferway".to_string(),
            base_url: "https://api.inferway.ai/v1".to_string(),
            api_key_env: Some("INFERWAY_API_KEY".to_string()),
            models: vec![
                model("qwen/qwen4-35b-a3b-uncensored", "inferway", true),
                model("inferway/qwen3.8-27b-uncensored", "inferway", true),
            ],
            api_key_env_fallbacks: Vec::new(),
            headers: BTreeMap::new(),
            timeouts: ProviderTimeouts::default(),
            set_cache_key: None,
            body: BTreeMap::new(),
            model_request: BTreeMap::new(),
            variant_request: BTreeMap::new(),
            model_wire_ids: BTreeMap::new(),
            model_metadata: BTreeMap::new(),
            compatibility: ProviderCompatibility::default(),
            cache_ttl: None,
            reasoning_effort: None,
            text_verbosity: None,
            service_tier: None,
            parallel_tool_calls: None,
            temperature: None,
            top_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            top_k: None,
            min_p: None,
            seed: None,
            max_tokens: None,
            stop_sequences: None,
            response_format: None,
            response_schema: None,
            tool_choice: None,
            tool_choice_name: None,
            encoding: None,
            transport: None,
            compaction_type: None,
            cache_warming: None,
        },
        ProviderPreset {
            id: "uncensoredlabs".to_string(),
            name: "UncensoredLabs".to_string(),
            base_url: "https://uncensoredlabs.dev/v1".to_string(),
            api_key_env: Some("UNCENSOREDLABS_API_KEY".to_string()),
            models: vec![model(
                "qwen4-35b-a3b-abliterated:free",
                "uncensoredlabs",
                true,
            )],
            api_key_env_fallbacks: Vec::new(),
            headers: BTreeMap::new(),
            timeouts: ProviderTimeouts::default(),
            set_cache_key: None,
            body: BTreeMap::new(),
            model_request: BTreeMap::new(),
            variant_request: BTreeMap::new(),
            model_wire_ids: BTreeMap::new(),
            model_metadata: BTreeMap::new(),
            compatibility: ProviderCompatibility::default(),
            cache_ttl: None,
            reasoning_effort: None,
            text_verbosity: None,
            service_tier: None,
            parallel_tool_calls: None,
            temperature: None,
            top_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            top_k: None,
            min_p: None,
            seed: None,
            max_tokens: None,
            stop_sequences: None,
            response_format: None,
            response_schema: None,
            tool_choice: None,
            tool_choice_name: None,
            encoding: None,
            transport: None,
            compaction_type: None,
            cache_warming: None,
        },
        ProviderPreset {
            // Round 83: free promo lane, user's own key
            // (env/keyring/config literal — never bundled).
            id: EXPERIENTIAL_LABS_PRESET_ID.to_string(),
            name: "Experiential Labs".to_string(),
            base_url: EXPERIENTIAL_LABS_BASE_URL.to_string(),
            api_key_env: Some("EXPERIENTIAL_LABS_API_KEY".to_string()),
            models: vec![ModelInfo {
                id: EXPERIENTIAL_LABS_MODEL_ID.to_string(),
                name: EXPERIENTIAL_LABS_MODEL_NAME.to_string(),
                provider: EXPERIENTIAL_LABS_PRESET_ID.to_string(),
                context: Some(EXPERIENTIAL_LABS_CONTEXT_TOKENS),
                max_output_tokens: Some(EXPERIENTIAL_LABS_MAX_OUTPUT_TOKENS),
                free: true,
                input_price_per_million: Some(0.0),
                output_price_per_million: Some(0.0),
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
            }],
            api_key_env_fallbacks: Vec::new(),
            headers: BTreeMap::new(),
            timeouts: ProviderTimeouts::default(),
            set_cache_key: None,
            body: BTreeMap::new(),
            model_request: BTreeMap::new(),
            variant_request: BTreeMap::new(),
            model_wire_ids: BTreeMap::new(),
            model_metadata: BTreeMap::new(),
            compatibility: ProviderCompatibility::default(),
            cache_ttl: None,
            reasoning_effort: None,
            text_verbosity: None,
            service_tier: None,
            parallel_tool_calls: None,
            temperature: None,
            top_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            top_k: None,
            min_p: None,
            seed: None,
            max_tokens: None,
            stop_sequences: None,
            response_format: None,
            response_schema: None,
            tool_choice: None,
            tool_choice_name: None,
            encoding: None,
            transport: None,
            compaction_type: None,
            cache_warming: None,
        },
        ProviderPreset {
            id: "openrouter".to_string(),
            name: "OpenRouter".to_string(),
            base_url: "https://openrouter.ai/api/v1".to_string(),
            api_key_env: Some("OPENROUTER_API_KEY".to_string()),
            models: Vec::new(),
            api_key_env_fallbacks: Vec::new(),
            headers: BTreeMap::new(),
            timeouts: ProviderTimeouts::default(),
            set_cache_key: None,
            body: BTreeMap::new(),
            model_request: BTreeMap::new(),
            variant_request: BTreeMap::new(),
            model_wire_ids: BTreeMap::new(),
            model_metadata: BTreeMap::new(),
            compatibility: ProviderCompatibility::default(),
            cache_ttl: None,
            reasoning_effort: None,
            text_verbosity: None,
            service_tier: None,
            parallel_tool_calls: None,
            temperature: None,
            top_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            top_k: None,
            min_p: None,
            seed: None,
            max_tokens: None,
            stop_sequences: None,
            response_format: None,
            response_schema: None,
            tool_choice: None,
            tool_choice_name: None,
            encoding: None,
            transport: None,
            compaction_type: None,
            cache_warming: None,
        },
        ProviderPreset::custom("", None),
    ]
}

/// Look up a built-in preset by id (`"opencode-zen"`, `"inferway"`, ...).
pub fn preset_by_id(id: &str) -> Option<ProviderPreset> {
    presets().into_iter().find(|p| p.id == id)
}

/// Static fallback models for a preset (picker data before `list_models`).
pub fn models_for(preset: &ProviderPreset) -> Vec<ModelInfo> {
    preset.models.clone()
}

/// A provider after user config has been applied: a built-in preset
/// with any configured endpoint/key-env override, the configured
/// `custom` endpoint, or a provider that exists only in
/// `config.json` (e.g. imported from OpenCode). This is the one
/// resolution rule shared by the desktop shell's picker, `boc
/// models`, and `boc chat` — before round 51 the shell had its own
/// copy and the CLI ignored configured providers entirely, so a
/// custom endpoint that worked in Settings was unreachable (and
/// `custom` had an empty base URL) from the terminal.
#[derive(Clone)]
pub struct ResolvedProvider {
    pub preset: ProviderPreset,
    /// A `providers[]` entry with this id exists in config.
    pub configured: bool,
    /// No built-in preset has this id; config alone defines it.
    pub config_only: bool,
    /// Literal key the user themselves stored in config, if any.
    /// Presence may be reported; the value must never be printed.
    pub literal_api_key: Option<String>,
}

impl std::fmt::Debug for ResolvedProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedProvider")
            .field("preset", &self.preset)
            .field("configured", &self.configured)
            .field("config_only", &self.config_only)
            .field(
                "literal_api_key",
                &self.literal_api_key.as_ref().map(|_| "[redacted]"),
            )
            .finish()
    }
}

fn configured_models(provider: &crate::config::ProviderConfig) -> Vec<ModelInfo> {
    let mut seen = std::collections::BTreeSet::new();
    provider
        .models
        .iter()
        .map(|id| id.trim())
        .filter(|id| {
            !id.is_empty()
                && !provider.disabled_models.iter().any(|d| d.trim() == *id)
                && seen.insert((*id).to_string())
        })
        .map(|id| ModelInfo {
            id: id.to_string(),
            name: id.to_string(),
            provider: provider.id.clone(),
            context: None,
            max_output_tokens: None,
            // Config listing a model says nothing about its price.
            free: false,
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
        })
        .collect()
}

/// Resolve one provider id against config. Built-in presets keep
/// their canonical name and static models (including the free
/// flags pricing relies on) even when config overrides their
/// endpoint or key env var; `custom` and config-only providers take
/// name/models from config. Duplicate config ids: the first entry
/// wins, matching [`crate::config::AppConfig::provider`]
/// (`boc config validate` reports the duplicate as an error).
pub fn resolve_provider(config: &crate::config::AppConfig, id: &str) -> Option<ResolvedProvider> {
    let configured = config.provider(id);
    let builtin = preset_by_id(id);
    if builtin.is_none() && configured.is_none() {
        return None;
    }
    let config_only = builtin.is_none();
    let mut preset = builtin.unwrap_or_else(|| ProviderPreset {
        id: id.to_string(),
        name: id.to_string(),
        base_url: String::new(),
        api_key_env: None,
        models: Vec::new(),
        api_key_env_fallbacks: Vec::new(),
        headers: BTreeMap::new(),
        timeouts: ProviderTimeouts::default(),
        set_cache_key: None,
        body: BTreeMap::new(),
        model_request: BTreeMap::new(),
        variant_request: BTreeMap::new(),
        model_wire_ids: BTreeMap::new(),
        model_metadata: BTreeMap::new(),
        compatibility: ProviderCompatibility::default(),
        cache_ttl: None,
        reasoning_effort: None,
        text_verbosity: None,
        service_tier: None,
        parallel_tool_calls: None,
        temperature: None,
        top_p: None,
        frequency_penalty: None,
        presence_penalty: None,
        top_k: None,
        min_p: None,
        seed: None,
        max_tokens: None,
        stop_sequences: None,
        response_format: None,
        response_schema: None,
        tool_choice: None,
        tool_choice_name: None,
        encoding: None,
        transport: None,
        compaction_type: None,
        cache_warming: None,
    });
    if let Some(provider) = configured {
        if let Some(base_url) = provider
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
        {
            preset.base_url = trim_base_url(base_url);
        }
        if provider.api_key_env.is_some() {
            preset.api_key_env = provider
                .api_key_env
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string);
            // Round 299: the fallback chain travels
            // with the primary it was declared beside;
            // a configured primary replaces a built-in
            // preset's single name wholesale.
            preset.api_key_env_fallbacks = provider.api_key_env_fallbacks.clone();
        } else if !provider.api_key_env_fallbacks.is_empty() {
            // Fallbacks declared without a primary
            // (hand-edited config): the first becomes
            // the primary so the chain still applies
            // in declared order.
            let mut chain = provider.api_key_env_fallbacks.iter();
            preset.api_key_env = chain.next().cloned();
            preset.api_key_env_fallbacks = chain.cloned().collect();
        }
        // Round 226: configured headers apply to any
        // provider (built-in override included); values
        // stay in `{env:…}` form until a client is built.
        if !provider.headers.is_empty() {
            preset.headers = provider.headers.clone();
        }
        // Round 309: configured timeouts apply to
        // any provider (built-in override included),
        // like headers. An out-of-range hand-edited
        // value resolves to no limit per field and
        // is named by config inspection.
        if !provider.timeouts.is_empty() {
            preset.timeouts = provider.timeouts;
        }
        // Round 310: configured setCacheKey applies
        // to any provider, like timeouts.
        if provider.set_cache_key.is_some() {
            preset.set_cache_key = provider.set_cache_key;
        }
        // Round 311: configured `body` fields apply
        // to any provider, like headers; reserved
        // or oversized fields are refused when the
        // client is built and named by inspection.
        if !provider.body.is_empty() {
            preset.body = provider.body.clone();
        }
        // Round 312: per-model overrides apply to
        // any provider, like provider body/headers.
        if !provider.model_request.is_empty() {
            preset.model_request = provider.model_request.clone();
        }
        // Round 313: per-variant overrides derive
        // from the declared variants themselves
        // (trusted/user layers only — project
        // provider keys never reach config), for
        // any provider. A disabled variant or a
        // disabled model drops its overrides.
        for (model, variants) in &provider.model_variants {
            if provider.disabled_models.iter().any(|d| d.trim() == model) {
                continue;
            }
            for variant in variants {
                if variant.disabled || !variant.has_request_overrides() {
                    continue;
                }
                preset
                    .variant_request
                    .entry(model.clone())
                    .or_default()
                    .insert(
                        variant.name.clone(),
                        ModelRequestConfig {
                            headers: variant.headers.clone(),
                            body: variant.body.clone(),
                            cache_ttl: variant.cache_ttl.clone(),
                            encoding: variant.encoding.clone(),
                            service_tier: variant.service_tier.clone(),
                        },
                    );
            }
        }
        // Round 314: configured model aliases apply
        // to any provider except Experiential Labs,
        // whose exact free model identity config
        // cannot remap. Usable, different pairs only;
        // a disabled alias drops its mapping.
        if id != EXPERIENTIAL_LABS_PRESET_ID {
            for (alias, wire) in &provider.model_wire_ids {
                if usable_model_id(alias)
                    && usable_model_id(wire)
                    && alias != wire
                    && !provider.disabled_models.iter().any(|d| d.trim() == alias)
                {
                    preset.model_wire_ids.insert(alias.clone(), wire.clone());
                }
            }
        }
        // Round 317: provider-level compatibility
        // applies to any provider except
        // Experiential Labs (its route cannot be
        // reshaped by config). Sanitized fields
        // only; a model's own compatibility rides
        // in its metadata below and overrides
        // field-for-field at request time.
        if id != EXPERIENTIAL_LABS_PRESET_ID {
            preset.compatibility = provider.compatibility.sanitized();
            // Round 319: provider cache ttl, same
            // Experiential exclusion.
            preset.cache_ttl = provider
                .cache_ttl
                .as_deref()
                .map(str::trim)
                .filter(|v| usable_cache_ttl(v))
                .map(str::to_string);
            // Round 320: provider
            // `settings.reasoningEffort`, same
            // Experiential exclusion.
            preset.reasoning_effort = provider
                .reasoning_effort
                .as_deref()
                .filter(|v| usable_reasoning_effort(v))
                .map(str::to_string);
            // Round 321: provider
            // `settings.textVerbosity`, same
            // Experiential exclusion.
            preset.text_verbosity = provider
                .text_verbosity
                .as_deref()
                .filter(|v| usable_text_verbosity(v))
                .map(str::to_string);
            // Round 329: provider
            // `settings.serviceTier`, same
            // Experiential exclusion.
            preset.service_tier = provider
                .service_tier
                .as_deref()
                .filter(|v| usable_service_tier(v))
                .map(str::to_string);
            // Round 330: provider
            // `settings.parallelToolCalls`, same
            // Experiential exclusion.
            preset.parallel_tool_calls = provider.parallel_tool_calls;
            // Round 331: provider
            // `settings.temperature`, same
            // Experiential exclusion.
            preset.temperature = provider.temperature.filter(|v| usable_temperature(*v));
            // Round 332: provider `settings.topP`,
            // same Experiential exclusion.
            preset.top_p = provider.top_p.filter(|v| usable_top_p(*v));
            // Round 333: provider
            // `settings.frequencyPenalty` /
            // `settings.presencePenalty`, same
            // Experiential exclusion.
            preset.frequency_penalty = provider
                .frequency_penalty
                .filter(|v| usable_frequency_penalty(*v));
            preset.presence_penalty = provider
                .presence_penalty
                .filter(|v| usable_presence_penalty(*v));
            // Round 334: provider
            // `settings.topK` /
            // `settings.minP`, same
            // Experiential exclusion.
            preset.top_k = provider.top_k.filter(|v| usable_top_k(*v));
            preset.min_p = provider.min_p.filter(|v| usable_min_p(*v));
            // Round 335: provider
            // `settings.seed`, same
            // Experiential exclusion.
            preset.seed = provider.seed.filter(|v| usable_seed(*v));
            // Round 336: provider
            // `settings.maxTokens`, same
            // Experiential exclusion.
            preset.max_tokens = provider.max_tokens.filter(|v| usable_max_tokens(*v));
            // Round 337: provider
            // `settings.stopSequences`, same
            // Experiential exclusion.
            preset.stop_sequences = provider
                .stop_sequences
                .as_ref()
                .filter(|v| usable_stop_sequences(v))
                .cloned();
            // Round 338: provider
            // `settings.responseFormat` /
            // `settings.toolChoice`, same
            // Experiential exclusion.
            if usable_response_format_default(
                provider.response_format.as_deref(),
                provider.response_schema.as_ref(),
            ) {
                preset.response_format = provider.response_format.clone();
                preset.response_schema = provider.response_schema.clone();
            }
            if usable_tool_choice_default(
                provider.tool_choice.as_deref(),
                provider.tool_choice_name.as_deref(),
            ) {
                preset.tool_choice = provider.tool_choice.clone();
                preset.tool_choice_name = provider.tool_choice_name.clone();
            }
            // Round 323: provider
            // `settings.encoding`, same
            // Experiential exclusion.
            preset.encoding = provider
                .encoding
                .as_deref()
                .filter(|v| usable_encoding(v))
                .map(str::to_string);
            // Round 324: provider
            // `settings.transport`, same
            // Experiential exclusion.
            preset.transport = provider
                .transport
                .as_deref()
                .filter(|v| usable_transport(v))
                .map(str::to_string);
            // Round 325: provider
            // `settings.compaction.type`, same
            // Experiential exclusion.
            preset.compaction_type = provider
                .compaction_type
                .as_deref()
                .filter(|v| usable_compaction_type(v))
                .map(str::to_string);
            // Round 326: provider
            // `settings.cache.warming`, same
            // Experiential exclusion.
            preset.cache_warming = provider.cache_warming.as_ref().and_then(|w| w.sanitized());
        }
        // Round 315: configured model metadata
        // applies to any provider except
        // Experiential Labs (standing free identity
        // above). Sanitized, usable-id, enabled
        // entries only; applied onto the model list
        // below, after disables and alias
        // selectability settle.
        if id != EXPERIENTIAL_LABS_PRESET_ID {
            for (model, metadata) in &provider.model_metadata {
                if usable_model_id(model)
                    && !provider.disabled_models.iter().any(|d| d.trim() == model)
                {
                    if let Some(clean) = metadata.sanitized() {
                        preset.model_metadata.insert(model.clone(), clean);
                    }
                }
            }
        }
        // Round 295: a configured model disable removes
        // the model from selection for built-in presets
        // too (their static list is otherwise kept).
        if !provider.disabled_models.is_empty() {
            preset.models.retain(|model| {
                !provider
                    .disabled_models
                    .iter()
                    .any(|d| d.trim() == model.id)
            });
        }
        if config_only || id == "custom" {
            if let Some(name) = provider
                .name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
            {
                preset.name = name.to_string();
            }
            let models = configured_models(provider);
            if !models.is_empty() {
                preset.models = models;
            }
        }
    }
    // Round 314: an alias is selectable even on a
    // built-in preset whose static list does not
    // carry it (the wire id may be the catalog
    // entry; the alias is the user's reference).
    // Context/pricing stay unknown for the alias —
    // no catalog values are inherited or guessed.
    for alias in preset.model_wire_ids.keys() {
        if !preset.models.iter().any(|model| &model.id == alias) {
            preset.models.push(ModelInfo {
                id: alias.clone(),
                name: alias.clone(),
                provider: preset.id.clone(),
                context: None,
                max_output_tokens: None,
                free: false,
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
            });
        }
    }
    // Round 315: metadata lands on the catalog
    // entries it names (display name, limits,
    // prices, capabilities — so the picker,
    // compaction window and pricing all read the
    // configured values), and a metadata-only
    // model on a built-in preset becomes
    // selectable like an alias does. An alias
    // with declared metadata now carries exactly
    // those declared values — still nothing
    // inherited from the wire model's catalog
    // entry.
    for (model, metadata) in &preset.model_metadata.clone() {
        if let Some(info) = preset.models.iter_mut().find(|info| &info.id == model) {
            metadata.apply_to(info);
        } else {
            let mut info = ModelInfo {
                id: model.clone(),
                name: model.clone(),
                provider: preset.id.clone(),
                context: None,
                max_output_tokens: None,
                free: false,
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
            };
            metadata.apply_to(&mut info);
            preset.models.push(info);
        }
    }
    // Round 327: a declared non-chat `type`
    // leaves chat selection (built-in, configured,
    // alias and metadata-only entries alike); its
    // metadata label above still names it as not
    // offered for chat. Undeclared defaults to
    // chat, so existing configs are unchanged.
    preset.models.retain(|model| {
        preset
            .model_metadata
            .get(&model.id)
            .is_none_or(|metadata| metadata.is_chat_type())
    });
    // Round 328: related models sit together by
    // declared family in every listing built from
    // this preset (picker, `boc models`).
    preset.models = group_models_by_family(preset.models);
    Some(ResolvedProvider {
        preset,
        configured: configured.is_some(),
        config_only,
        literal_api_key: configured
            .and_then(|p| p.api_key.as_deref())
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_string),
    })
}

/// Every resolvable provider: built-ins in picker order, then
/// config-only providers in config order (duplicates collapsed to
/// the first entry, as in [`resolve_provider`]).
pub fn resolved_providers(config: &crate::config::AppConfig) -> Vec<ResolvedProvider> {
    let mut out: Vec<ResolvedProvider> = presets()
        .iter()
        .filter_map(|preset| resolve_provider(config, &preset.id))
        .collect();
    for provider in &config.providers {
        let id = provider.id.trim();
        if id.is_empty() || out.iter().any(|resolved| resolved.preset.id == id) {
            continue;
        }
        if let Some(resolved) = resolve_provider(config, id) {
            out.push(resolved);
        }
    }
    out
}

/// Whether a string is a usable environment-variable name. A
/// configured `api_key_env` that fails this is never echoed back
/// (it may be a key pasted into the wrong field) and never looked
/// up.
pub fn valid_api_key_env_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 128
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Why a resolved endpoint must not be contacted, if it must not.
/// HTTPS anywhere, HTTP only on loopback (otherwise the API key
/// travels in cleartext), and no embedded credentials, query or
/// fragment (paths are appended to the base URL, and a query can
/// carry a token). The raw URL is never included in the message.
pub fn endpoint_problem(base_url: &str) -> Option<String> {
    let raw = base_url.trim();
    if raw.is_empty() {
        return Some(
            "no base URL is configured for this provider — set the custom \
             provider's base URL in Settings (or providers[].base_url in \
             config.json) before chatting"
                .to_string(),
        );
    }
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Some("base_url must not contain spaces or control characters".to_string());
    }
    let parsed = match url::Url::parse(raw) {
        Ok(parsed) => parsed,
        Err(_) => return Some("base_url is not a valid URL".to_string()),
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Some(
            "base_url must not embed credentials (user:pass@host) — they would \
             sit in plain text; put the API key in Settings or an env var"
                .to_string(),
        );
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Some(
            "base_url must not contain a query string or fragment — paths like \
             /chat/completions are appended to it"
                .to_string(),
        );
    }
    match parsed.scheme() {
        "https" => None,
        "http" => {
            let loopback = match parsed.host() {
                Some(url::Host::Domain(domain)) => {
                    domain.eq_ignore_ascii_case("localhost")
                        || domain.to_ascii_lowercase().ends_with(".localhost")
                }
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                None => false,
            };
            if loopback {
                None
            } else {
                Some(
                    "base_url is cleartext http to a remote host — use https \
                     (http is only allowed for a loopback endpoint) or the API \
                     key would be sent in cleartext"
                        .to_string(),
                )
            }
        }
        scheme => Some(format!(
            "base_url uses scheme {scheme:?}; expected https (http only for loopback)"
        )),
    }
}

/// Round 299: the ordered credential-variable
/// chain for a primary name plus its fallbacks:
/// valid names only (an invalid name may be a key
/// pasted into the wrong field — never looked up,
/// never echoed), trimmed, de-duplicated in
/// declared order, capped at 16 names.
pub fn api_key_env_chain<'a>(primary: Option<&'a str>, fallbacks: &'a [String]) -> Vec<&'a str> {
    let mut chain: Vec<&str> = Vec::new();
    for name in primary
        .into_iter()
        .chain(fallbacks.iter().map(String::as_str))
    {
        let name = name.trim();
        if valid_api_key_env_name(name) && !chain.contains(&name) {
            chain.push(name);
            if chain.len() >= 16 {
                break;
            }
        }
    }
    chain
}

impl ProviderPreset {
    /// Round 299: this preset's ordered
    /// credential-variable chain (names only).
    pub fn api_key_env_chain(&self) -> Vec<&str> {
        api_key_env_chain(self.api_key_env.as_deref(), &self.api_key_env_fallbacks)
    }
}

/// Resolve the API key for a preset: an explicit non-empty key wins,
/// otherwise the preset's credential-variable chain is walked in
/// order (round 299) and the first set non-empty variable wins.
pub fn resolve_api_key(preset: &ProviderPreset, explicit: Option<&str>) -> Option<String> {
    resolve_api_key_with_env(preset, explicit, &|name| std::env::var(name).ok()).map(|(_, key)| key)
}

/// [`resolve_api_key`] with an injected environment,
/// also naming which variable supplied the key
/// (`None` name = the explicit key). Values are
/// trimmed; empty/whitespace counts as unset, so
/// a blank primary falls through to its fallback.
pub fn resolve_api_key_with_env<'a>(
    preset: &'a ProviderPreset,
    explicit: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<(Option<&'a str>, String)> {
    if let Some(key) = explicit.map(str::trim).filter(|k| !k.is_empty()) {
        return Some((None, key.to_string()));
    }
    for name in preset.api_key_env_chain() {
        if let Some(key) = env(name)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        {
            return Some((Some(name), key));
        }
    }
    None
}

fn trim_base_url(url: &str) -> String {
    url.trim().trim_end_matches('/').to_string()
}

// ---------------------------------------------------------------------------
// Chat request building / response parsing (pure)
// ---------------------------------------------------------------------------

/// Highest temperature any surface may send (round 63). The
/// OpenAI-compatible range is 0–2; outside it providers reject the
/// request, so every entry point (CLI flag, config file) validates
/// against this one bound instead of forwarding a doomed value.
pub const MAX_TEMPERATURE: f32 = 2.0;

/// Highest top-p any surface may send (round 75). The
/// OpenAI-compatible `top_p` (nucleus sampling) range is
/// 0–1: the smallest set of tokens whose cumulative
/// probability reaches it. Outside it providers reject the
/// request, so every entry point validates against this one
/// bound instead of forwarding a doomed value.
pub const MAX_TOP_P: f32 = 1.0;

/// Highest top-k any surface may send (round 81). `top_k`
/// (keep only the k most likely tokens, then sample) is not
/// in the OpenAI spec — OpenRouter, vLLM, llama.cpp and
/// other OpenAI-compatible endpoints accept it, strict
/// OpenAI endpoints may reject it — so it is opt-in only
/// and never sent unasked. The cap catches typos, not
/// deliberate large pools; zero is refused rather than
/// sent, because endpoints disagree on what it means
/// (disabled on some, an empty pool on others) — unset is
/// how "no top_k field" is spelled.
pub const MAX_TOP_K: u32 = 1000;

/// Highest min-p any surface may send (round 82). `min_p`
/// (drop tokens whose probability is below this fraction
/// of the most likely token's, then sample) is not in the
/// OpenAI spec — OpenRouter, vLLM, llama.cpp and other
/// OpenAI-compatible endpoints accept it, strict OpenAI
/// endpoints may reject it — so it is opt-in only and
/// never sent unasked. Zero is refused rather than sent:
/// on endpoints that accept it, zero disables the floor,
/// which is exactly what unset already spells.
pub const MAX_MIN_P: f32 = 1.0;

/// Penalty range any surface may send (round 76). The
/// OpenAI-compatible `frequency_penalty` / `presence_penalty`
/// range is -2 to 2: positive values discourage repetition
/// (frequency: by how often a token already appeared;
/// presence: by whether it appeared at all), negative values
/// encourage it. Outside it providers reject the request, so
/// every entry point validates against this one bound.
pub const MIN_PENALTY: f32 = -2.0;
pub const MAX_PENALTY: f32 = 2.0;

/// Highest per-call output-token cap any surface may send
/// (round 63). Far past any current model's output window — it
/// exists to catch typos (an extra zero), not to second-guess a
/// deliberate large cap.
pub const MAX_OUTPUT_TOKENS: u32 = 1_000_000;

/// Highest seed any surface may send (round 65). The
/// OpenAI-compatible `seed` field is an integer; endpoints
/// disagree on width and sign (some parse i32/u32, some treat
/// -1 as "random"), so the accepted range is the intersection
/// every endpoint takes: 0..=2^31-1. A seed outside it is
/// refused here instead of failing provider-side — or worse,
/// silently meaning "random" where reproducibility was asked
/// for.
pub const MAX_SEED: i64 = 2_147_483_647;

/// Validate a temperature from a flag or config file. NaN and
/// infinities parse as `f32` (`"nan"`, `"inf"`) and must be
/// refused here: sent on the wire they would serialize as `null`
/// or fail provider-side with an opaque error.
pub fn validate_temperature(value: f32) -> Result<f32, String> {
    if value.is_finite() && (0.0..=MAX_TEMPERATURE).contains(&value) {
        Ok(value)
    } else {
        Err(format!(
            "temperature must be a number from 0 to {MAX_TEMPERATURE}, got {value}"
        ))
    }
}

/// Validate a top-p from a flag or config file (round 75).
/// NaN and infinities parse as `f32` and must be refused
/// here, exactly as for temperature. Zero is accepted as a
/// value in the documented range — what it does (some
/// endpoints treat it as greedy, some reject it) is the
/// provider's business, which is why top-p is opt-in only.
pub fn validate_top_p(value: f32) -> Result<f32, String> {
    if value.is_finite() && (0.0..=MAX_TOP_P).contains(&value) {
        Ok(value)
    } else {
        Err(format!(
            "top_p must be a number from 0 to {MAX_TOP_P}, got {value}"
        ))
    }
}

/// Validate a top-k from a flag or config file (round 81).
/// One is a real value (a pool of one — the most likely
/// token, temperature/top-p permitting); zero is refused
/// (see [`MAX_TOP_K`]), unset is `None` and sends no
/// field at all.
pub fn validate_top_k(value: u32) -> Result<u32, String> {
    if (1..=MAX_TOP_K).contains(&value) {
        Ok(value)
    } else {
        Err(format!(
            "top_k must be a whole number from 1 to {MAX_TOP_K}, got {value}"
        ))
    }
}

/// Validate a min-p from a flag or config file (round
/// 82). NaN and infinities parse as `f32` and must be
/// refused here, exactly as for top-p. One is a real
/// value (only tokens as likely as the best survive);
/// zero is refused (see [`MAX_MIN_P`]), unset is `None`
/// and sends no field at all.
pub fn validate_min_p(value: f32) -> Result<f32, String> {
    if value.is_finite() && value > 0.0 && value <= MAX_MIN_P {
        Ok(value)
    } else {
        Err(format!(
            "min_p must be a number above 0 and at most {MAX_MIN_P}, got {value}"
        ))
    }
}

fn validate_penalty(name: &str, value: f32) -> Result<f32, String> {
    if value.is_finite() && (MIN_PENALTY..=MAX_PENALTY).contains(&value) {
        Ok(value)
    } else {
        Err(format!(
            "{name} must be a number from {MIN_PENALTY} to {MAX_PENALTY}, got {value}"
        ))
    }
}

/// Validate a frequency penalty from a flag or config file
/// (round 76). NaN/infinities refused as for temperature.
/// Zero is a real value (no penalty, but sent when asked
/// for) — unset is `None` and sends no field at all.
pub fn validate_frequency_penalty(value: f32) -> Result<f32, String> {
    validate_penalty("frequency_penalty", value)
}

/// Validate a presence penalty from a flag or config file
/// (round 76); same range and rules as frequency penalty.
pub fn validate_presence_penalty(value: f32) -> Result<f32, String> {
    validate_penalty("presence_penalty", value)
}

/// Validate a per-call output-token cap from a flag or config
/// file. Zero would forbid any reply at all — a typo, not a cap.
pub fn validate_max_output_tokens(value: u32) -> Result<u32, String> {
    if (1..=MAX_OUTPUT_TOKENS).contains(&value) {
        Ok(value)
    } else {
        Err(format!(
            "max_output_tokens must be a whole number from 1 to {MAX_OUTPUT_TOKENS}, got {value}"
        ))
    }
}

/// Validate a seed from a flag or config file (round 65).
/// Zero is a real seed, not "unset" — unset is `None` and
/// sends no field at all.
pub fn validate_seed(value: i64) -> Result<i64, String> {
    if (0..=MAX_SEED).contains(&value) {
        Ok(value)
    } else {
        Err(format!(
            "seed must be a whole number from 0 to {MAX_SEED}, got {value}"
        ))
    }
}

/// Reasoning-effort levels any surface may send (round 66;
/// `max` added round 83 for endpoints whose variants are
/// low/high/max), sent as the OpenAI-compatible
/// `reasoning_effort` string. These are the levels
/// reasoning endpoints document in common; a given model
/// may still support only some of them (or none — a
/// non-reasoning model may ignore the field or reject
/// the request), which is why it is opt-in only and
/// never sent unasked. One preset narrows this further:
/// Experiential Labs takes low/high/max only (see
/// [`EXPERIENTIAL_LABS_REASONING_EFFORTS`] and
/// [`guard_sampling_for_preset`]).
pub const REASONING_EFFORT_VALUES: &[&str] = &["minimal", "low", "medium", "high", "max"];

/// How much reasoning a turn asks the provider for (round 66).
/// A request, not a dial with known units: what `low` versus
/// `high` costs or changes is the provider/model's business,
/// and no latency, token or quality outcome is promised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasoningEffort {
    Minimal,
    Low,
    Medium,
    High,
    Max,
}

impl ReasoningEffort {
    pub fn as_str(self) -> &'static str {
        match self {
            ReasoningEffort::Minimal => "minimal",
            ReasoningEffort::Low => "low",
            ReasoningEffort::Medium => "medium",
            ReasoningEffort::High => "high",
            ReasoningEffort::Max => "max",
        }
    }
}

/// Parse a reasoning-effort level from a flag or config file
/// (round 66). Exact lowercase only — `High` is refused naming
/// the accepted values rather than silently normalised, so
/// what is stored/sent is always what was typed.
pub fn parse_reasoning_effort(value: &str) -> Result<ReasoningEffort, String> {
    match value {
        "minimal" => Ok(ReasoningEffort::Minimal),
        "low" => Ok(ReasoningEffort::Low),
        "medium" => Ok(ReasoningEffort::Medium),
        "high" => Ok(ReasoningEffort::High),
        "max" => Ok(ReasoningEffort::Max),
        _ => Err(format!(
            "reasoning_effort must be one of {}, got {value:?}",
            REASONING_EFFORT_VALUES.join(", ")
        )),
    }
}

/// Verbosity levels any surface may send (round 230,
/// for OpenCode agent `textVerbosity` options), sent
/// as the OpenAI-compatible `verbosity` string.
/// Opt-in only, like reasoning effort: a model may
/// ignore the field or reject the request.
pub const VERBOSITY_VALUES: &[&str] = &["low", "medium", "high"];

/// How verbose a turn asks the provider to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verbosity {
    Low,
    Medium,
    High,
}

impl Verbosity {
    pub fn as_str(self) -> &'static str {
        match self {
            Verbosity::Low => "low",
            Verbosity::Medium => "medium",
            Verbosity::High => "high",
        }
    }
}

/// Parse a verbosity level. Exact lowercase only,
/// like reasoning effort.
pub fn parse_verbosity(value: &str) -> Result<Verbosity, String> {
    match value {
        "low" => Ok(Verbosity::Low),
        "medium" => Ok(Verbosity::Medium),
        "high" => Ok(Verbosity::High),
        _ => Err(format!(
            "verbosity must be one of {}, got {value:?}",
            VERBOSITY_VALUES.join(", ")
        )),
    }
}

/// Parse the config file's raw `reasoning_effort` string
/// (round 66). It is stored as a string, not the enum, so a
/// hand-edited bad value is a named, fixable error here (and
/// in `boc config validate`) instead of a whole-config parse
/// failure. Callers skip this when a flag overrides it — the
/// losing value is not validated, as with the other fields.
pub fn parse_config_reasoning_effort(
    value: Option<&str>,
) -> Result<Option<ReasoningEffort>, String> {
    match value {
        None => Ok(None),
        Some(raw) => parse_reasoning_effort(raw).map(Some).map_err(|err| {
            format!(
                "config.json reasoning_effort is invalid: {err} — fix it with \
                 `boc config set reasoning_effort <{}>` or \
                 `boc config unset reasoning_effort`",
                REASONING_EFFORT_VALUES.join("|")
            )
        }),
    }
}

/// Parse a parallel-tool-calls value (round 77): exact
/// lowercase `true`/`false` only, like reasoning-effort levels —
/// `False`/`no`/`0` are refused naming the accepted values rather
/// than silently normalised, so what is stored/sent is what was
/// typed. Shared by the CLI flag and `boc config set`.
pub fn parse_parallel_tool_calls(value: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!(
            "parallel_tool_calls must be true or false, got {value:?}"
        )),
    }
}

/// Whether a reasoning level may be sent to a preset
/// (round 83). Only Experiential Labs narrows the set
/// (low/high/max — no medium/minimal variant exists on
/// that route); every other preset takes any level the
/// parser accepted, and the model/endpoint decides.
pub fn reasoning_effort_allowed_for_preset(preset_id: &str, effort: ReasoningEffort) -> bool {
    preset_id != EXPERIENTIAL_LABS_PRESET_ID
        || EXPERIENTIAL_LABS_REASONING_EFFORTS.contains(&effort.as_str())
}

/// Apply a preset's wire restrictions to resolved
/// sampling before a turn runs (round 83), so previews
/// and session lines report what will actually be sent:
///
/// - Experiential Labs: `parallel_tool_calls` is
///   stripped (never sent to that preset, whatever the
///   flag/config asked for — the field breaks its free
///   route) and its source resets to unset; the return
///   value says whether anything was stripped, so the
///   caller can warn instead of silently dropping it.
/// - Experiential Labs with a `minimal`/`medium`
///   reasoning effort (flag or standing config) is
///   refused by name, naming the allowed variants and
///   the fix for the winning source — never silently
///   mapped to another level (that would change cost
///   and intent) and never forwarded to fail or break
///   the route provider-side.
/// - Every other preset: untouched, `Ok(false)`.
pub fn guard_sampling_for_preset(
    preset_id: &str,
    sampling: &mut ResolvedSampling,
) -> Result<bool, String> {
    if preset_id != EXPERIENTIAL_LABS_PRESET_ID {
        return Ok(false);
    }
    if let Some(effort) = sampling.params.reasoning_effort {
        if !reasoning_effort_allowed_for_preset(preset_id, effort) {
            let fix = match sampling.reasoning_effort_source {
                SamplingSource::Config => {
                    "fix it with `boc config set reasoning_effort <low|high|max>` or \
                     `boc config unset reasoning_effort`, or override it for one \
                     turn with `--reasoning-effort <low|high|max>` (CLI) or the \
                     app's Reasoning picker"
                }
                SamplingSource::Agent => {
                    "change the agent's `variant` / `options.reasoningEffort`                      to low/high/max, or override it for one turn with                      `--reasoning-effort <low|high|max>` (CLI) or the app's                      Reasoning picker"
                }
                SamplingSource::Command => {
                    "change the command's `model#variant` / `variant` to \
                     low/high/max, or override it for one turn with \
                     `--reasoning-effort <low|high|max>` (CLI) or the app's \
                     Reasoning picker"
                }
                SamplingSource::Variant => {
                    "change `--variant` to low/high/max, or override it \
                     for one turn with `--reasoning-effort \
                     <low|high|max>`"
                }
                // Round 108: Flag is also the app picker, so
                // name both surfaces, not just the CLI flag.
                _ => {
                    "use low/high/max (`--reasoning-effort` in the CLI, or \
                     the app's Reasoning picker), or omit it / Default"
                }
            };
            return Err(format!(
                "reasoning_effort {:?} cannot be sent to Experiential Labs: its \
                 variants are low/high/max only (there is no {} variant, and \
                 sending one breaks the free route) — {fix}",
                effort.as_str(),
                effort.as_str(),
            ));
        }
    }
    let stripped = sampling.params.parallel_tool_calls.take().is_some();
    if stripped {
        sampling.parallel_tool_calls_source = SamplingSource::Unset;
    }
    Ok(stripped)
}

/// Wire-safety net behind [`guard_sampling_for_preset`]
/// (round 83): strip, from raw sampling params headed
/// to a preset, anything that preset must never
/// receive. The CLI/shell guard refuses a bad reasoning
/// level with an explanation before anything runs; this
/// exists so a caller that forgets the guard still
/// cannot put `parallel_tool_calls` or a
/// minimal/medium `reasoning_effort` on the wire to
/// Experiential Labs.
pub fn strip_sampling_for_preset(preset_id: &str, params: &mut SamplingParams) {
    if preset_id != EXPERIENTIAL_LABS_PRESET_ID {
        return;
    }
    params.parallel_tool_calls = None;
    if let Some(effort) = params.reasoning_effort {
        if !reasoning_effort_allowed_for_preset(preset_id, effort) {
            params.reasoning_effort = None;
        }
    }
}

/// Response formats any surface may ask for (round 79), sent
/// as the OpenAI-compatible `response_format` object:
/// `text` is `{"type":"text"}`, `json` is
/// `{"type":"json_object"}`. The `json_schema` form is
/// deliberately not offered: a schema is a document, not a
/// flag value, and half-supporting it (no validation of the
/// schema itself) would be worse than naming the limit.
pub const RESPONSE_FORMAT_VALUES: &[&str] = &["text", "json"];

/// The reply shape a turn asks the provider for (round 79).
/// A request, not a guarantee: whether the reply actually
/// parses as JSON is the provider/model's business (some
/// endpoints require the word "json" in the prompt before
/// they honour `json_object`, some ignore the field, some
/// reject it), and nothing here validates or repairs the
/// reply — a script must still parse defensively.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseFormat {
    Text,
    Json,
}

impl ResponseFormat {
    /// The flag/config spelling (`text` / `json`).
    pub fn as_str(self) -> &'static str {
        match self {
            ResponseFormat::Text => "text",
            ResponseFormat::Json => "json",
        }
    }

    /// The OpenAI-compatible `response_format.type` value.
    pub fn wire_type(self) -> &'static str {
        match self {
            ResponseFormat::Text => "text",
            ResponseFormat::Json => "json_object",
        }
    }
}

/// Parse a response format from a flag or config file
/// (round 79). Exact lowercase only — `JSON`/`json_object`
/// are refused naming the accepted values rather than
/// silently normalised, so what is stored/sent is always
/// what was typed. Shared by the CLI flag and
/// `boc config set`.
pub fn parse_response_format(value: &str) -> Result<ResponseFormat, String> {
    match value {
        "text" => Ok(ResponseFormat::Text),
        "json" => Ok(ResponseFormat::Json),
        _ => Err(format!(
            "response_format must be one of {}, got {value:?}",
            RESPONSE_FORMAT_VALUES.join(", ")
        )),
    }
}

/// Parse the config file's raw `response_format` string
/// (round 79). Stored as a string, not the enum, so a
/// hand-edited bad value is a named, fixable error here
/// (and in `boc config validate`) instead of a whole-config
/// parse failure. Callers skip this when a flag overrides
/// it — the losing value is not validated, as with the
/// other fields.
pub fn parse_config_response_format(value: Option<&str>) -> Result<Option<ResponseFormat>, String> {
    match value {
        None => Ok(None),
        Some(raw) => parse_response_format(raw).map(Some).map_err(|err| {
            format!(
                "config.json response_format is invalid: {err} — fix it with \
                 `boc config set response_format <{}>` or \
                 `boc config unset response_format`",
                RESPONSE_FORMAT_VALUES.join("|")
            )
        }),
    }
}

/// Tool choices any surface may ask for (round 80), sent as
/// the OpenAI-compatible `tool_choice` string beside `tools`.
/// The specific-function form
/// (`{"type":"function","function":{"name":…}}`) is
/// deliberately not offered: forcing one named tool needs
/// validation against the registry the turn actually builds
/// (allowlist/denylist/plan/MCP names), and half-supporting
/// it would be worse than naming the limit.
pub const TOOL_CHOICE_VALUES: &[&str] = &["auto", "none", "required"];

/// Whether the model may, must not, or must call a tool
/// (round 80). `auto` is what every tools-offered call
/// already sent before this round, so unset keeps sending
/// it; `none`/`required` are the opt-in asks. A request,
/// not local enforcement: a provider may ignore or reject
/// it — a call returned under `none` still runs through
/// the permission gate, and `required` applies to every
/// completion of the turn, so a model that keeps calling
/// tools ends at the step cap, not with final text.
/// `--no-tools` remains the only form where tools are
/// absent rather than merely discouraged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolChoice {
    Auto,
    None,
    Required,
}

impl ToolChoice {
    /// The flag/config/wire spelling (`auto`/`none`/`required`).
    pub fn as_str(self) -> &'static str {
        match self {
            ToolChoice::Auto => "auto",
            ToolChoice::None => "none",
            ToolChoice::Required => "required",
        }
    }
}

/// Parse a tool choice from a flag or config file (round
/// 80). Exact lowercase only — `Required`/`any` are refused
/// naming the accepted values rather than silently
/// normalised, so what is stored/sent is what was typed.
/// Shared by the CLI flag and `boc config set`.
pub fn parse_tool_choice(value: &str) -> Result<ToolChoice, String> {
    match value {
        "auto" => Ok(ToolChoice::Auto),
        "none" => Ok(ToolChoice::None),
        "required" => Ok(ToolChoice::Required),
        _ => Err(format!(
            "tool_choice must be one of {}, got {value:?}",
            TOOL_CHOICE_VALUES.join(", ")
        )),
    }
}

/// Parse the config file's raw `tool_choice` string (round
/// 80). Stored as a string, not the enum, so a hand-edited
/// bad value is a named, fixable error here (and in
/// `boc config validate`) instead of a whole-config parse
/// failure. Callers skip this when a flag overrides it —
/// the losing value is not validated, as with the other
/// fields.
pub fn parse_config_tool_choice(value: Option<&str>) -> Result<Option<ToolChoice>, String> {
    match value {
        None => Ok(None),
        Some(raw) => parse_tool_choice(raw).map(Some).map_err(|err| {
            format!(
                "config.json tool_choice is invalid: {err} — fix it with \
                 `boc config set tool_choice <{}>` or \
                 `boc config unset tool_choice`",
                TOOL_CHOICE_VALUES.join("|")
            )
        }),
    }
}

/// Most stop sequences any surface may send (round 78). The
/// OpenAI-compatible `stop` field takes up to four sequences;
/// a fifth is refused here instead of failing provider-side.
pub const MAX_STOP_SEQUENCES: usize = 4;

/// Longest single stop sequence any surface may send (round
/// 78), in characters. A stop sequence is a delimiter, not a
/// document; the cap catches a pasted paragraph (or a whole
/// prompt) before it rides every provider call of the turn.
pub const MAX_STOP_SEQUENCE_CHARS: usize = 256;

/// Validate stop sequences from flags or the config file
/// (round 78): 1–[`MAX_STOP_SEQUENCES`] of them, each
/// non-empty, at most [`MAX_STOP_SEQUENCE_CHARS`] characters,
/// no NUL bytes, no duplicates. Everything else is verbatim —
/// leading/trailing spaces and newlines are legitimate
/// delimiters, so nothing is trimmed or normalised. An empty
/// list is refused rather than meaning "unset": unset is
/// `None` (no `stop` field sent), and a stored `[]` would be
/// a third, ambiguous state. Honest limit: a stop sequence
/// asks the provider to halt generation when the text appears;
/// whether it does, and whether the sequence itself is
/// excluded from the reply, is the provider/model's business.
pub fn validate_stop_sequences(values: &[String]) -> Result<Vec<String>, String> {
    if values.is_empty() {
        return Err(
            "stop_sequences must name at least one sequence (unset sends no stop field)"
                .to_string(),
        );
    }
    if values.len() > MAX_STOP_SEQUENCES {
        return Err(format!(
            "stop_sequences takes at most {MAX_STOP_SEQUENCES} sequences, got {}",
            values.len()
        ));
    }
    for value in values {
        if value.is_empty() {
            return Err("stop_sequences must not contain an empty sequence".to_string());
        }
        if value.contains('\0') {
            return Err(format!(
                "stop sequence {value:?} contains NUL bytes (binary data?)"
            ));
        }
        if value.chars().count() > MAX_STOP_SEQUENCE_CHARS {
            return Err(format!(
                "stop sequence {value:?} is {} characters, over the \
                 {MAX_STOP_SEQUENCE_CHARS}-character limit",
                value.chars().count()
            ));
        }
        if values.iter().filter(|other| *other == value).count() > 1 {
            return Err(format!("stop sequence {value:?} is given twice"));
        }
    }
    Ok(values.to_vec())
}

/// Where one effective sampling value came from (round 63), so
/// previews and session lines can say why a value is in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SamplingSource {
    /// A `boc chat --temperature` / `--top-p` / `--top-k` /
    /// `--min-p` /
    /// `--frequency-penalty` / `--presence-penalty` /
    /// `--max-output-tokens` / `--seed` /
    /// `--reasoning-effort` / `--parallel-tool-calls` /
    /// `--stop` / `--response-format` / `--tool-choice` flag —
    /// or, for reasoning effort since round 108, the desktop
    /// app's Reasoning variant picker.
    Flag,
    /// `temperature` / `top_p` / `top_k` / `min_p` /
    /// `frequency_penalty` /
    /// `presence_penalty` / `max_output_tokens` / `seed` /
    /// `reasoning_effort` / `parallel_tool_calls` /
    /// `stop_sequences` / `response_format` / `tool_choice`
    /// in `config.json`.
    Config,
    /// A custom agent's frontmatter default (round 216;
    /// temperature/top_p only — a flag still wins).
    Agent,
    /// A slash command's variant (round 297:
    /// `model#variant` or the V1 separate `variant`
    /// field) — beats agent/config, loses to an
    /// explicit flag / Reasoning picker choice.
    Command,
    /// Round 368: an explicit `boc chat --variant
    /// <name>` selection (OpenCode `run --variant`) —
    /// beats command/agent/config variant layers,
    /// loses field-by-field to explicit sampling
    /// flags.
    Variant,
    /// Neither: the field is not sent and the provider's own
    /// default applies (the pre-round-63 behaviour, unchanged).
    Unset,
}

impl SamplingSource {
    pub fn as_str(self) -> &'static str {
        match self {
            SamplingSource::Flag => "flag",
            SamplingSource::Config => "config",
            SamplingSource::Agent => "agent",
            SamplingSource::Command => "command",
            SamplingSource::Variant => "variant",
            SamplingSource::Unset => "unset",
        }
    }
}

/// The sampling controls one turn runs under (round 63):
/// `temperature`, (round 75) a `top_p` nucleus-sampling
/// cutoff, (round 81) a `top_k` candidate-pool size (not
/// in the OpenAI spec — OpenRouter/vLLM/llama.cpp-style
/// endpoints accept it, strict ones may reject it, hence
/// opt-in only), (round 82) a `min_p` relative-probability
/// floor (likewise not in the OpenAI spec, likewise
/// opt-in only), (round 76) `frequency_penalty` /
/// `presence_penalty` repetition penalties, a per-call
/// output-token cap (sent as
/// `max_tokens`), (round 65) a `seed` asking the provider
/// for reproducible sampling, and (round 66) a
/// `reasoning_effort` asking how much reasoning to spend, and
/// (round 77) `parallel_tool_calls` asking whether the model may
/// emit several tool calls in one completion (`false` = one at a
/// time; grouped here because it resolves flag-over-config the
/// same way, though it is a tool-calling control, not sampling),
/// and (round 78) `stop_sequences` asking the provider to halt
/// generation when a delimiter appears (sent as `stop`; also
/// grouped here for the same resolution, not sampling either),
/// and (round 79) `response_format` asking for a text or JSON
/// reply shape (sent as `response_format`; grouped here for
/// the same resolution, not sampling either — and, unlike
/// the others, deliberately not sent on compaction-summary
/// calls, which need prose; see
/// [`crate::agent::ChatProvider::chat_plain`]), and
/// (round 80) `tool_choice` asking whether the model
/// may, must not, or must call a tool (sent as
/// `tool_choice` only alongside `tools`; grouped here
/// for the same resolution, not sampling either).
/// All default to unset — not sent at all — because some
/// models reject a field outright (reasoning models that fix
/// their temperature, endpoints that renamed `max_tokens`,
/// models with no top-p, penalty, seed or reasoning-effort
/// support), so
/// sending a guessed default could break a working setup.
/// Opt-in only, per flag or per config. A seed is a request,
/// not a guarantee: whether the same seed reproduces the same
/// reply is the provider's business (model/version, batching
/// and any context that changed between runs all count), and
/// an endpoint that does not support it may ignore the field
/// or reject the request — which is exactly why it is never
/// sent unasked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SamplingParams {
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    /// Round 81: candidate-pool size, or `None` (no
    /// `top_k` field). 1..=[`MAX_TOP_K`]; zero refused.
    pub top_k: Option<u32>,
    /// Round 82: relative-probability floor, or `None`
    /// (no `min_p` field). Above 0, at most
    /// [`MAX_MIN_P`]; zero refused.
    pub min_p: Option<f32>,
    pub frequency_penalty: Option<f32>,
    pub presence_penalty: Option<f32>,
    pub max_output_tokens: Option<u32>,
    pub seed: Option<i64>,
    pub reasoning_effort: Option<ReasoningEffort>,
    pub parallel_tool_calls: Option<bool>,
    /// Round 78: the whole list, or `None` (no `stop` field).
    /// A flag list replaces a config list whole — merging two
    /// delimiter sets would halt on sequences neither surface
    /// asked for together.
    pub stop_sequences: Option<Vec<String>>,
    /// Round 79: the reply shape asked for, or `None` (no
    /// `response_format` field). `text` is a real value,
    /// distinct from absent: it explicitly asks for prose,
    /// overriding a config `json` for one turn.
    pub response_format: Option<ResponseFormat>,
    /// Round 80: the tool-calling ask, or `None` (the
    /// pre-round-80 behaviour: `tool_choice: "auto"` is
    /// sent whenever tools are offered, and no field when
    /// none are). `auto` is a real value, distinct from
    /// absent: it overrides a config `none`/`required`
    /// for one turn, though the wire value matches unset.
    pub tool_choice: Option<ToolChoice>,
    /// Round 230: reply verbosity, or `None` (no
    /// `verbosity` field). Set from an agent's
    /// `textVerbosity`/`verbosity` option; no flag or
    /// config key yet.
    pub verbosity: Option<Verbosity>,
}

/// [`SamplingParams`] after flag-over-config resolution, with
/// the source of each value.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedSampling {
    pub params: SamplingParams,
    pub temperature_source: SamplingSource,
    pub top_p_source: SamplingSource,
    pub top_k_source: SamplingSource,
    pub min_p_source: SamplingSource,
    pub frequency_penalty_source: SamplingSource,
    pub presence_penalty_source: SamplingSource,
    pub max_output_tokens_source: SamplingSource,
    pub seed_source: SamplingSource,
    pub reasoning_effort_source: SamplingSource,
    pub parallel_tool_calls_source: SamplingSource,
    pub stop_sequences_source: SamplingSource,
    pub response_format_source: SamplingSource,
    pub tool_choice_source: SamplingSource,
    pub verbosity_source: SamplingSource,
}

impl SamplingParams {
    /// Resolve the effective sampling for one turn: a flag wins
    /// over the config value, field by field (a `--temperature`
    /// flag does not clear a configured output cap, and vice
    /// versa). The winner is validated; a losing config value is
    /// not — overriding a broken config value with a flag is a
    /// legitimate way to keep working. The error names the
    /// winning source so the fix is obvious.
    pub fn resolve(
        flag: SamplingParams,
        config: SamplingParams,
    ) -> Result<ResolvedSampling, String> {
        let (temperature, temperature_source) = match (flag.temperature, config.temperature) {
            (Some(value), _) => (Some(value), SamplingSource::Flag),
            (None, Some(value)) => (Some(value), SamplingSource::Config),
            (None, None) => (None, SamplingSource::Unset),
        };
        if let Some(value) = temperature {
            validate_temperature(value).map_err(|err| match temperature_source {
                SamplingSource::Config => format!(
                    "config.json temperature is invalid: {err} — fix it with \
                     `boc config set temperature <0-{MAX_TEMPERATURE}>` or \
                     `boc config unset temperature`"
                ),
                _ => err,
            })?;
        }
        let (top_p, top_p_source) = match (flag.top_p, config.top_p) {
            (Some(value), _) => (Some(value), SamplingSource::Flag),
            (None, Some(value)) => (Some(value), SamplingSource::Config),
            (None, None) => (None, SamplingSource::Unset),
        };
        if let Some(value) = top_p {
            validate_top_p(value).map_err(|err| match top_p_source {
                SamplingSource::Config => format!(
                    "config.json top_p is invalid: {err} — fix it with \
                     `boc config set top_p <0-{MAX_TOP_P}>` or \
                     `boc config unset top_p`"
                ),
                _ => err,
            })?;
        }
        let (top_k, top_k_source) = match (flag.top_k, config.top_k) {
            (Some(value), _) => (Some(value), SamplingSource::Flag),
            (None, Some(value)) => (Some(value), SamplingSource::Config),
            (None, None) => (None, SamplingSource::Unset),
        };
        if let Some(value) = top_k {
            validate_top_k(value).map_err(|err| match top_k_source {
                SamplingSource::Config => format!(
                    "config.json top_k is invalid: {err} — fix it with \
                     `boc config set top_k <1-{MAX_TOP_K}>` or \
                     `boc config unset top_k`"
                ),
                _ => err,
            })?;
        }
        let (min_p, min_p_source) = match (flag.min_p, config.min_p) {
            (Some(value), _) => (Some(value), SamplingSource::Flag),
            (None, Some(value)) => (Some(value), SamplingSource::Config),
            (None, None) => (None, SamplingSource::Unset),
        };
        if let Some(value) = min_p {
            validate_min_p(value).map_err(|err| match min_p_source {
                SamplingSource::Config => format!(
                    "config.json min_p is invalid: {err} — fix it with \
                     `boc config set min_p <above 0 to {MAX_MIN_P}>` or \
                     `boc config unset min_p`"
                ),
                _ => err,
            })?;
        }
        let (frequency_penalty, frequency_penalty_source) =
            match (flag.frequency_penalty, config.frequency_penalty) {
                (Some(value), _) => (Some(value), SamplingSource::Flag),
                (None, Some(value)) => (Some(value), SamplingSource::Config),
                (None, None) => (None, SamplingSource::Unset),
            };
        if let Some(value) = frequency_penalty {
            validate_frequency_penalty(value).map_err(|err| match frequency_penalty_source {
                SamplingSource::Config => format!(
                    "config.json frequency_penalty is invalid: {err} — fix it with \
                     `boc config set frequency_penalty <-2 to 2>` or \
                     `boc config unset frequency_penalty`"
                ),
                _ => err,
            })?;
        }
        let (presence_penalty, presence_penalty_source) =
            match (flag.presence_penalty, config.presence_penalty) {
                (Some(value), _) => (Some(value), SamplingSource::Flag),
                (None, Some(value)) => (Some(value), SamplingSource::Config),
                (None, None) => (None, SamplingSource::Unset),
            };
        if let Some(value) = presence_penalty {
            validate_presence_penalty(value).map_err(|err| match presence_penalty_source {
                SamplingSource::Config => format!(
                    "config.json presence_penalty is invalid: {err} — fix it with \
                     `boc config set presence_penalty <-2 to 2>` or \
                     `boc config unset presence_penalty`"
                ),
                _ => err,
            })?;
        }
        let (max_output_tokens, max_output_tokens_source) =
            match (flag.max_output_tokens, config.max_output_tokens) {
                (Some(value), _) => (Some(value), SamplingSource::Flag),
                (None, Some(value)) => (Some(value), SamplingSource::Config),
                (None, None) => (None, SamplingSource::Unset),
            };
        if let Some(value) = max_output_tokens {
            validate_max_output_tokens(value).map_err(|err| match max_output_tokens_source {
                SamplingSource::Config => format!(
                    "config.json max_output_tokens is invalid: {err} — fix it with \
                     `boc config set max_output_tokens <1-{MAX_OUTPUT_TOKENS}>` or \
                     `boc config unset max_output_tokens`"
                ),
                _ => err,
            })?;
        }
        let (seed, seed_source) = match (flag.seed, config.seed) {
            (Some(value), _) => (Some(value), SamplingSource::Flag),
            (None, Some(value)) => (Some(value), SamplingSource::Config),
            (None, None) => (None, SamplingSource::Unset),
        };
        if let Some(value) = seed {
            validate_seed(value).map_err(|err| match seed_source {
                SamplingSource::Config => format!(
                    "config.json seed is invalid: {err} — fix it with \
                     `boc config set seed <0-{MAX_SEED}>` or \
                     `boc config unset seed`"
                ),
                _ => err,
            })?;
        }
        // Reasoning effort arrives already parsed (the enum
        // cannot hold a bad level); the config string is
        // parsed by the caller, skipped when a flag wins.
        let (reasoning_effort, reasoning_effort_source) =
            match (flag.reasoning_effort, config.reasoning_effort) {
                (Some(value), _) => (Some(value), SamplingSource::Flag),
                (None, Some(value)) => (Some(value), SamplingSource::Config),
                (None, None) => (None, SamplingSource::Unset),
            };
        // A bool cannot be out of range; `false` is a real
        // value (one tool call at a time), not "unset".
        let (parallel_tool_calls, parallel_tool_calls_source) =
            match (flag.parallel_tool_calls, config.parallel_tool_calls) {
                (Some(value), _) => (Some(value), SamplingSource::Flag),
                (None, Some(value)) => (Some(value), SamplingSource::Config),
                (None, None) => (None, SamplingSource::Unset),
            };
        // The flag list wins whole (never merged with the
        // config list); the winner is validated, a losing
        // config list is not, as with the other fields.
        let (stop_sequences, stop_sequences_source) =
            match (flag.stop_sequences, config.stop_sequences) {
                (Some(values), _) => (Some(values), SamplingSource::Flag),
                (None, Some(values)) => (Some(values), SamplingSource::Config),
                (None, None) => (None, SamplingSource::Unset),
            };
        // An enum cannot hold a bad format; the config string
        // is parsed by the caller, skipped when a flag wins.
        let (response_format, response_format_source) =
            match (flag.response_format, config.response_format) {
                (Some(value), _) => (Some(value), SamplingSource::Flag),
                (None, Some(value)) => (Some(value), SamplingSource::Config),
                (None, None) => (None, SamplingSource::Unset),
            };
        // Same for the tool choice (round 80): an enum
        // cannot hold a bad value, and `auto` from a flag
        // beats a config `none`/`required`.
        let (tool_choice, tool_choice_source) = match (flag.tool_choice, config.tool_choice) {
            (Some(value), _) => (Some(value), SamplingSource::Flag),
            (None, Some(value)) => (Some(value), SamplingSource::Config),
            (None, None) => (None, SamplingSource::Unset),
        };
        let (verbosity, verbosity_source) = match (flag.verbosity, config.verbosity) {
            (Some(value), _) => (Some(value), SamplingSource::Flag),
            (None, Some(value)) => (Some(value), SamplingSource::Config),
            (None, None) => (None, SamplingSource::Unset),
        };
        let stop_sequences = match stop_sequences {
            Some(values) => {
                Some(validate_stop_sequences(&values).map_err(
                    |err| match stop_sequences_source {
                        SamplingSource::Config => format!(
                            "config.json stop_sequences is invalid: {err} — fix it with \
                         `boc config set stop_sequences '[\"<seq>\"]'` or \
                         `boc config unset stop_sequences`"
                        ),
                        _ => err,
                    },
                )?)
            }
            None => None,
        };
        Ok(ResolvedSampling {
            params: SamplingParams {
                temperature,
                top_p,
                top_k,
                min_p,
                frequency_penalty,
                presence_penalty,
                max_output_tokens,
                seed,
                reasoning_effort,
                parallel_tool_calls,
                stop_sequences,
                response_format,
                tool_choice,
                verbosity,
            },
            temperature_source,
            top_p_source,
            top_k_source,
            min_p_source,
            frequency_penalty_source,
            presence_penalty_source,
            max_output_tokens_source,
            seed_source,
            reasoning_effort_source,
            parallel_tool_calls_source,
            stop_sequences_source,
            response_format_source,
            tool_choice_source,
            verbosity_source,
        })
    }
}

/// A chat completion request. Build with [`ChatRequest::new`] and the
/// chainable setters, or construct the fields directly.
#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    /// Round 313: the declared variant selected
    /// for this request, if any. Identity only —
    /// never sent on the wire; the client keys
    /// per-variant `body`/`headers` overrides by
    /// exact model + this name.
    pub variant: Option<String>,
    pub messages: Vec<Message>,
    /// OpenAI tool definitions (`{"type":"function","function":{...}}`).
    pub tools: Vec<Value>,
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    /// Round 81: candidate-pool size, sent as `top_k`.
    /// `None` = not sent (opt-in only; not in the OpenAI
    /// spec, so some endpoints reject the field).
    pub top_k: Option<u32>,
    /// Round 82: relative-probability floor, sent as
    /// `min_p`. `None` = not sent (opt-in only; not in
    /// the OpenAI spec, so some endpoints reject it).
    pub min_p: Option<f32>,
    pub frequency_penalty: Option<f32>,
    pub presence_penalty: Option<f32>,
    pub max_tokens: Option<u32>,
    pub seed: Option<i64>,
    pub reasoning_effort: Option<ReasoningEffort>,
    /// Round 77: ask whether several tool calls may be emitted
    /// in one completion. Sent only alongside `tools` (below) —
    /// with no tools offered it is meaningless, and some
    /// endpoints reject it there.
    pub parallel_tool_calls: Option<bool>,
    /// Round 78: delimiters asking the provider to halt
    /// generation, sent as the `stop` array. Empty = not sent
    /// (opt-in only; some endpoints reject the field).
    pub stop_sequences: Vec<String>,
    /// Round 79: the reply shape asked for, sent as
    /// `response_format: {"type": …}`. `None` = not sent
    /// (opt-in only; some endpoints reject the field).
    pub response_format: Option<ResponseFormat>,
    /// Round 338: internal prose jobs (titles,
    /// compaction/session summaries) set this so
    /// a provider/model `responseFormat` default
    /// never turns their prose into a JSON ask —
    /// the same rule the turn-level format
    /// already follows on `chat_plain`.
    pub suppress_response_format_default: bool,
    /// Round 80: whether the model may, must not, or must
    /// call a tool, sent as `tool_choice` only alongside
    /// `tools` (below). `None` keeps the pre-round-80
    /// `"auto"`; with no tools offered no field is sent.
    pub tool_choice: Option<ToolChoice>,
    /// Round 230: sent as `verbosity` when set.
    pub verbosity: Option<Verbosity>,
    pub stream: bool,
    /// Ask for a final usage chunk when streaming
    /// (`stream_options.include_usage`). Off by default: some
    /// OpenAI-compatible endpoints reject unknown `stream_options`.
    pub include_usage: bool,
}

impl ChatRequest {
    pub fn new(model: impl Into<String>, messages: Vec<Message>) -> Self {
        Self {
            model: model.into(),
            variant: None,
            messages,
            tools: Vec::new(),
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
            suppress_response_format_default: false,
            tool_choice: None,
            verbosity: None,
            stream: false,
            include_usage: false,
        }
    }
    /// Round 313: name the selected declared
    /// variant for per-variant request overrides.
    pub fn variant(mut self, variant: Option<String>) -> Self {
        self.variant = variant;
        self
    }
    pub fn tools(mut self, tools: Vec<Value>) -> Self {
        self.tools = tools;
        self
    }
    pub fn temperature(mut self, temperature: f32) -> Self {
        self.temperature = Some(temperature);
        self
    }
    pub fn top_p(mut self, top_p: f32) -> Self {
        self.top_p = Some(top_p);
        self
    }
    pub fn top_k(mut self, top_k: u32) -> Self {
        self.top_k = Some(top_k);
        self
    }
    pub fn min_p(mut self, min_p: f32) -> Self {
        self.min_p = Some(min_p);
        self
    }
    pub fn frequency_penalty(mut self, frequency_penalty: f32) -> Self {
        self.frequency_penalty = Some(frequency_penalty);
        self
    }
    pub fn presence_penalty(mut self, presence_penalty: f32) -> Self {
        self.presence_penalty = Some(presence_penalty);
        self
    }
    pub fn max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = Some(max_tokens);
        self
    }
    pub fn seed(mut self, seed: i64) -> Self {
        self.seed = Some(seed);
        self
    }
    pub fn reasoning_effort(mut self, reasoning_effort: ReasoningEffort) -> Self {
        self.reasoning_effort = Some(reasoning_effort);
        self
    }
    pub fn parallel_tool_calls(mut self, parallel_tool_calls: bool) -> Self {
        self.parallel_tool_calls = Some(parallel_tool_calls);
        self
    }
    pub fn stop_sequences(mut self, stop_sequences: Vec<String>) -> Self {
        self.stop_sequences = stop_sequences;
        self
    }
    pub fn response_format(mut self, response_format: ResponseFormat) -> Self {
        self.response_format = Some(response_format);
        self
    }
    /// Round 338: keep a provider/model
    /// `responseFormat` default off this
    /// request (internal prose jobs).
    pub fn suppress_response_format_default(mut self) -> Self {
        self.suppress_response_format_default = true;
        self
    }
    pub fn tool_choice(mut self, tool_choice: ToolChoice) -> Self {
        self.tool_choice = Some(tool_choice);
        self
    }
    pub fn verbosity(mut self, verbosity: Verbosity) -> Self {
        self.verbosity = Some(verbosity);
        self
    }
    pub fn stream(mut self, stream: bool) -> Self {
        self.stream = stream;
        self
    }
    pub fn include_usage(mut self, include_usage: bool) -> Self {
        self.include_usage = include_usage;
        self
    }

    /// Serialize to the OpenAI wire format.
    pub fn to_json(&self) -> Value {
        let mut body = json!({
            "model": self.model,
            "messages": self.messages.iter().map(message_to_wire).collect::<Vec<_>>(),
            "stream": self.stream,
        });
        if !self.tools.is_empty() {
            body["tools"] = Value::Array(self.tools.clone());
            // Round 80: the asked-for choice, or the
            // pre-round-80 "auto" when unset. Only here,
            // beside `tools`: a no-tools call (compaction
            // summary, --no-tools turn) sends no field.
            body["tool_choice"] = json!(self.tool_choice.map_or("auto", ToolChoice::as_str));
            if let Some(parallel) = self.parallel_tool_calls {
                body["parallel_tool_calls"] = json!(parallel);
            }
        }
        if let Some(t) = self.temperature {
            // Via the f32's shortest display form: json!(0.2f32)
            // would send 0.20000000298023224, the exact f32 value.
            body["temperature"] = t
                .to_string()
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(Value::Number)
                .unwrap_or_else(|| json!(t));
        }
        if let Some(p) = self.top_p {
            // Same shortest-display rule as temperature, so
            // 0.9 sends as 0.9, not the exact f32 value.
            body["top_p"] = p
                .to_string()
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(Value::Number)
                .unwrap_or_else(|| json!(p));
        }
        if let Some(k) = self.top_k {
            body["top_k"] = json!(k);
        }
        if let Some(m) = self.min_p {
            // Same shortest-display rule as temperature, so
            // 0.1 sends as 0.1, not the exact f32 value.
            body["min_p"] = m
                .to_string()
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(Value::Number)
                .unwrap_or_else(|| json!(m));
        }
        if let Some(v) = self.frequency_penalty {
            // Same shortest-display rule as temperature, so
            // 0.5 / -0.5 send as typed, not the f32 value.
            body["frequency_penalty"] = v
                .to_string()
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(Value::Number)
                .unwrap_or_else(|| json!(v));
        }
        if let Some(v) = self.presence_penalty {
            body["presence_penalty"] = v
                .to_string()
                .parse::<f64>()
                .ok()
                .and_then(serde_json::Number::from_f64)
                .map(Value::Number)
                .unwrap_or_else(|| json!(v));
        }
        if let Some(m) = self.max_tokens {
            body["max_tokens"] = json!(m);
        }
        if let Some(seed) = self.seed {
            body["seed"] = json!(seed);
        }
        if let Some(effort) = self.reasoning_effort {
            body["reasoning_effort"] = json!(effort.as_str());
        }
        if !self.stop_sequences.is_empty() {
            // Always the array form (the OpenAI-compatible
            // `stop` also accepts a bare string for one
            // sequence; one shape keeps every surface and
            // assertion identical).
            body["stop"] = json!(self.stop_sequences);
        }
        if let Some(verbosity) = self.verbosity {
            body["verbosity"] = json!(verbosity.as_str());
        }
        if let Some(format) = self.response_format {
            body["response_format"] = json!({ "type": format.wire_type() });
        }
        if self.stream && self.include_usage {
            body["stream_options"] = json!({ "include_usage": true });
        }
        body
    }
}

/// Round 318: attach an ephemeral
/// `cache_control` breakpoint to one wire
/// message's last content block — a string
/// content becomes one text part carrying the
/// marker, an array content marks its last
/// part. Empty/null content (an assistant
/// tool-call turn) is left unmarked.
fn mark_cache_breakpoint(message: &mut Value) {
    let Some(content) = message.get_mut("content") else {
        return;
    };
    match content {
        Value::String(text) if !text.is_empty() => {
            let text = std::mem::take(text);
            *content = json!([{
                "type": "text",
                "text": text,
                "cache_control": {"type": "ephemeral"},
            }]);
        }
        Value::Array(parts) => {
            if let Some(last) = parts.last_mut() {
                last["cache_control"] = json!({"type": "ephemeral"});
            }
        }
        _ => {}
    }
}

/// Convert our [`Message`] to OpenAI wire format. Tool calls become
/// `{"id","type":"function","function":{"name","arguments":<json string>}}`.
/// A user message with image attachments becomes multi-part content:
/// an optional text part plus one
/// `{"type":"image_url","image_url":{"url":"data:…;base64,…"}}`
/// part per image — the OpenAI-compatible vision shape. A model
/// without vision support rejects that request; the provider error
/// is surfaced to the user rather than silently dropping images.
/// Serialize one stored message for the next provider request.
/// `msg.reasoning` is deliberately omitted (round 87): it is
/// display/storage only. Echoing reasoning back is
/// provider-specific (some endpoints want `reasoning_content`
/// on tool-call continuations, others reject unknown fields),
/// and this build does not claim either behaviour — history
/// goes out exactly as it did before reasoning was kept.
pub fn message_to_wire(msg: &Message) -> Value {
    let role = match msg.role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    };
    let mut out = if msg.role == Role::User && !msg.images.is_empty() {
        let mut parts: Vec<Value> = Vec::with_capacity(msg.images.len() + 1);
        if !msg.content.is_empty() {
            parts.push(json!({ "type": "text", "text": msg.content }));
        }
        for image in &msg.images {
            parts.push(json!({
                "type": "image_url",
                "image_url": { "url": image.data_url() },
            }));
        }
        json!({ "role": role, "content": parts })
    } else {
        json!({ "role": role, "content": msg.content })
    };
    if !msg.tool_calls.is_empty() {
        out["tool_calls"] = Value::Array(
            msg.tool_calls
                .iter()
                .map(|c| {
                    json!({
                        "id": c.id,
                        "type": "function",
                        "function": {
                            "name": c.name,
                            "arguments": c.arguments.to_string(),
                        },
                    })
                })
                .collect(),
        );
        // Some strict providers reject "" content alongside tool_calls.
        if msg.content.is_empty() {
            out["content"] = Value::Null;
        }
    }
    if let Some(id) = &msg.tool_call_id {
        out["tool_call_id"] = json!(id);
    }
    out
}

fn parse_arguments(raw: Option<&Value>) -> Value {
    match raw {
        None | Some(Value::Null) => json!({}),
        Some(Value::String(s)) => {
            let s = s.trim();
            if s.is_empty() {
                json!({})
            } else {
                serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.to_string()))
            }
        }
        Some(other) => other.clone(),
    }
}

fn content_to_string(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        // Multi-part content: concatenate the text parts.
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

fn parse_tool_calls(value: Option<&Value>) -> Vec<ToolCall> {
    let Some(Value::Array(calls)) = value else {
        return Vec::new();
    };
    calls
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let func = c.get("function").unwrap_or(c);
            let name = func.get("name").and_then(Value::as_str)?.to_string();
            Some(ToolCall {
                id: c
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("call_{i}")),
                name,
                arguments: parse_arguments(func.get("arguments")),
            })
        })
        .collect()
}

/// Extract a human message from the many provider error shapes:
/// `{"error":{"message":…}}`, `{"error":"…"}`, `{"message":…}`.
fn error_message(body: &Value) -> Option<String> {
    match body.get("error") {
        Some(Value::String(s)) if !s.is_empty() => return Some(s.clone()),
        Some(err) => {
            if let Some(m) = err.get("message").and_then(Value::as_str) {
                return Some(m.to_string());
            }
            if !err.is_null() {
                return Some(err.to_string());
            }
        }
        None => {}
    }
    None
}

/// Round 317: reasoning text from one assistant
/// message/delta object — the declared
/// `reasoningField` when it carries text, else
/// the standing field names.
fn reasoning_from(object: &Value, reasoning_field: Option<&str>) -> String {
    if let Some(field) = reasoning_field {
        let declared = content_to_string(object.get(field));
        if !declared.is_empty() {
            return declared;
        }
    }
    content_to_string(
        object
            .get("reasoning_content")
            .or_else(|| object.get("reasoning"))
            .or_else(|| object.get("reasoning_text")),
    )
}

/// Parse a non-streaming `/chat/completions` response body into a Message.
pub fn parse_chat_response(body: &Value) -> anyhow::Result<Message> {
    parse_chat_response_with_usage(body).map(|(message, _)| message)
}

/// Round 272: [`parse_chat_response`] plus the
/// provider-reported `usage` object a non-streaming
/// reply carries beside `choices`. Before this the
/// usage was parsed only on the streaming path, so
/// every plain (non-streaming) job call — session
/// title, compaction summary, explicit session
/// summary — billed tokens nobody recorded. `None`
/// when the provider sent no usage object; token
/// fields stay `None` when omitted, never invented.
pub fn parse_chat_response_with_usage(body: &Value) -> anyhow::Result<(Message, Option<Usage>)> {
    parse_chat_response_with_reasoning_field(body, None)
}

/// Round 317: [`parse_chat_response_with_usage`]
/// reading reasoning from a declared
/// `compatibility.reasoningField` first, then
/// the standing `reasoning_content` /
/// `reasoning` / `reasoning_text` names.
pub fn parse_chat_response_with_reasoning_field(
    body: &Value,
    reasoning_field: Option<&str>,
) -> anyhow::Result<(Message, Option<Usage>)> {
    if let Some(msg) = error_message(body) {
        return Err(anyhow!("provider error: {msg}"));
    }
    let message = body
        .pointer("/choices/0/message")
        .ok_or_else(|| anyhow!("response has no choices[0].message: {body}"))?;
    // Round 87: a non-streaming reply can carry the same
    // reasoning text a stream sends as deltas; keep it on the
    // message (display/storage only — see Message::reasoning).
    let reasoning = reasoning_from(message, reasoning_field);
    Ok((
        Message {
            id: None,
            role: Role::Assistant,
            content: content_to_string(message.get("content")),
            tool_calls: parse_tool_calls(message.get("tool_calls")),
            tool_call_id: None,
            images: vec![],
            reasoning: (!reasoning.trim().is_empty()).then_some(reasoning),
        },
        parse_usage(body.get("usage")),
    ))
}

/// Parse a `GET /models` response body. `provider` is stamped onto each
/// [`ModelInfo`]; ids ending in `:free` are flagged free.
pub fn parse_models_response(body: &Value, provider: &str) -> Vec<ModelInfo> {
    let Some(Value::Array(data)) = body.get("data") else {
        return Vec::new();
    };
    data.iter()
        .filter_map(|m| {
            let id = m.get("id").and_then(Value::as_str)?.to_string();
            // OpenRouter-style pricing: USD per token as a string
            // ("0.000003"); convert to per-million for display and
            // cost estimation. Absent/unparseable = unknown.
            let per_million = |key: &str| -> Option<f64> {
                m.pointer(key)
                    .and_then(|v| {
                        v.as_str()
                            .and_then(|s| s.parse::<f64>().ok())
                            .or_else(|| v.as_f64())
                    })
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map(|per_token| per_token * 1_000_000.0)
            };
            let input_price = per_million("/pricing/prompt");
            let output_price = per_million("/pricing/completion");
            let free =
                id.ends_with(":free") || (input_price == Some(0.0) && output_price == Some(0.0));
            Some(ModelInfo {
                name: m
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(&id)
                    .to_string(),
                context: m.get("context_length").and_then(Value::as_u64),
                // Output limit where the endpoint publishes
                // one: a top-level field on some dialects,
                // OpenRouter's top_provider block on theirs.
                max_output_tokens: m.get("max_output_tokens").and_then(Value::as_u64).or_else(
                    || {
                        m.pointer("/top_provider/max_completion_tokens")
                            .and_then(Value::as_u64)
                    },
                ),
                free,
                provider: provider.to_string(),
                id,
                input_price_per_million: input_price,
                output_price_per_million: output_price,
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
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// SSE streaming parser (pure)
// ---------------------------------------------------------------------------

/// Token usage from a final streaming chunk (`stream_options.include_usage`)
/// or a non-streaming response. Fields are `None` when the provider omits
/// them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_tokens: Option<u64>,
    /// Round 287: prompt tokens the provider says were
    /// served from its prompt cache (a subset of
    /// `prompt_tokens` on the OpenAI-compatible shapes
    /// this app speaks). `None` = not reported, never
    /// invented as 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_tokens: Option<u64>,
    /// Round 287: prompt tokens written to the
    /// provider's prompt cache (also a subset of
    /// `prompt_tokens` where reported).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_tokens: Option<u64>,
    /// Round 287: reasoning tokens inside
    /// `completion_tokens`, where the provider splits
    /// them out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_tokens: Option<u64>,
}

/// First unsigned-integer field among `keys` on `value`.
fn usage_field(value: Option<&Value>, keys: &[&str]) -> Option<u64> {
    let value = value?;
    keys.iter()
        .find_map(|key| value.get(key).and_then(Value::as_u64))
}

fn parse_usage(value: Option<&Value>) -> Option<Usage> {
    let usage = value?;
    if usage.is_null() {
        return None;
    }
    // R10-04: usage_events stores counts as SQLite INTEGER (i64). Clamp
    // provider-reported u64 values to i64::MAX here so a hostile/buggy
    // response cannot wrap negative on the `as i64` storage cast and poison
    // sums/statistics.
    let storable = |v: Option<u64>| v.map(|n| n.min(i64::MAX as u64));
    let prompt_tokens = storable(usage.get("prompt_tokens").and_then(Value::as_u64));
    let completion_tokens = storable(usage.get("completion_tokens").and_then(Value::as_u64));
    // Round 287 cache/reasoning split, only as
    // reported. Spellings seen on OpenAI-compatible
    // endpoints: OpenAI/OpenRouter nest them under
    // `prompt_tokens_details` / `completion_tokens_details`
    // (`cached_tokens`, `cache_write_tokens`,
    // `reasoning_tokens`); DeepSeek reports
    // `prompt_cache_hit_tokens` at the top level;
    // Anthropic-shaped proxies report
    // `cache_read_input_tokens` /
    // `cache_creation_input_tokens`. The nested
    // spelling wins when both appear. A split that
    // exceeds its parent total is an inconsistent
    // report (on these shapes the split is a subset),
    // so it is dropped rather than recorded as a
    // share over 100%; when the parent total itself
    // was omitted the split stands as reported.
    let prompt_details = usage.get("prompt_tokens_details");
    let completion_details = usage.get("completion_tokens_details");
    let mut cached_tokens =
        storable(usage_field(prompt_details, &["cached_tokens"]).or_else(|| {
            usage_field(
                Some(usage),
                &[
                    "prompt_cache_hit_tokens",
                    "cache_read_input_tokens",
                    "cached_tokens",
                ],
            )
        }));
    let mut cache_write_tokens = storable(
        usage_field(
            prompt_details,
            &["cache_write_tokens", "cache_creation_tokens"],
        )
        .or_else(|| {
            usage_field(
                Some(usage),
                &["cache_creation_input_tokens", "cache_write_input_tokens"],
            )
        }),
    );
    if let Some(prompt) = prompt_tokens {
        let split = cached_tokens
            .unwrap_or(0)
            .saturating_add(cache_write_tokens.unwrap_or(0));
        if split > prompt {
            cached_tokens = None;
            cache_write_tokens = None;
        }
    }
    let mut reasoning_tokens = storable(
        usage_field(completion_details, &["reasoning_tokens"])
            .or_else(|| usage_field(Some(usage), &["reasoning_tokens"])),
    );
    if let (Some(reasoning), Some(completion)) = (reasoning_tokens, completion_tokens) {
        if reasoning > completion {
            reasoning_tokens = None;
        }
    }
    Some(Usage {
        prompt_tokens,
        completion_tokens,
        total_tokens: storable(usage.get("total_tokens").and_then(Value::as_u64)),
        cached_tokens,
        cache_write_tokens,
        reasoning_tokens,
    })
}

/// One incremental event from a streaming response.
///
/// Serializes adjacently-tagged for the Tauri shell / JS UI, e.g.
/// `{"type":"text_delta","data":"Hel"}`,
/// `{"type":"tool_call_delta","data":{"index":0,"id":"call_1",…}}`,
/// `{"type":"done"}`, `{"type":"error","data":"…"}`.
///
/// Exactly one terminal event is emitted per stream: [`StreamEvent::Done`]
/// on success (from `[DONE]`, or synthesized by
/// [`SseStreamParser::finish_with_events`] if the provider just closes the
/// connection) or [`StreamEvent::Error`] on failure. After a terminal
/// event the parser ignores further input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum StreamEvent {
    /// Assistant text fragment; append to the visible reply.
    TextDelta(String),
    /// Reasoning/thinking fragment (`reasoning_content` / `reasoning` on
    /// some providers). Not part of the assistant message content.
    ReasoningDelta(String),
    /// Fragment of a tool call. `index` identifies which parallel call the
    /// fragment belongs to; `id`/`name` are usually only sent once, and
    /// `arguments_delta` is a raw JSON-text fragment. Consumers that only
    /// render progress can show these as-is; the fully assembled calls are
    /// in the [`Message`] returned at the end of the stream.
    ToolCallDelta {
        index: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        arguments_delta: String,
    },
    /// Final usage chunk, when requested and the provider sends one.
    Usage(Usage),
    /// A transient failure (rate limit, provider 5xx, connect
    /// failure) before any content streamed, and the client is
    /// about to retry after `delay_ms`. Non-terminal: exactly one
    /// terminal event still follows. `reason` names the status /
    /// failure kind only — never a response body, which can echo
    /// request content. Only emitted when a retry policy with
    /// `max_retries > 0` is configured (default: no retries).
    Retrying {
        /// Which retry is about to happen, 1-based.
        attempt: usize,
        max_retries: usize,
        delay_ms: u64,
        reason: String,
    },
    /// Terminal: stream finished successfully. `finish_reason` from the
    /// last chunk (`"stop"`, `"tool_calls"`, `"length"`, …) is available
    /// via [`SseStreamParser::finish_reason`].
    Done,
    /// Terminal: provider/transport/parse error. The streaming call also
    /// returns this as `Err(..)`; the event exists so channel/callback
    /// consumers see the failure in-band, in order.
    Error(String),
}

impl StreamEvent {
    pub fn is_terminal(&self) -> bool {
        matches!(self, StreamEvent::Done | StreamEvent::Error(_))
    }
}

/// Extract the payload of an SSE `data:` line. Returns `None` for blank
/// lines, comments (`: keep-alive`) and other SSE fields (`event:`, ...).
pub fn sse_data(line: &str) -> Option<&str> {
    let line = line.trim_end_matches(['\r', '\n']);
    let rest = line.strip_prefix("data:")?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

#[derive(Debug, Default)]
struct PartialToolCall {
    id: String,
    name: String,
    arguments: String,
}

impl PartialToolCall {
    /// True once the accumulated arguments are a complete JSON value, so a
    /// later delta reusing this index with a *different* id must be a new
    /// call rather than a continuation.
    fn arguments_complete(&self) -> bool {
        let args = self.arguments.trim();
        !args.is_empty() && serde_json::from_str::<Value>(args).is_ok()
    }
}

/// Merge a name fragment. Providers differ: most send the name once whole,
/// some send fragments (`"read_"` then `"file"`), some resend the whole
/// name, some send a growing prefix (`"read_"` then `"read_file"`).
fn merge_name(current: &mut String, fragment: &str) {
    if fragment.is_empty() || current == fragment {
        return;
    }
    if current.is_empty() || fragment.starts_with(current.as_str()) {
        // First fragment, exact resend, or growing-prefix snapshot.
        *current = fragment.to_string();
    } else if !current.starts_with(fragment) {
        current.push_str(fragment);
    }
    // else: fragment is a prefix of what we already have — a resend; ignore.
}

/// Merge an arguments fragment (raw JSON text). Same provider variance as
/// names: append fragments, but a fragment that already starts with
/// everything accumulated so far is a cumulative snapshot — replace.
fn merge_arguments(current: &mut String, fragment: &str) {
    if fragment.is_empty() {
        return;
    }
    if !current.is_empty() && fragment.starts_with(current.as_str()) {
        *current = fragment.to_string();
    } else {
        current.push_str(fragment);
    }
}

/// Incremental parser for an OpenAI-style SSE stream. Feed it arbitrary
/// chunks (lines, JSON, and even multi-byte UTF-8 may be split across
/// chunks — see [`SseStreamParser::feed_bytes`]); it emits
/// [`StreamEvent`]s and accumulates the final assistant [`Message`],
/// including tool calls whose id/name/arguments arrive as deltas.
///
/// Robustness handled here, because real OpenAI-compatible endpoints vary:
/// CRLF or LF lines, `: keep-alive` comments, `event:` fields (including
/// `event: error`), multi-`data:`-line events, interleaved parallel tool
/// calls, tool-call deltas with a missing `index`, an index reused for a
/// second sequential call, cumulative (snapshot) instead of fragment
/// name/arguments, arguments sent as a JSON object instead of a string,
/// legacy `function_call` deltas, `reasoning_content`, usage-only final
/// chunks, error payloads in several shapes, and streams that close
/// without `[DONE]`.
/// Hard caps so a hostile or broken provider cannot OOM the app with
/// an endless line/event/stream. Generous vs. real traffic: a single
/// delta line carrying a whole file write is still far under these.
pub const MAX_SSE_LINE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_SSE_STREAM_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct SseStreamParser {
    /// Bytes not yet decodable as UTF-8 (split multi-byte character).
    pending_bytes: Vec<u8>,
    line_buffer: String,
    /// Total bytes fed, for [`MAX_SSE_STREAM_BYTES`].
    fed_bytes: usize,
    /// `data:` payloads of the event being assembled (multi-line events).
    pending_data: Vec<String>,
    /// Last `event:` field seen, for the event being assembled.
    pending_event: Option<String>,
    content: String,
    reasoning: String,
    /// Round 317: declared
    /// `compatibility.reasoningField` for this
    /// stream, if any.
    reasoning_field: Option<String>,
    /// Round 318: declared
    /// `compatibility.requireFinishReason` —
    /// a stream ending without `finish_reason`
    /// is an incomplete response error.
    require_finish_reason: bool,
    tool_calls: BTreeMap<usize, PartialToolCall>,
    /// Index of the most recently touched tool call (for index-less deltas).
    last_tool_index: Option<usize>,
    finish_reason: Option<String>,
    usage: Option<Usage>,
    /// Terminal state: `Some(Ok)` = Done emitted, `Some(Err(msg))` = Error.
    terminal: Option<Result<(), String>>,
}

impl SseStreamParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Round 317: read streamed reasoning from
    /// the declared `compatibility.reasoningField`
    /// (falling back to the standing names when a
    /// chunk carries no text there). An unusable
    /// field name is dropped, never read.
    pub fn with_reasoning_field(mut self, field: Option<&str>) -> Self {
        self.reasoning_field = field
            .map(str::trim)
            .filter(|field| usable_reasoning_field(field))
            .map(str::to_string);
        self
    }

    /// Round 318: require a `finish_reason`
    /// before the stream may count as finished
    /// (`compatibility.requireFinishReason`).
    pub fn with_require_finish_reason(mut self, require: bool) -> Self {
        self.require_finish_reason = require;
        self
    }

    pub fn is_done(&self) -> bool {
        matches!(self.terminal, Some(Ok(())))
    }

    pub fn is_terminal(&self) -> bool {
        self.terminal.is_some()
    }

    /// Error message if the stream terminated with [`StreamEvent::Error`].
    pub fn error(&self) -> Option<&str> {
        match &self.terminal {
            Some(Err(msg)) => Some(msg),
            _ => None,
        }
    }

    /// `finish_reason` from the last chunk that carried one
    /// (`"stop"`, `"tool_calls"`, `"length"`, …), if any.
    pub fn finish_reason(&self) -> Option<&str> {
        self.finish_reason.as_deref()
    }

    pub fn usage(&self) -> Option<Usage> {
        self.usage
    }

    /// Reasoning text accumulated so far. Not part of `content`;
    /// `finish` stores it on the message as `reasoning` (round 87).
    pub fn reasoning(&self) -> &str {
        &self.reasoning
    }

    /// Feed one text chunk of the response body; returns the events it
    /// produced. Never fails: provider/parse errors are returned in-band
    /// as [`StreamEvent::Error`] (and from [`Self::finish`]), so events
    /// that arrived in the same chunk before the error are not lost.
    pub fn feed(&mut self, chunk: &str) -> anyhow::Result<Vec<StreamEvent>> {
        if self.is_terminal() {
            return Ok(Vec::new());
        }
        // Strip a UTF-8 BOM some proxies prepend.
        let chunk = if self.line_buffer.is_empty() && self.content.is_empty() {
            chunk.strip_prefix('\u{feff}').unwrap_or(chunk)
        } else {
            chunk
        };
        self.fed_bytes = self.fed_bytes.saturating_add(chunk.len());
        if self.fed_bytes > MAX_SSE_STREAM_BYTES {
            return Ok(self.set_error(format!(
                "provider stream exceeded {MAX_SSE_STREAM_BYTES} bytes; aborting"
            )));
        }
        self.line_buffer.push_str(chunk);
        // Take the buffer and scan it by offset: draining line by line
        // memmoves the remainder each time (O(n^2) on one big chunk).
        let buffer = std::mem::take(&mut self.line_buffer);
        let mut events = Vec::new();
        let mut start = 0;
        while let Some(rel) = buffer[start..].find('\n') {
            let end = start + rel + 1;
            events.extend(self.feed_line(&buffer[start..end]));
            start = end;
            if self.is_terminal() {
                return Ok(events);
            }
        }
        let rest = &buffer[start..];
        if rest.len() > MAX_SSE_LINE_BYTES {
            events.extend(self.set_error(format!(
                "provider sent an SSE line over {MAX_SSE_LINE_BYTES} bytes; aborting"
            )));
            return Ok(events);
        }
        self.line_buffer.push_str(rest);
        Ok(events)
    }

    /// Feed one raw byte chunk. Multi-byte UTF-8 characters split across
    /// chunk boundaries are held back until complete instead of being
    /// mangled into replacement characters.
    pub fn feed_bytes(&mut self, chunk: &[u8]) -> anyhow::Result<Vec<StreamEvent>> {
        if self.is_terminal() {
            return Ok(Vec::new());
        }
        self.pending_bytes.extend_from_slice(chunk);
        let valid_up_to = match std::str::from_utf8(&self.pending_bytes) {
            Ok(_) => self.pending_bytes.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            // Genuinely invalid bytes: decode lossily up to the end so the
            // JSON parser reports the real problem.
            Err(_) => self.pending_bytes.len(),
        };
        // Take the buffer so the valid prefix can be fed as &str
        // without a lossy copy on the (normal) valid-UTF-8 path.
        let bytes = std::mem::take(&mut self.pending_bytes);
        let result = match std::str::from_utf8(&bytes[..valid_up_to]) {
            Ok(text) => self.feed(text),
            Err(_) => self.feed(&String::from_utf8_lossy(&bytes[..valid_up_to])),
        };
        self.pending_bytes.extend_from_slice(&bytes[valid_up_to..]);
        result
    }

    /// Flush any unterminated final line/event and return the accumulated
    /// message. Errors if the stream terminated with an error.
    pub fn finish(&mut self) -> anyhow::Result<Message> {
        let (_events, result) = self.finish_with_events();
        result
    }

    /// Like [`Self::finish`], but also returns the events produced by
    /// flushing — including a synthesized terminal [`StreamEvent::Done`]
    /// when the provider closed the stream without `[DONE]`, or
    /// [`StreamEvent::Error`] if flushing surfaces one. Streaming callers
    /// should forward these to their callback/channel so consumers always
    /// see exactly one terminal event.
    pub fn finish_with_events(&mut self) -> (Vec<StreamEvent>, anyhow::Result<Message>) {
        let mut events = Vec::new();
        if !self.is_terminal() {
            if !self.pending_bytes.is_empty() {
                let text =
                    String::from_utf8_lossy(&std::mem::take(&mut self.pending_bytes)).into_owned();
                if let Ok(flushed) = self.feed(&text) {
                    events.extend(flushed);
                }
            }
            if !self.is_terminal() && !self.line_buffer.trim().is_empty() {
                let line = std::mem::take(&mut self.line_buffer);
                events.extend(self.feed_line(&line));
            }
            if !self.is_terminal() {
                events.extend(self.flush_pending_data());
            }
            if !self.is_terminal() {
                // Connection closed without [DONE]: that is still a
                // successful end if we got here without an error.
                self.terminal = Some(Ok(()));
                events.push(StreamEvent::Done);
            }
        }
        if let Some(msg) = self.error().map(str::to_string) {
            return (events, Err(anyhow!("provider error: {msg}")));
        }
        // Round 318: `requireFinishReason: true`
        // — a stream that ended (with or without
        // `[DONE]`) carrying no `finish_reason`
        // is an incomplete response, not a
        // finished turn. The terminal event
        // already emitted stands; the result is
        // the error the caller surfaces.
        if self.require_finish_reason && self.finish_reason.is_none() {
            return (
                events,
                Err(anyhow!(
                    "provider stream ended without finish_reason (compatibility.requireFinishReason) — incomplete response"
                )),
            );
        }
        let mut used_ids: Vec<String> = Vec::new();
        let tool_calls = std::mem::take(&mut self.tool_calls)
            .into_iter()
            // Drop placeholder slots that never got a name or arguments
            // (some providers pre-announce indexes they never fill).
            .filter(|(_, p)| !p.name.is_empty() || !p.arguments.trim().is_empty())
            .map(|(index, partial)| {
                let mut id = if partial.id.is_empty() {
                    format!("call_{index}")
                } else {
                    partial.id
                };
                if used_ids.contains(&id) {
                    id = format!("{id}_{index}");
                }
                used_ids.push(id.clone());
                ToolCall {
                    id,
                    name: partial.name,
                    arguments: parse_arguments(Some(&Value::String(partial.arguments))),
                }
            })
            .collect();
        // Round 87: the accumulated reasoning rides on the
        // stored message instead of being dropped here (it was
        // previously observable only as live deltas). Blank
        // fragments alone store nothing.
        let reasoning = self.reasoning.clone();
        let message = Message {
            id: None,
            role: Role::Assistant,
            content: std::mem::take(&mut self.content),
            tool_calls,
            tool_call_id: None,
            images: vec![],
            reasoning: (!reasoning.trim().is_empty()).then_some(reasoning),
        };
        (events, Ok(message))
    }

    fn set_error(&mut self, message: String) -> Vec<StreamEvent> {
        if self.is_terminal() {
            return Vec::new();
        }
        self.terminal = Some(Err(message.clone()));
        vec![StreamEvent::Error(message)]
    }

    fn feed_line(&mut self, line: &str) -> Vec<StreamEvent> {
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            // Blank line terminates an SSE event.
            let events = self.flush_pending_data();
            self.pending_event = None;
            return events;
        }
        if line.starts_with(':') {
            return Vec::new(); // comment / keep-alive
        }
        if let Some(event) = line.strip_prefix("event:") {
            self.pending_event = Some(event.trim().to_string());
            return Vec::new();
        }
        let Some(data) = sse_data(line) else {
            return Vec::new(); // id:, retry:, unknown fields
        };
        let data = data.trim_end();
        if data.is_empty() {
            return Vec::new();
        }
        // Fast path (the overwhelmingly common case): a single data line
        // that is [DONE] or complete JSON dispatches immediately, without
        // waiting for the blank line some providers never send. Parse
        // once and hand the Value over — this used to parse here just
        // to check validity, then parse again in dispatch.
        if self.pending_data.is_empty() {
            if data.trim() == "[DONE]" {
                let event_type = self.pending_event.take();
                return self.dispatch_data(data, event_type.as_deref());
            }
            if let Ok(chunk) = serde_json::from_str::<Value>(data) {
                let event_type = self.pending_event.take();
                return self.dispatch_value(chunk, event_type.as_deref());
            }
        }
        // Otherwise it may be one line of a multi-line event: buffer it
        // and dispatch as soon as the joined payload parses.
        self.pending_data.push(data.to_string());
        let pending_len: usize = self.pending_data.iter().map(|d| d.len() + 1).sum();
        if pending_len > MAX_SSE_LINE_BYTES {
            self.pending_data.clear();
            return self.set_error(format!(
                "provider sent an SSE event over {MAX_SSE_LINE_BYTES} bytes; aborting"
            ));
        }
        let joined = self.pending_data.join("\n");
        if joined.trim() == "[DONE]" {
            self.pending_data.clear();
            let event_type = self.pending_event.take();
            return self.dispatch_data(&joined, event_type.as_deref());
        }
        if let Ok(chunk) = serde_json::from_str::<Value>(&joined) {
            self.pending_data.clear();
            let event_type = self.pending_event.take();
            return self.dispatch_value(chunk, event_type.as_deref());
        }
        Vec::new()
    }

    fn flush_pending_data(&mut self) -> Vec<StreamEvent> {
        if self.pending_data.is_empty() || self.is_terminal() {
            self.pending_data.clear();
            return Vec::new();
        }
        let joined = std::mem::take(&mut self.pending_data).join("\n");
        let event_type = self.pending_event.take();
        self.dispatch_data(&joined, event_type.as_deref())
    }

    fn dispatch_data(&mut self, data: &str, event_type: Option<&str>) -> Vec<StreamEvent> {
        let data = data.trim();
        if data.is_empty() {
            return Vec::new();
        }
        if data == "[DONE]" {
            if self.is_terminal() {
                return Vec::new();
            }
            self.terminal = Some(Ok(()));
            return vec![StreamEvent::Done];
        }
        let chunk: Value = match serde_json::from_str(data) {
            Ok(chunk) => chunk,
            Err(e) => {
                // Cap the echoed payload: it goes to UI/logs.
                let shown: String = data.chars().take(200).collect();
                return self.set_error(format!("invalid SSE JSON chunk ({e}): {shown}"));
            }
        };
        self.dispatch_value(chunk, event_type)
    }

    fn dispatch_value(&mut self, chunk: Value, event_type: Option<&str>) -> Vec<StreamEvent> {
        if event_type == Some("error") {
            let msg = error_message(&chunk)
                .or_else(|| {
                    chunk
                        .get("message")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| chunk.to_string());
            return self.set_error(msg);
        }
        if let Some(msg) = error_message(&chunk) {
            return self.set_error(msg);
        }
        let mut events = Vec::new();
        if let Some(usage) = parse_usage(chunk.get("usage")) {
            self.usage = Some(usage);
            events.push(StreamEvent::Usage(usage));
        }
        if let Some(reason) = chunk
            .pointer("/choices/0/finish_reason")
            .and_then(Value::as_str)
        {
            self.finish_reason = Some(reason.to_string());
        }
        // Most providers stream `delta`; a few send a full `message`.
        let delta = chunk
            .pointer("/choices/0/delta")
            .or_else(|| chunk.pointer("/choices/0/message"));
        let Some(delta) = delta else {
            return events;
        };
        let reasoning = reasoning_from(delta, self.reasoning_field.as_deref());
        if !reasoning.is_empty() {
            self.reasoning.push_str(&reasoning);
            events.push(StreamEvent::ReasoningDelta(reasoning));
        }
        let text = content_to_string(delta.get("content"));
        if !text.is_empty() {
            self.content.push_str(&text);
            events.push(StreamEvent::TextDelta(text));
        }
        if let Some(Value::Array(calls)) = delta.get("tool_calls") {
            for (position, call) in calls.iter().enumerate() {
                events.push(self.accumulate_tool_call(call, position));
            }
        }
        // Legacy pre-tool_calls dialect: delta.function_call {name, arguments}.
        if let Some(func) = delta.get("function_call") {
            if func.is_object() {
                let synthetic = json!({ "function": func });
                events.push(self.accumulate_tool_call(&synthetic, 0));
            }
        }
        events
    }

    /// Fold one tool-call delta into the partial-call table and return the
    /// event to emit (with the resolved index).
    fn accumulate_tool_call(&mut self, call: &Value, position: usize) -> StreamEvent {
        let func = call.get("function").unwrap_or(call);
        let id = call
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let name = func
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        // Arguments: normally a JSON-text fragment. An object/array is a
        // snapshot of the whole value — replace, don't append. Null/absent
        // contributes nothing.
        let (arguments_delta, arguments_is_snapshot) = match func.get("arguments") {
            Some(Value::String(s)) => (s.clone(), false),
            Some(Value::Null) | None => (String::new(), false),
            Some(other) => (other.to_string(), true),
        };

        let explicit_index = call
            .get("index")
            .and_then(Value::as_u64)
            .map(|i| i as usize);
        let index = self.resolve_tool_index(explicit_index, id.as_deref(), position);

        let partial = self.tool_calls.entry(index).or_default();
        if let Some(id) = &id {
            partial.id = id.clone();
        }
        if let Some(name) = &name {
            merge_name(&mut partial.name, name);
        }
        if arguments_is_snapshot {
            partial.arguments = arguments_delta.clone();
        } else {
            merge_arguments(&mut partial.arguments, &arguments_delta);
        }
        self.last_tool_index = Some(index);
        StreamEvent::ToolCallDelta {
            index,
            id,
            name,
            arguments_delta,
        }
    }

    /// Decide which partial call a delta belongs to.
    ///
    /// With an explicit `index` that is normally the answer — except when
    /// the slot already holds a *complete* call with a different id, which
    /// means the provider reused the index for a new sequential call; that
    /// gets a fresh slot. Without an index: match by id, else continue the
    /// most recent call, else start at `position` in the delta array.
    fn resolve_tool_index(
        &mut self,
        explicit_index: Option<usize>,
        id: Option<&str>,
        position: usize,
    ) -> usize {
        let next_free = || self.tool_calls.keys().max().map(|m| m + 1).unwrap_or(0);
        if let Some(index) = explicit_index {
            if let (Some(existing), Some(id)) = (self.tool_calls.get(&index), id) {
                if !existing.id.is_empty() && existing.id != id && existing.arguments_complete() {
                    return next_free().max(index + 1);
                }
            }
            return index;
        }
        if let Some(id) = id {
            if let Some((&index, _)) = self.tool_calls.iter().find(|(_, p)| p.id == id) {
                return index;
            }
            // A new id with no index: a new call, unless the most recent
            // slot is still anonymous and incomplete (id arriving late).
            if let Some(last) = self.last_tool_index {
                if let Some(existing) = self.tool_calls.get(&last) {
                    if existing.id.is_empty() && !existing.arguments_complete() {
                        return last;
                    }
                }
            }
            return next_free();
        }
        // No index, no id: continuation of the most recent call if there
        // is one, otherwise this delta's position in its array.
        self.last_tool_index.unwrap_or(position)
    }
}

/// Parse a complete SSE payload into the final assistant message.
pub fn parse_sse(payload: &str) -> anyhow::Result<Message> {
    let (_events, result) = parse_sse_events(payload);
    result
}

/// Parse a complete SSE payload into all of its events plus the final
/// message (or the terminal error). Handy for tests and for replaying a
/// recorded stream; live code should use
/// [`OpenAiClient::chat_stream`] / [`OpenAiClient::chat_stream_channel`].
pub fn parse_sse_events(payload: &str) -> (Vec<StreamEvent>, anyhow::Result<Message>) {
    let mut parser = SseStreamParser::new();
    let mut events = parser.feed(payload).unwrap_or_default();
    let (flushed, result) = parser.finish_with_events();
    events.extend(flushed);
    (events, result)
}

// ---------------------------------------------------------------------------
// Transient-failure retries (round 62)
// ---------------------------------------------------------------------------

/// Hard cap on provider retries per completion call. Five retries
/// with the default backoff already span minutes; more is a
/// provider outage, not a transient, and an unattended run should
/// fail (prompt stored, continuable) instead of waiting forever.
pub const MAX_PROVIDER_RETRIES: usize = 5;

/// Opt-in retry policy for transient provider failures: HTTP 408 /
/// 429 / 500 / 502 / 503 / 504 / 529 and connect failures, **only
/// before any response content has streamed**. A failure mid-stream
/// is never retried — partial text/tool fragments already reached
/// the consumer, and re-issuing would duplicate them (and could
/// re-run a tool call the model already made). Other 4xx (auth,
/// bad request) are never retried: they will fail identically.
///
/// Honest cost note: a chat POST is not idempotent. A 429 means the
/// request was not processed, but a 5xx after the provider started
/// work could in principle bill twice for one step. That is why
/// retries are off by default (`max_retries: 0`) and the caller
/// opts in (CLI `--retries`); the desktop shell does not set a
/// policy yet. Each provider call (agent step, subagent child,
/// compaction summary) gets its own retry budget — failed attempts
/// do not count against the agent's step cap, but a wall-clock
/// turn deadline bounds the total, backoff included.
///
/// Delay: a `Retry-After` header (delta-seconds or HTTP-date) is
/// honoured exactly; if it asks for longer than `max_delay` the
/// call is *not* retried rather than retrying earlier than the
/// provider asked. Without the header, exponential backoff from
/// `base_delay` (doubling, capped at `max_delay`) plus up to 25%
/// jitter so parallel children do not retry in lockstep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_retries: usize,
    pub base_delay: Duration,
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: 0,
            base_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(60),
        }
    }
}

impl RetryPolicy {
    /// Policy with the default delays (1s base, 60s cap);
    /// `max_retries` is clamped to [`MAX_PROVIDER_RETRIES`].
    pub fn new(max_retries: usize) -> Self {
        Self {
            max_retries: max_retries.min(MAX_PROVIDER_RETRIES),
            ..Self::default()
        }
    }

    /// Policy with explicit delays (tests use millisecond delays;
    /// a caller with a tighter deadline can lower the cap).
    pub fn with_delays(max_retries: usize, base_delay: Duration, max_delay: Duration) -> Self {
        Self {
            max_retries: max_retries.min(MAX_PROVIDER_RETRIES),
            base_delay,
            max_delay,
        }
    }

    /// Delay before retry `attempt` (1-based), or `None` when the
    /// provider's `Retry-After` exceeds `max_delay` — retrying
    /// sooner than asked would just earn another 429 and burn the
    /// budget. Pure (no jitter) so it is unit-testable; the sleep
    /// site adds jitter to the backoff form only.
    fn delay_for(&self, attempt: usize, retry_after: Option<Duration>) -> Option<Duration> {
        if let Some(asked) = retry_after {
            return (asked <= self.max_delay).then_some(asked);
        }
        let shift = attempt.saturating_sub(1).min(16) as u32;
        Some(
            self.base_delay
                .saturating_mul(1u32 << shift)
                .min(self.max_delay),
        )
    }
}

/// Statuses worth retrying: request timeout, rate limit, and the
/// provider-side / gateway failures. Everything else (400/401/
/// 403/404/422…) fails identically on a re-issue.
fn retryable_status(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504 | 529)
}

/// Parse a `Retry-After` header value: delta-seconds, or an
/// HTTP-date (IMF-fixdate, the form RFC 9110 says senders must
/// generate). `now` is epoch seconds, injected for tests. A date
/// in the past means retry now (`Duration::ZERO`); an unparseable
/// value is `None` (fall back to backoff, never guess).
fn parse_retry_after(value: &str, now_epoch_secs: i64) -> Option<Duration> {
    let value = value.trim();
    if let Ok(secs) = value.parse::<u64>() {
        return Some(Duration::from_secs(secs));
    }
    // IMF-fixdate: `Sun, 06 Nov 1994 08:49:37 GMT`
    let rest = value.split_once(", ")?.1;
    let mut parts = rest.split_whitespace();
    let day: i64 = parts.next()?.parse().ok()?;
    let month: i64 = match parts.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = parts.next()?.parse().ok()?;
    // R10-03: bound the year before the civil-date arithmetic. An
    // unbounded i64 year overflowed `era * 146_097` (debug panic, release
    // wrap) on a provider-controlled Retry-After header.
    if !(0..=9999).contains(&year) {
        return None;
    }
    let mut time = parts.next()?.split(':');
    let hour: i64 = time.next()?.parse().ok()?;
    let minute: i64 = time.next()?.parse().ok()?;
    let second: i64 = time.next()?.parse().ok()?;
    if parts.next()? != "GMT"
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm, inverse of
    // `crate::time`'s civil-from-days).
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let epoch = days * 86_400 + hour * 3600 + minute * 60 + second;
    Some(Duration::from_secs(
        epoch.saturating_sub(now_epoch_secs).max(0) as u64,
    ))
}

fn retry_after_header(resp: &reqwest::Response) -> Option<Duration> {
    let value = resp.headers().get(reqwest::header::RETRY_AFTER)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    parse_retry_after(value.to_str().ok()?, now)
}

/// Up to +25% jitter on a backoff delay, from the system clock —
/// enough to de-synchronise parallel subagent children retrying
/// the same rate limit, without a rand dependency. Zero for
/// sub-4ms delays (tests), and never applied to `Retry-After`.
fn backoff_jitter(delay: Duration) -> Duration {
    let cap_ms = delay.as_millis() as u64 / 4;
    if cap_ms == 0 {
        return Duration::ZERO;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    Duration::from_millis(nanos % (cap_ms + 1))
}

/// Suffix for a final error after retries were spent, so the
/// failure says the attempts happened instead of looking like a
/// single try. Empty when no retry was attempted.
fn retries_note(attempts: usize) -> String {
    match attempts {
        0 => String::new(),
        1 => " (after 1 retry)".to_string(),
        n => format!(" (after {n} retries)"),
    }
}

/// Resolve configured provider headers for sending
/// (round 226): `{env:NAME}` references substituted,
/// reserved/malformed/unset headers dropped (the
/// problem is named by discovery/inspection, not
/// here — this runs on the request path and must
/// never print a value). Sorted by name (the map
/// already is), capped at 32.
pub fn resolve_headers(
    headers: &BTreeMap<String, String>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    headers
        .iter()
        .take(32)
        .filter_map(|(name, value)| {
            let resolved = crate::config::substitute_env_refs(value, env).ok()?;
            if crate::config::header_problem(name, &resolved).is_some() {
                return None;
            }
            Some((name.clone(), resolved))
        })
        .collect()
}

/// Round 310: the stable `prompt_cache_key` sent
/// when `setCacheKey: true`. OpenCode keys its
/// cache by session id; this client is built per
/// turn and carries no session id, so the key is a
/// SHA-256 hash (truncated, `boc-` prefixed, well
/// under OpenAI's 64-character cap) of the provider
/// id, the model, and the conversation head — the
/// system message and first user message, the part
/// of the history that stays fixed while a session
/// grows at the tail. Turns of one session share a
/// key, different sessions/projects/models do not,
/// and the value reveals nothing the provider does
/// not already receive in the request itself. It is
/// never printed, logged, or shown on a surface.
pub fn prompt_cache_key(provider_id: &str, request: &ChatRequest) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(provider_id.as_bytes());
    hasher.update([0]);
    hasher.update(request.model.as_bytes());
    let mut head = 0usize;
    for message in &request.messages {
        let wanted = match message.role {
            Role::System => head == 0,
            Role::User => head <= 1,
            _ => false,
        };
        if !wanted {
            continue;
        }
        hasher.update([0]);
        hasher.update(format!("{:?}", message.role).as_bytes());
        // Cap the hashed head: identity, not content
        // storage — a huge first message must not
        // make key derivation the expensive part.
        let capped: String = message.content.chars().take(8192).collect();
        hasher.update(capped.as_bytes());
        head += 1;
        if head >= 2 {
            break;
        }
    }
    let digest = hasher.finalize();
    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("boc-{hex}")
}

// ---------------------------------------------------------------------------
// HTTP client
// ---------------------------------------------------------------------------

/// OpenAI-compatible HTTP client (reqwest + rustls).
#[derive(Clone)]
pub struct OpenAiClient {
    http: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    /// Preset id this client was built from, stamped onto listed models.
    pub provider_id: String,
    /// Transient-failure retries for chat calls (default off).
    retry_policy: RetryPolicy,
    /// Configured extra headers (round 226), values
    /// already resolved (`{env:…}` substituted) —
    /// secret-bearing, so Debug shows the count only
    /// and nothing prints them.
    extra_headers: Vec<(String, String)>,
    /// Round 309: configured provider timeouts.
    /// Counts only in Debug (they are safe numbers,
    /// but the label is the listing form).
    timeouts: ProviderTimeouts,
    /// Round 310: send a stable `prompt_cache_key`
    /// on chat/stream bodies (OpenCode
    /// `setCacheKey: true`). Default off.
    set_cache_key: bool,
    /// Round 311: configured provider `body`
    /// fields, sanitized and env-resolved at
    /// build time — secret-bearing, so Debug
    /// shows field names only.
    body: BTreeMap<String, Value>,
    /// Round 312: per-model `body` fields,
    /// sanitized/env-resolved at build time,
    /// keyed by exact model id.
    model_body: BTreeMap<String, BTreeMap<String, Value>>,
    /// Round 312: per-model headers, resolved at
    /// build time, keyed by exact model id;
    /// applied on chat/stream only (a `GET
    /// /models` request names no model).
    model_headers: BTreeMap<String, Vec<(String, String)>>,
    /// Round 313: per-variant `body` fields,
    /// sanitized/env-resolved at build time,
    /// keyed by exact model id then variant name.
    variant_body: BTreeMap<String, BTreeMap<String, BTreeMap<String, Value>>>,
    /// Round 313: per-variant headers, resolved
    /// at build time, keyed by model then variant;
    /// applied on chat/stream only when the
    /// request names that variant.
    variant_headers: BTreeMap<String, BTreeMap<String, Vec<(String, String)>>>,
    /// Round 314: selectable alias -> wire model
    /// id (OpenCode `models.<id>.modelID`),
    /// applied once, exactly, in `body_for`.
    model_wire_ids: BTreeMap<String, String>,
    /// Round 315: configured model metadata,
    /// keyed by exact selectable id — the client
    /// withholds tools/temperature a model
    /// declares unsupported, caps a stated
    /// `max_tokens` at `limit.output`, and
    /// refuses image input a declared modality
    /// list excludes, before anything is sent.
    model_metadata: BTreeMap<String, ModelMetadata>,
    /// Round 317: provider-level `compatibility`
    /// (`reasoningField` / `maxTokensField`); a
    /// model's own compatibility (in its
    /// metadata) overrides field-for-field.
    compatibility: ProviderCompatibility,
    /// Round 319: provider `settings.cache.ttl`;
    /// model (metadata) then selected variant
    /// override it at request time.
    cache_ttl: Option<String>,
    /// Round 319: per-variant cache ttl, keyed by
    /// exact model then variant name.
    variant_cache_ttl: BTreeMap<String, BTreeMap<String, String>>,
    /// Round 319: model-level cache ttl from a
    /// hand-edited native `model_request` entry
    /// (the parsed OpenCode spelling rides in
    /// model metadata and wins over this).
    model_cache_ttl: BTreeMap<String, String>,
    /// Round 320: provider
    /// `settings.reasoningEffort` default; the
    /// model's own level (in its metadata)
    /// overrides it at request time.
    reasoning_effort: Option<String>,
    /// Round 321: provider
    /// `settings.textVerbosity` default; the
    /// model's own level (in its metadata)
    /// overrides it at request time.
    text_verbosity: Option<String>,
    /// Round 329: provider
    /// `settings.serviceTier`; model (metadata)
    /// then selected variant override it at
    /// request time.
    service_tier: Option<String>,
    /// Round 329: per-variant service tier,
    /// keyed by exact model then variant name.
    variant_service_tier: BTreeMap<String, BTreeMap<String, String>>,
    /// Round 329: model-level service tier from
    /// a hand-edited native `model_request`
    /// entry (the parsed OpenCode spelling
    /// rides in model metadata and wins).
    model_service_tier: BTreeMap<String, String>,
    /// Round 330: provider
    /// `settings.parallelToolCalls` default;
    /// the model's own value (in its metadata)
    /// overrides it at request time. Explicit
    /// turn sampling wins over both.
    parallel_tool_calls: Option<bool>,
    /// Round 331: provider
    /// `settings.temperature` default; the
    /// model's own value wins (see
    /// [`OpenAiClient::temperature_for`]).
    temperature: Option<f32>,
    /// Round 332: provider `settings.topP`
    /// default; the model's own value wins
    /// (see [`OpenAiClient::top_p_for`]).
    top_p: Option<f32>,
    /// Round 333: provider
    /// `settings.frequencyPenalty` default;
    /// the model's own value wins (see
    /// [`OpenAiClient::frequency_penalty_for`]).
    frequency_penalty: Option<f32>,
    /// Round 333: provider
    /// `settings.presencePenalty` default;
    /// the model's own value wins (see
    /// [`OpenAiClient::presence_penalty_for`]).
    presence_penalty: Option<f32>,
    /// Round 334: provider
    /// `settings.topK` default; the
    /// model's own value wins (see
    /// [`OpenAiClient::top_k_for`]).
    top_k: Option<u32>,
    /// Round 334: provider
    /// `settings.minP` default; the
    /// model's own value wins (see
    /// [`OpenAiClient::min_p_for`]).
    min_p: Option<f32>,
    /// Round 335: provider
    /// `settings.seed` default; the
    /// model's own value wins (see
    /// [`OpenAiClient::seed_for`]).
    seed: Option<i64>,
    /// Round 336: provider
    /// `settings.maxTokens` default; the
    /// model's own value wins (see
    /// [`OpenAiClient::max_tokens_for`]).
    max_tokens: Option<u32>,
    /// Round 337: provider
    /// `settings.stopSequences` default;
    /// the model's own value wins (see
    /// [`OpenAiClient::stop_sequences_for`]).
    stop_sequences: Option<Vec<String>>,
    /// Round 338: provider
    /// `settings.responseFormat` default;
    /// the model's own value wins (see
    /// [`OpenAiClient::response_format_for`]).
    response_format: Option<String>,
    /// Round 339: validated wire
    /// `json_schema` object paired with a
    /// provider `json_schema` default.
    response_schema: Option<Value>,
    /// Round 338: provider
    /// `settings.toolChoice` default; the
    /// model's own value wins (see
    /// [`OpenAiClient::tool_choice_for`]).
    tool_choice: Option<String>,
    /// Round 340: validated name paired
    /// with a `tool` default; never listed.
    tool_choice_name: Option<String>,
    /// Round 323: provider `settings.encoding`
    /// model (metadata) then selected variant
    /// override it at request time.
    encoding: Option<String>,
    /// Round 323: per-variant encoding, keyed by
    /// exact model then variant name.
    variant_encoding: BTreeMap<String, BTreeMap<String, String>>,
    /// Round 323: model-level encoding from a
    /// hand-edited native `model_request` entry
    /// (the parsed OpenCode spelling rides in
    /// model metadata and wins over this).
    model_encoding: BTreeMap<String, String>,
    /// Round 324: provider `settings.transport`.
    /// `http` is this client's only transport;
    /// `websocket` falls back to HTTP (warned at
    /// config parse, named on listings) — the
    /// value is carried, never acted on as a
    /// WebSocket.
    transport: Option<String>,
}

/// Round 309: how one send attempt failed before
/// response headers — a configured timeout (named,
/// retryable like a connect failure because no
/// output exists yet) or the transport error.
enum SendFailure {
    Timeout(anyhow::Error),
    Transport(reqwest::Error),
}

impl SendFailure {
    /// Top-level error for a failed chat attempt.
    /// A timeout message is safe (field + ms, no
    /// URL/key) and must stay visible — burying it
    /// under anyhow context would leave surfaces
    /// that print `err.to_string()` with a bare
    /// "chat request failed". Transport errors keep
    /// the context form (their Display can carry
    /// the endpoint URL).
    fn into_chat_error(self, streaming: bool, retries: usize) -> anyhow::Error {
        let what = if streaming {
            "streaming chat request failed"
        } else {
            "chat request failed"
        };
        match self {
            SendFailure::Timeout(err) => {
                anyhow!("{err} ({what}{})", retries_note(retries))
            }
            SendFailure::Transport(err) => {
                anyhow!(err).context(format!("{what}{}", retries_note(retries)))
            }
        }
    }
}

/// Alias matching the usual capitalization.
pub type OpenAIClient = OpenAiClient;

impl std::fmt::Debug for OpenAiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the key (a derived Debug used to).
        f.debug_struct("OpenAiClient")
            .field("base_url", &self.base_url)
            .field("has_api_key", &self.has_api_key())
            .field("provider_id", &self.provider_id)
            .field("extra_headers_count", &self.extra_headers.len())
            .field("timeouts", &self.timeouts.label())
            .field("set_cache_key", &self.set_cache_key)
            .finish_non_exhaustive()
    }
}

/// Cap for a non-streaming provider response body.
const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;

impl OpenAiClient {
    pub fn new(base_url: impl Into<String>, api_key: Option<String>) -> Self {
        // No total timeout (streams run long), but a hung connect or a
        // stream that goes silent must not hang the turn forever.
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .read_timeout(std::time::Duration::from_secs(300))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            base_url: trim_base_url(&base_url.into()),
            api_key: api_key.filter(|k| !k.trim().is_empty()),
            provider_id: "custom".to_string(),
            retry_policy: RetryPolicy::default(),
            extra_headers: Vec::new(),
            timeouts: ProviderTimeouts::default(),
            set_cache_key: false,
            body: BTreeMap::new(),
            model_body: BTreeMap::new(),
            model_headers: BTreeMap::new(),
            variant_body: BTreeMap::new(),
            variant_headers: BTreeMap::new(),
            model_wire_ids: BTreeMap::new(),
            model_metadata: BTreeMap::new(),
            compatibility: ProviderCompatibility::default(),
            cache_ttl: None,
            reasoning_effort: None,
            text_verbosity: None,
            service_tier: None,
            parallel_tool_calls: None,
            temperature: None,
            top_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            top_k: None,
            min_p: None,
            seed: None,
            max_tokens: None,
            stop_sequences: None,
            response_format: None,
            response_schema: None,
            tool_choice: None,
            tool_choice_name: None,
            encoding: None,
            transport: None,
            variant_cache_ttl: BTreeMap::new(),
            model_cache_ttl: BTreeMap::new(),
            variant_encoding: BTreeMap::new(),
            model_encoding: BTreeMap::new(),
            variant_service_tier: BTreeMap::new(),
            model_service_tier: BTreeMap::new(),
        }
    }

    /// Attach configured provider timeouts (round
    /// 309). The HTTP client is rebuilt so reqwest's
    /// own read-silence limit follows `chunkTimeout`
    /// (a configured value replaces the standing
    /// 300s, `false` removes it); header/total/chunk
    /// deadlines are additionally enforced by name
    /// around send/body reads below. The 15s connect
    /// limit always stands — `headerTimeout: false`
    /// disables the header wait, not connecting.
    pub fn with_timeouts(mut self, timeouts: ProviderTimeouts) -> Self {
        self.timeouts = timeouts;
        let mut builder = reqwest::Client::builder().connect_timeout(Duration::from_secs(15));
        builder = match timeouts.chunk_timeout {
            Some(ProviderTimeout::Disabled) => builder,
            Some(value) => match value.duration() {
                // Grace past the configured limit:
                // the named chunk deadline below is
                // authoritative, reqwest's read timeout
                // is only a backstop and must not win
                // the race with an unnamed error.
                Some(limit) => builder.read_timeout(limit + Duration::from_secs(30)),
                None => builder.read_timeout(Duration::from_secs(300)),
            },
            None => builder.read_timeout(Duration::from_secs(300)),
        };
        if let Ok(http) = builder.build() {
            self.http = http;
        }
        self
    }

    /// Configured timeouts in force (round 309).
    pub fn timeouts(&self) -> ProviderTimeouts {
        self.timeouts
    }

    /// Round 310: opt in to a stable prompt cache
    /// key (OpenCode `setCacheKey: true`). Only
    /// `true` changes the wire; `false`/absent send
    /// no field, exactly as before this round.
    pub fn with_set_cache_key(mut self, set_cache_key: bool) -> Self {
        self.set_cache_key = set_cache_key;
        self
    }

    /// Whether a prompt cache key will be sent
    /// (round 310). The key value itself is never
    /// exposed on any surface.
    pub fn set_cache_key(&self) -> bool {
        self.set_cache_key && self.provider_id != EXPERIENTIAL_LABS_PRESET_ID
    }

    /// Round 311: attach configured provider
    /// `body` fields (OpenCode `body`). Reserved
    /// or oversized fields drop here even if a
    /// hand-edited config carried them, and
    /// `{env:NAME}` references resolve from the
    /// real environment (unset drops the field).
    pub fn with_body(mut self, body: &BTreeMap<String, Value>) -> Self {
        self.body = resolve_provider_body(body, &|name| std::env::var(name).ok());
        self
    }

    /// Round 311: `body` field names that will be
    /// merged (values never exposed). Empty for
    /// Experiential Labs, which never receives
    /// configured body fields.
    pub fn body_keys(&self) -> Vec<&str> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return Vec::new();
        }
        self.body.keys().map(String::as_str).collect()
    }

    /// Round 312: attach per-model `headers` /
    /// `body` overrides (OpenCode
    /// `models.<id>.*`). Same sanitizing and
    /// `{env:NAME}` resolution as the provider
    /// values; reserved/unusable fields drop here
    /// even from a hand-edited config.
    pub fn with_model_request(
        mut self,
        model_request: &BTreeMap<String, ModelRequestConfig>,
    ) -> Self {
        let env = |name: &str| std::env::var(name).ok();
        for (model, request) in model_request {
            if !request.body.is_empty() {
                self.model_body
                    .insert(model.clone(), resolve_provider_body(&request.body, &env));
            }
            if !request.headers.is_empty() {
                self.model_headers
                    .insert(model.clone(), resolve_headers(&request.headers, &env));
            }
            if let Some(ttl) = request
                .cache_ttl
                .as_deref()
                .map(str::trim)
                .filter(|v| usable_cache_ttl(v))
            {
                self.model_cache_ttl.insert(model.clone(), ttl.to_string());
            }
            if let Some(encoding) = request.encoding.as_deref().filter(|v| usable_encoding(v)) {
                self.model_encoding
                    .insert(model.clone(), encoding.to_string());
            }
            if let Some(tier) = request
                .service_tier
                .as_deref()
                .filter(|v| usable_service_tier(v))
            {
                self.model_service_tier
                    .insert(model.clone(), tier.to_string());
            }
        }
        self
    }

    /// Round 312: per-model `body` field names
    /// for one model (values never exposed).
    /// Empty for Experiential Labs.
    pub fn model_body_keys(&self, model: &str) -> Vec<&str> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return Vec::new();
        }
        self.model_body
            .get(model)
            .map(|body| body.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    /// Round 313: attach per-variant `headers` /
    /// `body` overrides (OpenCode
    /// `models.<id>.variants[].*`). Same sanitizing
    /// and `{env:NAME}` resolution as the provider
    /// and model values; reserved/unusable fields
    /// drop here even from a hand-edited config.
    pub fn with_variant_request(
        mut self,
        variant_request: &BTreeMap<String, BTreeMap<String, ModelRequestConfig>>,
    ) -> Self {
        let env = |name: &str| std::env::var(name).ok();
        for (model, variants) in variant_request {
            for (variant, request) in variants {
                if !request.body.is_empty() {
                    self.variant_body
                        .entry(model.clone())
                        .or_default()
                        .insert(variant.clone(), resolve_provider_body(&request.body, &env));
                }
                if !request.headers.is_empty() {
                    self.variant_headers
                        .entry(model.clone())
                        .or_default()
                        .insert(variant.clone(), resolve_headers(&request.headers, &env));
                }
                if let Some(ttl) = request
                    .cache_ttl
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| usable_cache_ttl(v))
                {
                    self.variant_cache_ttl
                        .entry(model.clone())
                        .or_default()
                        .insert(variant.clone(), ttl.to_string());
                }
                if let Some(encoding) = request.encoding.as_deref().filter(|v| usable_encoding(v)) {
                    self.variant_encoding
                        .entry(model.clone())
                        .or_default()
                        .insert(variant.clone(), encoding.to_string());
                }
                if let Some(tier) = request
                    .service_tier
                    .as_deref()
                    .filter(|v| usable_service_tier(v))
                {
                    self.variant_service_tier
                        .entry(model.clone())
                        .or_default()
                        .insert(variant.clone(), tier.to_string());
                }
            }
        }
        self
    }

    /// Round 313: per-variant `body` field names
    /// for one model#variant (values never
    /// exposed). Empty for Experiential Labs.
    pub fn variant_body_keys(&self, model: &str, variant: &str) -> Vec<&str> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return Vec::new();
        }
        self.variant_body
            .get(model)
            .and_then(|variants| variants.get(variant))
            .map(|body| body.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    /// Round 314: attach selectable-alias -> wire
    /// model id mappings (OpenCode
    /// `models.<id>.modelID`). Unusable or
    /// identity pairs drop here even from a
    /// hand-edited config.
    pub fn with_model_wire_ids(mut self, model_wire_ids: &BTreeMap<String, String>) -> Self {
        self.model_wire_ids = model_wire_ids
            .iter()
            .filter(|(alias, wire)| {
                usable_model_id(alias) && usable_model_id(wire) && alias != wire
            })
            .map(|(alias, wire)| (alias.clone(), wire.clone()))
            .collect();
        self
    }

    /// Round 314: the wire model id a request
    /// naming `model` will send — the configured
    /// `modelID` for that exact alias, else the
    /// model itself. Never remapped for
    /// Experiential Labs. One step only: a wire id
    /// that is itself an alias key is sent as
    /// written, never chained.
    pub fn wire_model_for<'a>(&'a self, model: &'a str) -> &'a str {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return model;
        }
        self.model_wire_ids
            .get(model)
            .map(String::as_str)
            .unwrap_or(model)
    }

    /// Round 315: attach configured model
    /// metadata (OpenCode `models.<id>.name` /
    /// `.limit` / `.cost` / `.capabilities`).
    /// Unusable entries drop here even from a
    /// hand-edited config.
    pub fn with_model_metadata(mut self, model_metadata: &BTreeMap<String, ModelMetadata>) -> Self {
        self.model_metadata = model_metadata
            .iter()
            .filter(|(model, _)| usable_model_id(model))
            .filter_map(|(model, metadata)| {
                metadata.sanitized().map(|clean| (model.clone(), clean))
            })
            .collect();
        self
    }

    /// Round 315: metadata in force for one
    /// exact model, if declared. Never for
    /// Experiential Labs (standing identity).
    pub fn model_metadata_for(&self, model: &str) -> Option<&ModelMetadata> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.model_metadata.get(model)
    }

    /// Round 317: attach provider-level
    /// `compatibility` (OpenCode
    /// `compatibility.reasoningField` /
    /// `maxTokensField`). Unusable fields drop
    /// here even from a hand-edited config.
    pub fn with_compatibility(mut self, compatibility: &ProviderCompatibility) -> Self {
        self.compatibility = compatibility.sanitized();
        self
    }

    /// Round 317: compatibility in force for one
    /// exact model — provider values with the
    /// model's own overriding field-for-field.
    /// Empty for Experiential Labs, whose route
    /// config cannot reshape.
    pub fn compatibility_for(&self, model: &str) -> ProviderCompatibility {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return ProviderCompatibility::default();
        }
        let mut effective = self.compatibility.sanitized();
        if let Some(metadata) = self.model_metadata.get(model) {
            effective.overlay(&metadata.compatibility);
        }
        effective
    }

    /// Round 319: attach provider
    /// `settings.cache.ttl`. An unusable value
    /// drops here even from a hand-edited config.
    pub fn with_cache_ttl(mut self, cache_ttl: Option<&str>) -> Self {
        self.cache_ttl = cache_ttl
            .map(str::trim)
            .filter(|v| usable_cache_ttl(v))
            .map(str::to_string);
        self
    }

    /// Round 319: cache ttl in force for one
    /// model (and selected variant): variant
    /// wins over model, model over provider.
    /// Never for Experiential Labs.
    pub fn cache_ttl_for(&self, model: &str, variant: Option<&str>) -> Option<&str> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(ttl) = variant.and_then(|v| {
            self.variant_cache_ttl
                .get(model)
                .and_then(|variants| variants.get(v))
        }) {
            return Some(ttl);
        }
        if let Some(ttl) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.cache_ttl.as_deref())
        {
            return Some(ttl);
        }
        if let Some(ttl) = self.model_cache_ttl.get(model) {
            return Some(ttl);
        }
        self.cache_ttl.as_deref()
    }

    /// Round 320: attach provider
    /// `settings.reasoningEffort`. An unusable
    /// value drops here even from a hand-edited
    /// config.
    pub fn with_reasoning_effort(mut self, reasoning_effort: Option<&str>) -> Self {
        self.reasoning_effort = reasoning_effort
            .filter(|v| usable_reasoning_effort(v))
            .map(str::to_string);
        self
    }

    /// Round 320: reasoning effort in force for
    /// one model: the model's own
    /// `settings.reasoningEffort` wins over the
    /// provider's. Never for Experiential Labs.
    pub fn reasoning_effort_for(&self, model: &str) -> Option<&str> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(effort) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.reasoning_effort.as_deref())
            .filter(|v| usable_reasoning_effort(v))
        {
            return Some(effort);
        }
        self.reasoning_effort.as_deref()
    }

    /// Round 321: attach provider
    /// `settings.textVerbosity`. An unusable
    /// value drops here even from a hand-edited
    /// config.
    pub fn with_text_verbosity(mut self, text_verbosity: Option<&str>) -> Self {
        self.text_verbosity = text_verbosity
            .filter(|v| usable_text_verbosity(v))
            .map(str::to_string);
        self
    }

    /// Round 321: text verbosity in force for
    /// one model: the model's own
    /// `settings.textVerbosity` wins over the
    /// provider's. Never for Experiential Labs.
    pub fn text_verbosity_for(&self, model: &str) -> Option<&str> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(verbosity) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.text_verbosity.as_deref())
            .filter(|v| usable_text_verbosity(v))
        {
            return Some(verbosity);
        }
        self.text_verbosity.as_deref()
    }

    /// Round 329: attach provider
    /// `settings.serviceTier`. An unusable
    /// value drops here even from a hand-edited
    /// config.
    pub fn with_service_tier(mut self, service_tier: Option<&str>) -> Self {
        self.service_tier = service_tier
            .filter(|v| usable_service_tier(v))
            .map(str::to_string);
        self
    }

    /// Round 329: service tier in force for one
    /// model (and selected variant): variant
    /// wins over model, model over provider —
    /// the most specific value wins, `auto`
    /// included, so a model/variant can hand
    /// the choice back to the endpoint default.
    /// Never for Experiential Labs.
    pub fn service_tier_for(&self, model: &str, variant: Option<&str>) -> Option<&str> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(tier) = variant.and_then(|v| {
            self.variant_service_tier
                .get(model)
                .and_then(|variants| variants.get(v))
        }) {
            return Some(tier);
        }
        if let Some(tier) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.service_tier.as_deref())
            .filter(|v| usable_service_tier(v))
        {
            return Some(tier);
        }
        if let Some(tier) = self.model_service_tier.get(model) {
            return Some(tier);
        }
        self.service_tier.as_deref()
    }

    /// Round 330: attach provider
    /// `settings.parallelToolCalls`.
    pub fn with_parallel_tool_calls(mut self, parallel_tool_calls: Option<bool>) -> Self {
        self.parallel_tool_calls = parallel_tool_calls;
        self
    }

    /// Round 330: parallel-tool-calls default
    /// in force for one model: the model's own
    /// `settings.parallelToolCalls` wins over
    /// the provider's. Never for Experiential
    /// Labs.
    pub fn parallel_tool_calls_for(&self, model: &str) -> Option<bool> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.parallel_tool_calls)
        {
            return Some(value);
        }
        self.parallel_tool_calls
    }

    /// Round 331: attach provider
    /// `settings.temperature`. An unusable
    /// value drops here even from a
    /// hand-edited config.
    pub fn with_temperature(mut self, temperature: Option<f32>) -> Self {
        self.temperature = temperature.filter(|v| usable_temperature(*v));
        self
    }

    /// Round 331: temperature default in force
    /// for one model: the model's own
    /// `settings.temperature` wins over the
    /// provider's. Never for Experiential
    /// Labs.
    pub fn temperature_for(&self, model: &str) -> Option<f32> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.temperature)
            .filter(|v| usable_temperature(*v))
        {
            return Some(value);
        }
        self.temperature.filter(|v| usable_temperature(*v))
    }

    /// Round 332: attach provider
    /// `settings.topP`. An unusable value
    /// drops here even from a hand-edited
    /// config.
    pub fn with_top_p(mut self, top_p: Option<f32>) -> Self {
        self.top_p = top_p.filter(|v| usable_top_p(*v));
        self
    }

    /// Round 332: top-p default in force for
    /// one model: the model's own
    /// `settings.topP` wins over the
    /// provider's. Never for Experiential
    /// Labs.
    pub fn top_p_for(&self, model: &str) -> Option<f32> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.top_p)
            .filter(|v| usable_top_p(*v))
        {
            return Some(value);
        }
        self.top_p.filter(|v| usable_top_p(*v))
    }

    /// Round 333: attach provider
    /// `settings.frequencyPenalty`. An
    /// unusable value drops here even from
    /// a hand-edited config.
    pub fn with_frequency_penalty(mut self, frequency_penalty: Option<f32>) -> Self {
        self.frequency_penalty = frequency_penalty.filter(|v| usable_frequency_penalty(*v));
        self
    }

    /// Round 333: frequency-penalty default
    /// in force for one model: the model's
    /// own `settings.frequencyPenalty` wins
    /// over the provider's. Never for
    /// Experiential Labs.
    pub fn frequency_penalty_for(&self, model: &str) -> Option<f32> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.frequency_penalty)
            .filter(|v| usable_frequency_penalty(*v))
        {
            return Some(value);
        }
        self.frequency_penalty
            .filter(|v| usable_frequency_penalty(*v))
    }

    /// Round 333: attach provider
    /// `settings.presencePenalty`. An
    /// unusable value drops here even from
    /// a hand-edited config.
    pub fn with_presence_penalty(mut self, presence_penalty: Option<f32>) -> Self {
        self.presence_penalty = presence_penalty.filter(|v| usable_presence_penalty(*v));
        self
    }

    /// Round 333: presence-penalty default
    /// in force for one model: the model's
    /// own `settings.presencePenalty` wins
    /// over the provider's. Never for
    /// Experiential Labs.
    pub fn presence_penalty_for(&self, model: &str) -> Option<f32> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.presence_penalty)
            .filter(|v| usable_presence_penalty(*v))
        {
            return Some(value);
        }
        self.presence_penalty
            .filter(|v| usable_presence_penalty(*v))
    }

    /// Round 334: attach provider
    /// `settings.topK`. An unusable value
    /// drops here even from a hand-edited
    /// config.
    pub fn with_top_k(mut self, top_k: Option<u32>) -> Self {
        self.top_k = top_k.filter(|v| usable_top_k(*v));
        self
    }

    /// Round 334: top-k default in force
    /// for one model: the model's own
    /// `settings.topK` wins over the
    /// provider's. Never for Experiential
    /// Labs.
    pub fn top_k_for(&self, model: &str) -> Option<u32> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.top_k)
            .filter(|v| usable_top_k(*v))
        {
            return Some(value);
        }
        self.top_k.filter(|v| usable_top_k(*v))
    }

    /// Round 334: attach provider
    /// `settings.minP`. An unusable value
    /// drops here even from a hand-edited
    /// config.
    pub fn with_min_p(mut self, min_p: Option<f32>) -> Self {
        self.min_p = min_p.filter(|v| usable_min_p(*v));
        self
    }

    /// Round 334: min-p default in force
    /// for one model: the model's own
    /// `settings.minP` wins over the
    /// provider's. Never for Experiential
    /// Labs.
    pub fn min_p_for(&self, model: &str) -> Option<f32> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.min_p)
            .filter(|v| usable_min_p(*v))
        {
            return Some(value);
        }
        self.min_p.filter(|v| usable_min_p(*v))
    }

    /// Round 335: attach provider
    /// `settings.seed`. An unusable value
    /// drops here even from a hand-edited
    /// config.
    pub fn with_seed(mut self, seed: Option<i64>) -> Self {
        self.seed = seed.filter(|v| usable_seed(*v));
        self
    }

    /// Round 335: seed default in force
    /// for one model: the model's own
    /// `settings.seed` wins over the
    /// provider's. Never for Experiential
    /// Labs.
    pub fn seed_for(&self, model: &str) -> Option<i64> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.seed)
            .filter(|v| usable_seed(*v))
        {
            return Some(value);
        }
        self.seed.filter(|v| usable_seed(*v))
    }

    /// Round 336: attach provider
    /// `settings.maxTokens`. An unusable
    /// value drops here even from a
    /// hand-edited config.
    pub fn with_max_tokens_default(mut self, max_tokens: Option<u32>) -> Self {
        self.max_tokens = max_tokens.filter(|v| usable_max_tokens(*v));
        self
    }

    /// Round 336: max-tokens default in
    /// force for one model: the model's
    /// own `settings.maxTokens` wins
    /// over the provider's. Never for
    /// Experiential Labs.
    pub fn max_tokens_for(&self, model: &str) -> Option<u32> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.max_tokens)
            .filter(|v| usable_max_tokens(*v))
        {
            return Some(value);
        }
        self.max_tokens.filter(|v| usable_max_tokens(*v))
    }

    /// Round 337: attach provider
    /// `settings.stopSequences`. An
    /// unusable value drops here even
    /// from a hand-edited config.
    pub fn with_stop_sequences_default(mut self, stop_sequences: Option<Vec<String>>) -> Self {
        self.stop_sequences = stop_sequences.filter(|v| usable_stop_sequences(v));
        self
    }

    /// Round 337: stop-sequences default
    /// in force for one model: the
    /// model's own
    /// `settings.stopSequences` wins over
    /// the provider's. Never for
    /// Experiential Labs.
    pub fn stop_sequences_for(&self, model: &str) -> Option<Vec<String>> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(value) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.stop_sequences.as_ref())
            .filter(|v| usable_stop_sequences(v))
        {
            return Some(value.clone());
        }
        self.stop_sequences
            .as_ref()
            .filter(|v| usable_stop_sequences(v))
            .cloned()
    }

    /// Round 338: attach provider
    /// `settings.responseFormat`. An
    /// unusable value drops here even from
    /// a hand-edited config.
    pub fn with_response_format_default(
        mut self,
        response_format: Option<&str>,
        response_schema: Option<&Value>,
    ) -> Self {
        if usable_response_format_default(response_format, response_schema) {
            self.response_format = response_format.map(str::to_string);
            self.response_schema = response_schema.cloned();
        } else {
            self.response_format = None;
            self.response_schema = None;
        }
        self
    }

    /// Round 338: response-format default
    /// in force for one model: the model's
    /// own `settings.responseFormat` wins
    /// over the provider's. Never for
    /// Experiential Labs.
    pub fn response_format_for(&self, model: &str) -> Option<Value> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(metadata) = self.model_metadata.get(model) {
            if let Some(wire) = response_format_wire(
                metadata.response_format.as_deref(),
                metadata.response_schema.as_ref(),
            ) {
                return Some(wire);
            }
        }
        response_format_wire(
            self.response_format.as_deref(),
            self.response_schema.as_ref(),
        )
    }

    /// Round 338: attach provider
    /// `settings.toolChoice`. An unusable
    /// value drops here even from a
    /// hand-edited config.
    pub fn with_tool_choice_default(
        mut self,
        tool_choice: Option<&str>,
        tool_choice_name: Option<&str>,
    ) -> Self {
        if usable_tool_choice_default(tool_choice, tool_choice_name) {
            self.tool_choice = tool_choice.map(str::to_string);
            self.tool_choice_name = tool_choice_name.map(str::to_string);
        } else {
            self.tool_choice = None;
            self.tool_choice_name = None;
        }
        self
    }

    /// Round 338: tool-choice default in
    /// force for one model: the model's
    /// own `settings.toolChoice` wins over
    /// the provider's. Never for
    /// Experiential Labs.
    pub fn tool_choice_for(&self, model: &str) -> Option<(&str, Option<&str>)> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(metadata) = self.model_metadata.get(model) {
            if usable_tool_choice_default(
                metadata.tool_choice.as_deref(),
                metadata.tool_choice_name.as_deref(),
            ) {
                return metadata
                    .tool_choice
                    .as_deref()
                    .map(|choice| (choice, metadata.tool_choice_name.as_deref()));
            }
        }
        usable_tool_choice_default(
            self.tool_choice.as_deref(),
            self.tool_choice_name.as_deref(),
        )
        .then(|| {
            self.tool_choice
                .as_deref()
                .map(|choice| (choice, self.tool_choice_name.as_deref()))
        })
        .flatten()
    }

    /// Round 340: the wire `tool_choice`
    /// for the default in force, or `None`
    /// to keep the standing `auto`. The
    /// string choices ride as before; the
    /// specific-tool form rides only when
    /// the named tool is among the tools
    /// actually offered in the final body
    /// and this is a turn's opening call
    /// (last message from the user) — a
    /// withheld/absent tool is never
    /// resurrected and after tool results
    /// `auto` returns, so the default
    /// cannot force a tool loop.
    pub fn tool_choice_wire_for(
        &self,
        model: &str,
        tools: Option<&Vec<Value>>,
        opening: bool,
    ) -> Option<Value> {
        let (choice, name) = self.tool_choice_for(model)?;
        match (choice, name) {
            ("tool", Some(name)) => {
                let offered = tools.is_some_and(|tools| {
                    tools.iter().any(|tool| {
                        tool.pointer("/function/name").and_then(Value::as_str) == Some(name)
                    })
                });
                (opening && offered)
                    .then(|| serde_json::json!({"type": "function", "function": {"name": name}}))
            }
            (choice, None) => Some(Value::String(choice.to_string())),
            _ => None,
        }
    }

    /// Round 323: attach provider
    /// `settings.encoding`. An unusable value
    /// drops here even from a hand-edited
    /// config.
    pub fn with_encoding(mut self, encoding: Option<&str>) -> Self {
        self.encoding = encoding.filter(|v| usable_encoding(v)).map(str::to_string);
        self
    }

    /// Round 323: encoding in force for one
    /// model (and selected variant): variant
    /// wins over model, model over provider —
    /// the most specific value wins, `none`
    /// included, so a model/variant can turn a
    /// provider encoding back off. Never for
    /// Experiential Labs.
    pub fn encoding_for(&self, model: &str, variant: Option<&str>) -> Option<&str> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        if let Some(encoding) = variant.and_then(|v| {
            self.variant_encoding
                .get(model)
                .and_then(|variants| variants.get(v))
        }) {
            return Some(encoding);
        }
        if let Some(encoding) = self
            .model_metadata
            .get(model)
            .and_then(|metadata| metadata.encoding.as_deref())
            .filter(|v| usable_encoding(v))
        {
            return Some(encoding);
        }
        if let Some(encoding) = self.model_encoding.get(model) {
            return Some(encoding);
        }
        self.encoding.as_deref()
    }

    /// Round 324: attach provider
    /// `settings.transport`. An unusable value
    /// drops here even from a hand-edited
    /// config. Either usable value sends over
    /// HTTP — `http` by configuration,
    /// `websocket` by the warned fallback — so
    /// the wire is unchanged either way.
    pub fn with_transport(mut self, transport: Option<&str>) -> Self {
        self.transport = transport
            .filter(|v| usable_transport(v))
            .map(str::to_string);
        self
    }

    /// Round 324: configured transport in
    /// force (`http`/`websocket`), or `None`
    /// when unset. Never for Experiential
    /// Labs. The actual transport is always
    /// HTTP in this build; a `websocket` value
    /// here means the fallback was warned at
    /// config parse and named on listings.
    pub fn transport(&self) -> Option<&str> {
        if self.provider_id == EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.transport.as_deref()
    }

    /// Round 323: the wire bytes for one
    /// chat/stream body plus the
    /// `Content-Encoding` value to send, if
    /// any. Unset/`none` is the plain JSON
    /// exactly as before this round.
    fn encoded_body(&self, request: &ChatRequest, body: &Value) -> (Vec<u8>, Option<&'static str>) {
        let json = serde_json::to_vec(body).unwrap_or_default();
        encode_request_body(
            self.encoding_for(&request.model, request.variant.as_deref()),
            &json,
        )
    }

    /// Round 315: refuse a request the declared
    /// capabilities exclude — today image input
    /// on a model whose declared input modalities
    /// have no `image`. Named by model and field;
    /// nothing is sent and no image data is
    /// echoed. Undeclared modalities refuse
    /// nothing (unknown stays unknown).
    pub fn check_model_capabilities(&self, request: &ChatRequest) -> anyhow::Result<()> {
        if let Some(metadata) = self.model_metadata_for(&request.model) {
            // Round 327: a declared non-chat `type`
            // refuses a chat request pre-send, in
            // the shared client so agent steps,
            // subagent children, titles and
            // summaries inherit it — nothing is
            // contacted or billed. Never for
            // Experiential Labs (no metadata there).
            if let Some(kind) = metadata.model_type.as_deref().filter(|k| *k != "chat") {
                anyhow::bail!(
                    "model {:?} is declared type {kind} (models.<id>.type) — only chat models are offered for sessions; pick a chat model; nothing was sent",
                    request.model
                );
            }
            if !metadata.input_modalities.is_empty()
                && !metadata.input_modalities.iter().any(|m| m == "image")
                && request.messages.iter().any(|m| !m.images.is_empty())
            {
                anyhow::bail!(
                    "model {:?} declares input modalities without image (capabilities.input) — remove the image attachment or pick a vision model; nothing was sent",
                    request.model
                );
            }
        }
        Ok(())
    }

    /// Round 312: header names that will be sent
    /// for one model — provider headers with
    /// same-name (case-insensitive) model headers
    /// replacing them, model-only names appended.
    /// Values never exposed.
    pub fn header_names_for(&self, model: &str) -> Vec<String> {
        self.headers_for(Some(model), None)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    /// Round 313: header names that will be sent
    /// for one model#variant — provider, then
    /// model, then variant, same-name
    /// (case-insensitive) later headers replacing
    /// earlier ones. Values never exposed.
    pub fn header_names_for_variant(&self, model: &str, variant: &str) -> Vec<String> {
        self.headers_for(Some(model), Some(variant))
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    /// Round 312/313: the final header list for a
    /// request naming `model` and optionally a
    /// selected `variant` (or provider headers
    /// alone when it names neither): provider
    /// first, model second, variant last, later
    /// same-name (case-insensitive) headers
    /// replacing earlier ones.
    fn headers_for(&self, model: Option<&str>, variant: Option<&str>) -> Vec<(String, String)> {
        fn overlay(
            base: Vec<(String, String)>,
            over: &[(String, String)],
        ) -> Vec<(String, String)> {
            let mut out: Vec<(String, String)> = base
                .into_iter()
                .filter(|(name, _)| {
                    !over
                        .iter()
                        .any(|(over_name, _)| over_name.eq_ignore_ascii_case(name))
                })
                .collect();
            out.extend(over.iter().cloned());
            out
        }
        let mut out = self.extra_headers.clone();
        if let Some(model_headers) = model.and_then(|m| self.model_headers.get(m)) {
            out = overlay(out, model_headers);
        }
        if let Some(variant_headers) = model
            .zip(variant)
            .and_then(|(m, v)| self.variant_headers.get(m).and_then(|vs| vs.get(v)))
        {
            out = overlay(out, variant_headers);
        }
        out
    }

    /// The wire body for one chat/stream request:
    /// configured `body` fields merged under the
    /// turn's own (round 311), plus a stable
    /// `prompt_cache_key` with `setCacheKey: true`
    /// (round 310, see [`prompt_cache_key`]).
    /// Neither is ever sent to Experiential Labs,
    /// and `GET /models` has no body to merge into.
    fn body_for(&self, request: &ChatRequest) -> Value {
        let mut body = request.to_json();
        // Round 314: a configured alias sends its
        // `modelID` as the request model. Everything
        // else in the turn — session storage,
        // variant identity, per-model/variant
        // overrides, usage accounting — keeps the
        // selectable alias; only this wire field
        // changes, exactly once.
        let wire_model = self.wire_model_for(&request.model);
        if wire_model != request.model {
            body["model"] = Value::String(wire_model.to_string());
        }
        // Round 315: declared capabilities guard
        // the wire — tools/tool_choice/
        // parallel_tool_calls are withheld when
        // `capabilities.tools` is false, the
        // temperature field when
        // `capabilities.temperature` is false, and
        // a stated max_tokens/max_completion_tokens
        // is capped at `limit.output` (an unstated
        // one stays unstated; the endpoint's own
        // default stands). Configured `body`
        // fields cannot resurrect any of these:
        // tools/tool_choice/parallel_tool_calls
        // are reserved body keys, and the merge
        // below only fills absent fields — so a
        // body `temperature`/`max_tokens` default
        // is re-guarded after the merge.
        let metadata = self.model_metadata_for(&request.model).cloned();
        if let Some(metadata) = &metadata {
            if let Some(map) = body.as_object_mut() {
                if metadata.tools_supported == Some(false) {
                    map.remove("tools");
                    map.remove("tool_choice");
                    map.remove("parallel_tool_calls");
                }
                if metadata.temperature_supported == Some(false) {
                    map.remove("temperature");
                }
                if let Some(output) = metadata.output_limit {
                    for key in ["max_tokens", "max_completion_tokens"] {
                        if let Some(value) = map.get(key).and_then(Value::as_u64) {
                            if value > output {
                                map.insert(key.to_string(), Value::from(output));
                            }
                        }
                    }
                }
            }
        }
        // Round 311: configured `body` fields merge
        // under the turn's own fields — a field the
        // request already set (sampling, limits,
        // tools) always wins, so config supplies
        // gateway defaults, never overrides a turn.
        // Never sent to Experiential Labs: an
        // unasked field can break its free route,
        // the same rule as `parallel_tool_calls`.
        if self.provider_id != EXPERIENTIAL_LABS_PRESET_ID {
            // Round 312/313: provider fields first,
            // the model's fields deep-merged over
            // them, the selected variant's last
            // (nested objects merge, scalars/arrays
            // replace), the combined map sanitized
            // to the standing bounds, all under the
            // turn's own fields. A variant named for
            // another model, or no variant at all,
            // contributes nothing.
            let mut configured = self.body.clone();
            if let Some(model_body) = self.model_body.get(&request.model) {
                if !model_body.is_empty() {
                    configured = merge_body_fields(&configured, model_body);
                }
            }
            if let Some(variant_body) = request.variant.as_deref().and_then(|variant| {
                self.variant_body
                    .get(&request.model)
                    .and_then(|variants| variants.get(variant))
            }) {
                if !variant_body.is_empty() {
                    configured = merge_body_fields(&configured, variant_body);
                }
            }
            let configured = sanitize_provider_body(&configured).0;
            if let Some(map) = body.as_object_mut() {
                for (key, value) in &configured {
                    map.entry(key.clone()).or_insert_with(|| value.clone());
                }
            }
        }
        // Round 315: re-guard fields a configured
        // `body` default may have filled in.
        if let Some(metadata) = &metadata {
            if let Some(map) = body.as_object_mut() {
                if metadata.temperature_supported == Some(false) {
                    map.remove("temperature");
                }
                if let Some(output) = metadata.output_limit {
                    for key in ["max_tokens", "max_completion_tokens"] {
                        if let Some(value) = map.get(key).and_then(Value::as_u64) {
                            if value > output {
                                map.insert(key.to_string(), Value::from(output));
                            }
                        }
                    }
                }
            }
        }
        // Round 336: provider/model
        // `settings.maxTokens` fills the
        // wire output cap only when the
        // turn set none under either
        // spelling \u{2014} flag/config/
        // agent/command/selected-variant
        // sampling and a configured
        // `body.max_tokens` /
        // `body.max_completion_tokens` all
        // win, so this is a default, never
        // an override. The filled value is
        // capped at a declared
        // `limit.output` here, and the
        // compatibility rename below then
        // sends it under
        // `maxTokensField` when one is
        // declared. Unset sends nothing
        // (byte-identical); Experiential
        // Labs never receives it.
        if body.get("max_tokens").is_none() && body.get("max_completion_tokens").is_none() {
            if let Some(value) = self.max_tokens_for(&request.model) {
                let capped = metadata
                    .as_ref()
                    .and_then(|m| m.output_limit)
                    .map_or(u64::from(value), |output| u64::from(value).min(output));
                body["max_tokens"] = json!(capped);
            }
        }
        // Round 337: `settings.stopSequences`
        // fills the wire `stop` field only
        // when the turn set none — flag/
        // config/agent/command/selected-
        // variant sampling and a configured
        // `body.stop` all win, so this is a
        // default, never an override.
        // Unset sends nothing
        // (byte-identical); Experiential
        // Labs never receives it.
        if body.get("stop").is_none() {
            if let Some(value) = self.stop_sequences_for(&request.model) {
                body["stop"] = json!(value);
            }
        }
        // Round 338: `settings.responseFormat`
        // fills the wire `response_format`
        // only when the turn set none —
        // flag/config/agent/command/selected-
        // variant sampling and a configured
        // `body.response_format` all win, so
        // this is a default, never an
        // override. Internal prose jobs
        // suppress it (a summary/title stays
        // prose even under a json default).
        // Unset sends nothing
        // (byte-identical); Experiential
        // Labs never receives it.
        if body.get("response_format").is_none() && !request.suppress_response_format_default {
            if let Some(wire) = self.response_format_for(&request.model) {
                body["response_format"] = wire;
            }
        }
        // Round 338: `settings.toolChoice`
        // fills the wire `tool_choice` only
        // when the turn set none and tools
        // are actually present in the final
        // body — flag/config/agent/command/
        // selected-variant sampling wins (the
        // standing `auto` beside tools is
        // what an unset turn sends, so the
        // request, not the body, says whether
        // the turn chose), a no-tools call
        // sends nothing,
        // `capabilities.tools: false`
        // withholding is not resurrected, and
        // a configured `body.tool_choice`
        // stays a reserved key, never a back
        // door. Unset keeps `auto`
        // (byte-identical); Experiential
        // Labs never receives it.
        if request.tool_choice.is_none()
            && body
                .get("tools")
                .and_then(Value::as_array)
                .is_some_and(|tools| !tools.is_empty())
        {
            let opening = request
                .messages
                .last()
                .is_some_and(|message| message.role == Role::User);
            if let Some(wire) = self.tool_choice_wire_for(
                &request.model,
                body.get("tools").and_then(Value::as_array),
                opening,
            ) {
                body["tool_choice"] = wire;
            }
        }
        // Round 317/318: compatibility in force
        // for this model — prior assistant
        // reasoning is restored under
        // `reasoningField` (only when declared;
        // undeclared keeps the standing omission,
        // so strict endpoints never see an
        // unasked field), `requireReasoning: true`
        // puts that field (or `reasoning_content`
        // when none is declared) on every prior
        // assistant message, empty when there was
        // no reasoning, a stated output cap is
        // sent as `maxTokensField` (renaming
        // whichever spelling the turn or a
        // configured `body` default supplied; an
        // unstated cap stays unstated),
        // `requireAssistantAfterTool: true`
        // inserts an assistant message between a
        // tool result and the next user message,
        // `cacheFormat` marks the last tool
        // definition (`anthropic` only), the
        // system prompt and the latest message
        // with an ephemeral `cache_control`
        // breakpoint, and `streamUsage` sets or
        // withholds `stream_options.include_usage`
        // on streamed requests. Never for
        // Experiential Labs (empty compatibility).
        let compatibility = self.compatibility_for(&request.model);
        if let Some(map) = body.as_object_mut() {
            let reasoning_field = compatibility.reasoning_field.clone().or_else(|| {
                (compatibility.require_reasoning == Some(true))
                    .then(|| "reasoning_content".to_string())
            });
            if let Some(field) = &reasoning_field {
                if let Some(messages) = map.get_mut("messages").and_then(Value::as_array_mut) {
                    for (message, wire) in request.messages.iter().zip(messages.iter_mut()) {
                        if message.role == Role::Assistant {
                            match message.reasoning.as_deref().filter(|r| !r.is_empty()) {
                                Some(reasoning) => {
                                    wire[field.as_str()] = Value::String(reasoning.to_string());
                                }
                                None if compatibility.require_reasoning == Some(true) => {
                                    wire[field.as_str()] = Value::String(String::new());
                                }
                                None => {}
                            }
                        }
                    }
                }
            }
            if compatibility.require_assistant_after_tool == Some(true) {
                if let Some(messages) = map.get_mut("messages").and_then(Value::as_array_mut) {
                    let mut out: Vec<Value> = Vec::with_capacity(messages.len());
                    for wire in messages.drain(..) {
                        let needs_assistant = out
                            .last()
                            .and_then(|m: &Value| m.get("role"))
                            .and_then(Value::as_str)
                            == Some("tool")
                            && wire.get("role").and_then(Value::as_str) == Some("user");
                        if needs_assistant {
                            out.push(json!({"role": "assistant", "content": ""}));
                        }
                        out.push(wire);
                    }
                    *messages = out;
                }
            }
            if let Some(format) = &compatibility.cache_format {
                if format == "anthropic" {
                    if let Some(tools) = map.get_mut("tools").and_then(Value::as_array_mut) {
                        if let Some(last) = tools.last_mut() {
                            last["cache_control"] = json!({"type": "ephemeral"});
                        }
                    }
                }
                if let Some(messages) = map.get_mut("messages").and_then(Value::as_array_mut) {
                    // System prompt first, then the
                    // latest message; a message that
                    // is both is marked once. A
                    // message with no content block
                    // (an assistant tool-call turn)
                    // carries no marker — there is
                    // nothing to attach it to.
                    let system_index = messages
                        .iter()
                        .position(|m| m.get("role").and_then(Value::as_str) == Some("system"));
                    let latest_index = messages.len().checked_sub(1);
                    for index in [system_index, latest_index].into_iter().flatten() {
                        mark_cache_breakpoint(&mut messages[index]);
                    }
                }
            }
            if let Some(field) = &compatibility.max_tokens_field {
                let other = if field == "max_tokens" {
                    "max_completion_tokens"
                } else {
                    "max_tokens"
                };
                if let Some(value) = map.remove(other) {
                    // The turn's own cap (always
                    // written `max_tokens`) beats a
                    // configured `body` default under
                    // the other spelling.
                    if field != "max_tokens" || !map.contains_key(field.as_str()) {
                        map.insert(field.clone(), value);
                    }
                }
            }
            match compatibility.stream_usage {
                Some(true) if request.stream => {
                    map.insert("stream_options".to_string(), json!({"include_usage": true}));
                }
                Some(false) => {
                    map.remove("stream_options");
                }
                _ => {}
            }
        }
        // Round 319: `settings.cache.ttl` on the
        // OpenAI-Chat wire (OpenCode Models docs):
        // `24h` goes to `prompt_cache_retention`,
        // any other duration to
        // `prompt_cache_options.ttl`, sent as
        // given. A configured `body` field under
        // either spelling wins (the ttl adds
        // nothing), unset sends nothing — existing
        // configs stay byte-identical — and
        // Experiential Labs never receives it.
        if let Some(ttl) = self
            .cache_ttl_for(&request.model, request.variant.as_deref())
            .map(str::to_string)
        {
            if body.get("prompt_cache_retention").is_none()
                && body.get("prompt_cache_options").is_none()
            {
                if ttl == "24h" {
                    body["prompt_cache_retention"] = Value::String(ttl);
                } else {
                    body["prompt_cache_options"] = json!({ "ttl": ttl });
                }
            }
        }
        // Round 320: provider/model
        // `settings.reasoningEffort` fills the
        // wire `reasoning_effort` only when the
        // turn set none — flag/config/agent/
        // command/selected-variant sampling and a
        // configured `body.reasoning_effort` (or a
        // nested `reasoning` object) all win, so
        // this is a default, never an override.
        // Unset sends nothing (byte-identical);
        // Experiential Labs never receives it.
        if body.get("reasoning_effort").is_none() && body.get("reasoning").is_none() {
            if let Some(effort) = self
                .reasoning_effort_for(&request.model)
                .map(str::to_string)
            {
                body["reasoning_effort"] = Value::String(effort);
            }
        }
        // Round 321: provider/model
        // `settings.textVerbosity` fills the
        // wire `verbosity` only when the turn
        // set none — flag/config/agent/command/
        // selected-variant sampling and a
        // configured `body.verbosity` (or a
        // nested `text` object) all win, so
        // this is a default, never an override.
        // Unset sends nothing (byte-identical);
        // Experiential Labs never receives it.
        if body.get("verbosity").is_none() && body.get("text").is_none() {
            if let Some(verbosity) = self.text_verbosity_for(&request.model).map(str::to_string) {
                body["verbosity"] = Value::String(verbosity);
            }
        }
        // Round 329: provider/model/variant
        // `settings.serviceTier` fills the wire
        // `service_tier` only when the body set
        // none — a configured `body.service_tier`
        // (the more explicit spelling) wins, so
        // this is a default, never an override.
        // Unset sends nothing (byte-identical,
        // the endpoint's `auto` stands);
        // Experiential Labs never receives it.
        if body.get("service_tier").is_none() {
            if let Some(tier) = self
                .service_tier_for(&request.model, request.variant.as_deref())
                .map(str::to_string)
            {
                body["service_tier"] = Value::String(tier);
            }
        }
        // Round 330: provider/model
        // `settings.parallelToolCalls` fills the
        // wire `parallel_tool_calls` only when
        // the turn set none and tools are
        // actually present in the final body —
        // flag/config/agent/command/selected-
        // variant sampling wins, a no-tools call
        // (title/small/summary/compaction) sends
        // nothing, `capabilities.tools: false`
        // withholding is not resurrected, and a
        // configured `body.parallel_tool_calls`
        // stays a reserved key, never a back
        // door. Unset sends nothing
        // (byte-identical); Experiential Labs
        // never receives it.
        if body.get("parallel_tool_calls").is_none()
            && body
                .get("tools")
                .and_then(Value::as_array)
                .is_some_and(|tools| !tools.is_empty())
        {
            if let Some(value) = self.parallel_tool_calls_for(&request.model) {
                body["parallel_tool_calls"] = Value::Bool(value);
            }
        }
        // Round 331: provider/model
        // `settings.temperature` fills the wire
        // `temperature` only when the turn set
        // none \u{2014} flag/config/agent/command/
        // selected-variant sampling and a
        // configured `body.temperature` all win,
        // so this is a default, never an
        // override. `capabilities.temperature:
        // false` withholding is not resurrected.
        // Unset sends nothing (byte-identical);
        // Experiential Labs never receives it.
        if body.get("temperature").is_none()
            && metadata
                .as_ref()
                .is_none_or(|m| m.temperature_supported != Some(false))
        {
            if let Some(value) = self.temperature_for(&request.model) {
                body["temperature"] = json!(value);
            }
        }
        // Round 332: provider/model
        // `settings.topP` fills the wire
        // `top_p` only when the turn set none
        // \u{2014} flag/config/agent/command/
        // selected-variant sampling and a
        // configured `body.top_p` all win, so
        // this is a default, never an
        // override. Unset sends nothing
        // (byte-identical); Experiential Labs
        // never receives it.
        if body.get("top_p").is_none() {
            if let Some(value) = self.top_p_for(&request.model) {
                body["top_p"] = json!(value);
            }
        }
        // Round 333: provider/model
        // `settings.frequencyPenalty` /
        // `settings.presencePenalty` fill the
        // wire penalties only when the turn
        // set none \u{2014} flag/config/agent/
        // command/selected-variant sampling
        // and configured body penalties all
        // win, so these are defaults, never
        // overrides. Unset sends nothing
        // (byte-identical); Experiential Labs
        // never receives them.
        if body.get("frequency_penalty").is_none() {
            if let Some(value) = self.frequency_penalty_for(&request.model) {
                // Shortest-display form, like the
                // turn penalty, so 0.6 sends as
                // 0.6, not the exact f32 value.
                body["frequency_penalty"] = value
                    .to_string()
                    .parse::<f64>()
                    .ok()
                    .and_then(serde_json::Number::from_f64)
                    .map(Value::Number)
                    .unwrap_or_else(|| json!(value));
            }
        }
        if body.get("presence_penalty").is_none() {
            if let Some(value) = self.presence_penalty_for(&request.model) {
                body["presence_penalty"] = value
                    .to_string()
                    .parse::<f64>()
                    .ok()
                    .and_then(serde_json::Number::from_f64)
                    .map(Value::Number)
                    .unwrap_or_else(|| json!(value));
            }
        }
        // Round 334: provider/model
        // `settings.topK` / `settings.minP`
        // fill the wire `top_k` / `min_p`
        // only when the turn set none
        // \u{2014} flag/config/agent/
        // command/selected-variant sampling
        // and configured body values all
        // win, so these are defaults, never
        // overrides. Unset sends nothing
        // (byte-identical); Experiential
        // Labs never receives them.
        if body.get("top_k").is_none() {
            if let Some(value) = self.top_k_for(&request.model) {
                body["top_k"] = json!(value);
            }
        }
        if body.get("min_p").is_none() {
            if let Some(value) = self.min_p_for(&request.model) {
                // Shortest-display form, like
                // the turn min-p, so 0.1 sends
                // as 0.1, not the exact f32
                // value.
                body["min_p"] = value
                    .to_string()
                    .parse::<f64>()
                    .ok()
                    .and_then(serde_json::Number::from_f64)
                    .map(Value::Number)
                    .unwrap_or_else(|| json!(value));
            }
        }
        // Round 335: provider/model
        // `settings.seed` fills the wire
        // `seed` only when the turn set
        // none \u{2014} flag/config/agent/
        // command/selected-variant sampling
        // and a configured `body.seed` all
        // win, so this is a default, never
        // an override. Unset sends nothing
        // (byte-identical); Experiential
        // Labs never receives it.
        if body.get("seed").is_none() {
            if let Some(value) = self.seed_for(&request.model) {
                body["seed"] = json!(value);
            }
        }
        // Round 318: `supportsPromptCacheKey:
        // false` withholds the key even when
        // `setCacheKey` asked for one; `true`
        // alone does not enable it (`setCacheKey`
        // stays the opt-in, so existing configs
        // send byte-identical requests).
        if self.set_cache_key()
            && compatibility.supports_prompt_cache_key != Some(false)
            && body.get("prompt_cache_key").is_none()
        {
            body["prompt_cache_key"] = Value::String(prompt_cache_key(&self.provider_id, request));
        }
        body
    }

    /// Opt in to transient-failure retries for chat calls (see
    /// [`RetryPolicy`]). `GET /models` is never retried — it is a
    /// picker refresh, and its failure already degrades to the
    /// static list.
    pub fn with_retry_policy(mut self, policy: RetryPolicy) -> Self {
        self.retry_policy = policy;
        self
    }

    pub fn retry_policy(&self) -> RetryPolicy {
        self.retry_policy
    }

    /// Attach configured extra headers (round 226).
    /// Values are resolved here (`{env:NAME}`
    /// substituted from the real environment); a
    /// header that is reserved, malformed, or whose
    /// env reference is unset is dropped rather than
    /// sent wrong — discovery/inspection surfaces
    /// name those problems beforehand.
    pub fn with_headers(mut self, headers: &BTreeMap<String, String>) -> Self {
        self.extra_headers = resolve_headers(headers, &|name| std::env::var(name).ok());
        self
    }

    /// Header names that will be sent (values never
    /// exposed), for tests and listing surfaces.
    pub fn header_names(&self) -> Vec<&str> {
        self.extra_headers
            .iter()
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// Build from a preset; the key is the explicit one if given, else the
    /// preset's environment variable. Configured
    /// headers ride along (round 226).
    pub fn from_preset(preset: &ProviderPreset, explicit_key: Option<&str>) -> Self {
        let mut client = Self::new(
            preset.base_url.clone(),
            resolve_api_key(preset, explicit_key),
        );
        client.provider_id = preset.id.clone();
        client
            .with_headers(&preset.headers)
            .with_timeouts(preset.timeouts)
            .with_set_cache_key(preset.set_cache_key == Some(true))
            .with_body(&preset.body)
            .with_model_request(&preset.model_request)
            .with_variant_request(&preset.variant_request)
            .with_model_wire_ids(&preset.model_wire_ids)
            .with_model_metadata(&preset.model_metadata)
            .with_compatibility(&preset.compatibility)
            .with_cache_ttl(preset.cache_ttl.as_deref())
            .with_reasoning_effort(preset.reasoning_effort.as_deref())
            .with_text_verbosity(preset.text_verbosity.as_deref())
            .with_service_tier(preset.service_tier.as_deref())
            .with_parallel_tool_calls(preset.parallel_tool_calls)
            .with_temperature(preset.temperature)
            .with_top_p(preset.top_p)
            .with_frequency_penalty(preset.frequency_penalty)
            .with_presence_penalty(preset.presence_penalty)
            .with_top_k(preset.top_k)
            .with_min_p(preset.min_p)
            .with_seed(preset.seed)
            .with_max_tokens_default(preset.max_tokens)
            .with_stop_sequences_default(preset.stop_sequences.clone())
            .with_response_format_default(
                preset.response_format.as_deref(),
                preset.response_schema.as_ref(),
            )
            .with_tool_choice_default(
                preset.tool_choice.as_deref(),
                preset.tool_choice_name.as_deref(),
            )
            .with_encoding(preset.encoding.as_deref())
            .with_transport(preset.transport.as_deref())
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn has_api_key(&self) -> bool {
        self.api_key.is_some()
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.request_for(method, path, None, None)
    }

    /// Round 312/313: a request naming one model
    /// (and optionally its selected variant)
    /// carries model then variant headers over
    /// the provider's (case-insensitive
    /// replacement). `GET /models` names neither.
    fn request_for(
        &self,
        method: reqwest::Method,
        path: &str,
        model: Option<&str>,
        variant: Option<&str>,
    ) -> reqwest::RequestBuilder {
        let mut req = self
            .http
            .request(method, format!("{}{path}", self.base_url));
        // Configured headers first; bearer auth after,
        // and reserved names were dropped at resolve
        // time, so config cannot override the key.
        for (name, value) in self.headers_for(model, variant) {
            req = req.header(name.as_str(), value.as_str());
        }
        if let Some(key) = &self.api_key {
            req = req.bearer_auth(key);
        }
        req
    }

    /// Round 309: the binding deadline for one
    /// phase of an attempt started at `started` —
    /// the phase limit (`headerTimeout` before
    /// headers, `chunkTimeout` between body chunks)
    /// against the whole-request `timeout` remaining.
    /// Returns the wait allowed plus the named error
    /// to raise when it expires. No configured limit
    /// in either slot means no deadline here (the
    /// standing connect/read limits still apply).
    fn phase_deadline(
        &self,
        started: Instant,
        phase: &'static str,
    ) -> Option<(Duration, anyhow::Error)> {
        let phase_limit = match phase {
            "headerTimeout" => self.timeouts.header_timeout,
            _ => self.timeouts.chunk_timeout,
        }
        .and_then(ProviderTimeout::duration);
        let total_remaining = self
            .timeouts
            .timeout
            .and_then(ProviderTimeout::duration)
            .map(|total| total.saturating_sub(started.elapsed()));
        let phase_error = |limit: Duration| {
            let what = if phase == "headerTimeout" {
                "waiting for response headers"
            } else {
                "between response chunks"
            };
            anyhow!(
                "provider request timed out: {phase} {}ms exceeded {what}",
                limit.as_millis()
            )
        };
        let total_error = || {
            let total = self
                .timeouts
                .timeout
                .and_then(ProviderTimeout::duration)
                .unwrap_or_default();
            anyhow!(
                "provider request timed out: timeout {}ms exceeded for the whole request",
                total.as_millis()
            )
        };
        match (phase_limit, total_remaining) {
            (Some(phase_limit), Some(remaining)) if remaining <= phase_limit => {
                Some((remaining, total_error()))
            }
            (Some(phase_limit), _) => Some((phase_limit, phase_error(phase_limit))),
            (None, Some(remaining)) => Some((remaining, total_error())),
            (None, None) => None,
        }
    }

    /// Round 309: send one attempt under the
    /// header/total deadlines. `started` is the
    /// attempt clock the body phase keeps using, so
    /// `timeout` bounds send-through-body per
    /// attempt; retry backoff sits outside it.
    async fn send_attempt(
        &self,
        request: reqwest::RequestBuilder,
        started: Instant,
    ) -> Result<reqwest::Response, SendFailure> {
        match self.phase_deadline(started, "headerTimeout") {
            None => request.send().await.map_err(SendFailure::Transport),
            Some((wait, error)) => match tokio::time::timeout(wait, request.send()).await {
                Ok(Ok(resp)) => Ok(resp),
                Ok(Err(err)) => Err(SendFailure::Transport(err)),
                Err(_) => Err(SendFailure::Timeout(error)),
            },
        }
    }

    /// Read a response body with a hard cap (a broken/hostile
    /// endpoint must not OOM us before we can reject it),
    /// under the chunk/total deadlines (round 309).
    async fn read_capped(
        &self,
        resp: reqwest::Response,
        cap: usize,
        started: Instant,
    ) -> anyhow::Result<Vec<u8>> {
        let mut body = Vec::new();
        let mut stream = resp.bytes_stream();
        loop {
            let next = match self.phase_deadline(started, "chunkTimeout") {
                None => stream.next().await,
                Some((wait, error)) => match tokio::time::timeout(wait, stream.next()).await {
                    Ok(next) => next,
                    Err(_) => return Err(error),
                },
            };
            let Some(chunk) = next else { break };
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(err) if err.is_timeout() => {
                    // Backstop read timeout fired: name
                    // the configured chunk limit.
                    return Err(self
                        .phase_deadline(started, "chunkTimeout")
                        .map(|(_, error)| error)
                        .unwrap_or_else(|| {
                            anyhow!(err).context("reading provider response body")
                        }));
                }
                Err(err) => return Err(anyhow!(err).context("reading provider response body")),
            };
            if body.len() + chunk.len() > cap {
                return Err(anyhow!("provider response exceeded {cap} bytes; aborting"));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    async fn error_for_status(
        &self,
        resp: reqwest::Response,
        started: Instant,
    ) -> anyhow::Result<reqwest::Response> {
        self.error_for_status_note(resp, "", started).await
    }

    /// [`Self::error_for_status`] with a suffix on the error (the
    /// spent-retries note), so a failure after retries does not
    /// read like a single attempt. The error body is
    /// read under the same chunk/total deadlines; a
    /// timeout there still reports the HTTP status
    /// first (the body is best-effort context).
    async fn error_for_status_note(
        &self,
        resp: reqwest::Response,
        note: &str,
        started: Instant,
    ) -> anyhow::Result<reqwest::Response> {
        if resp.status().is_success() {
            return Ok(resp);
        }
        let status = resp.status();
        let body = self
            .read_capped(resp, 64 * 1024, started)
            .await
            .unwrap_or_default();
        let body: String = String::from_utf8_lossy(&body).chars().take(500).collect();
        Err(anyhow!("provider returned {status}: {body}{note}"))
    }

    /// Decide whether a failed attempt may be retried, and after
    /// what delay. `attempt` is the retry about to happen
    /// (1-based). `None` = do not retry (budget spent, status not
    /// transient, or `Retry-After` beyond the policy cap).
    fn retry_delay(&self, attempt: usize, retry_after: Option<Duration>) -> Option<Duration> {
        if attempt > self.retry_policy.max_retries {
            return None;
        }
        let delay = self.retry_policy.delay_for(attempt, retry_after)?;
        // Jitter only the backoff form; a Retry-After is exact.
        Some(if retry_after.is_some() {
            delay
        } else {
            delay + backoff_jitter(delay)
        })
    }

    /// Non-streaming chat completion. Transient failures are
    /// retried per the client's [`RetryPolicy`] (default: never);
    /// there is no event sink here, so retries are silent in this
    /// form — the streaming form emits [`StreamEvent::Retrying`].
    pub async fn chat(&self, request: &ChatRequest) -> anyhow::Result<Message> {
        self.chat_with_usage(request)
            .await
            .map(|(message, _)| message)
    }

    /// Round 272: [`OpenAiClient::chat`] plus the
    /// provider-reported usage, so plain job calls
    /// (title/compaction/summary) record what they
    /// spent exactly like streamed turn steps do.
    pub async fn chat_with_usage(
        &self,
        request: &ChatRequest,
    ) -> anyhow::Result<(Message, Option<Usage>)> {
        let mut request = request.clone();
        request.stream = false;
        self.check_model_capabilities(&request)?;
        let body = self.body_for(&request);
        let (wire_body, content_encoding) = self.encoded_body(&request, &body);
        let mut retries = 0usize;
        // Round 309: each attempt carries its own
        // clock for the header/total/chunk deadlines.
        let (resp, started) = loop {
            let started = Instant::now();
            match self
                .send_attempt(
                    self.request_for(
                        reqwest::Method::POST,
                        "/chat/completions",
                        Some(&request.model),
                        request.variant.as_deref(),
                    )
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .headers(content_encoding_headers(content_encoding))
                    .body(wire_body.clone()),
                    started,
                )
                .await
            {
                Ok(resp) if retryable_status(resp.status()) => {
                    match self.retry_delay(retries + 1, retry_after_header(&resp)) {
                        Some(delay) => {
                            retries += 1;
                            tokio::time::sleep(delay).await;
                        }
                        None => {
                            break (
                                self.error_for_status_note(resp, &retries_note(retries), started)
                                    .await?,
                                started,
                            )
                        }
                    }
                }
                Ok(resp) => {
                    break (
                        self.error_for_status_note(resp, &retries_note(retries), started)
                            .await?,
                        started,
                    )
                }
                // Round 309: a header/total timeout
                // before headers retries like a connect
                // failure — no output exists yet. A
                // body-phase timeout never retries.
                Err(failure)
                    if matches!(failure, SendFailure::Timeout(_))
                        || matches!(&failure, SendFailure::Transport(err) if err.is_connect()) =>
                {
                    match self.retry_delay(retries + 1, None) {
                        Some(delay) => {
                            retries += 1;
                            tokio::time::sleep(delay).await;
                        }
                        None => return Err(failure.into_chat_error(false, retries)),
                    }
                }
                Err(failure) => return Err(failure.into_chat_error(false, retries)),
            }
        };
        let bytes = self.read_capped(resp, MAX_RESPONSE_BYTES, started).await?;
        let body: Value = serde_json::from_slice(&bytes).context("invalid chat response JSON")?;
        parse_chat_response_with_reasoning_field(
            &body,
            self.compatibility_for(&request.model)
                .reasoning_field
                .as_deref(),
        )
    }

    /// Streaming chat completion (callback form). `on_event` is called
    /// for each [`StreamEvent`] as it arrives — text/reasoning deltas,
    /// tool-call deltas, usage, and exactly one terminal
    /// [`StreamEvent::Done`] or [`StreamEvent::Error`] (including for
    /// HTTP/transport failures, so in-band consumers never hang waiting
    /// for a terminal event). The accumulated final message, with
    /// fully-assembled tool calls, is returned; on error the same
    /// failure is also returned as `Err(..)`.
    pub async fn chat_stream<F: FnMut(StreamEvent)>(
        &self,
        request: &ChatRequest,
        mut on_event: F,
    ) -> anyhow::Result<Message> {
        let (terminal_emitted, result) = self.chat_stream_inner(request, &mut on_event).await;
        if let Err(err) = &result {
            // The parser already emitted Error for in-stream provider
            // errors; everything else (connect, HTTP status, mid-stream
            // transport) gets its terminal Error event here.
            if !terminal_emitted {
                on_event(StreamEvent::Error(err.to_string()));
            }
        }
        result
    }

    async fn chat_stream_inner<F: FnMut(StreamEvent)>(
        &self,
        request: &ChatRequest,
        on_event: &mut F,
    ) -> (bool, anyhow::Result<Message>) {
        // Returns whether a terminal event was already emitted.
        macro_rules! bail {
            ($e:expr) => {
                return (false, Err($e))
            };
        }
        let mut request = request.clone();
        request.stream = true;
        if let Err(err) = self.check_model_capabilities(&request) {
            return (false, Err(err));
        }
        let body = self.body_for(&request);
        let (wire_body, content_encoding) = self.encoded_body(&request, &body);
        // Retry loop, strictly before the stream starts: once a
        // success status arrives and bytes flow to the parser,
        // nothing here retries — partial output already reached
        // the consumer. Each retry is announced in-band first, so
        // a rate-limit wait never looks like a hang.
        let mut retries = 0usize;
        // Round 309: per-attempt clock, as in the
        // non-streaming form.
        let (resp, started) = loop {
            let started = Instant::now();
            match self
                .send_attempt(
                    self.request_for(
                        reqwest::Method::POST,
                        "/chat/completions",
                        Some(&request.model),
                        request.variant.as_deref(),
                    )
                    .header(reqwest::header::ACCEPT, "text/event-stream")
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .headers(content_encoding_headers(content_encoding))
                    .body(wire_body.clone()),
                    started,
                )
                .await
            {
                Ok(resp) if retryable_status(resp.status()) => {
                    let status = resp.status();
                    match self.retry_delay(retries + 1, retry_after_header(&resp)) {
                        Some(delay) => {
                            retries += 1;
                            on_event(StreamEvent::Retrying {
                                attempt: retries,
                                max_retries: self.retry_policy.max_retries,
                                delay_ms: delay.as_millis() as u64,
                                reason: format!("provider returned {status}"),
                            });
                            tokio::time::sleep(delay).await;
                        }
                        None => {
                            match self
                                .error_for_status_note(resp, &retries_note(retries), started)
                                .await
                            {
                                Ok(resp) => break (resp, started),
                                Err(e) => bail!(e),
                            }
                        }
                    }
                }
                Ok(resp) => match self
                    .error_for_status_note(resp, &retries_note(retries), started)
                    .await
                {
                    Ok(resp) => break (resp, started),
                    Err(e) => bail!(e),
                },
                // Round 309: header/total timeout
                // before the stream starts retries like
                // a connect failure; once chunks flow
                // nothing retries (partial output).
                Err(failure)
                    if matches!(failure, SendFailure::Timeout(_))
                        || matches!(&failure, SendFailure::Transport(err) if err.is_connect()) =>
                {
                    match self.retry_delay(retries + 1, None) {
                        Some(delay) => {
                            retries += 1;
                            on_event(StreamEvent::Retrying {
                                attempt: retries,
                                max_retries: self.retry_policy.max_retries,
                                delay_ms: delay.as_millis() as u64,
                                // No URL in the reason: a custom base
                                // URL is the user's, and the event
                                // travels to logs/scripts.
                                reason: if matches!(failure, SendFailure::Timeout(_)) {
                                    "provider request timed out waiting for response headers"
                                        .to_string()
                                } else {
                                    "connection to provider failed".to_string()
                                },
                            });
                            tokio::time::sleep(delay).await;
                        }
                        None => bail!(failure.into_chat_error(true, retries)),
                    }
                }
                Err(failure) => bail!(failure.into_chat_error(true, retries)),
            }
        };
        let stream_compatibility = self.compatibility_for(&request.model);
        let mut parser = SseStreamParser::new()
            .with_reasoning_field(stream_compatibility.reasoning_field.as_deref())
            .with_require_finish_reason(stream_compatibility.require_finish_reason == Some(true));
        let mut stream = resp.bytes_stream();
        loop {
            // Round 309: chunk/total deadline on
            // every gap; expiry is a named terminal
            // error, never a silent end of stream.
            let next = match self.phase_deadline(started, "chunkTimeout") {
                None => stream.next().await,
                Some((wait, error)) => match tokio::time::timeout(wait, stream.next()).await {
                    Ok(next) => next,
                    Err(_) => bail!(error),
                },
            };
            let Some(chunk) = next else { break };
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(err) if err.is_timeout() => bail!(self
                    .phase_deadline(started, "chunkTimeout")
                    .map(|(_, error)| error)
                    .unwrap_or_else(|| anyhow!(err).context("error reading stream"))),
                Err(err) => bail!(anyhow!(err).context("error reading stream")),
            };
            // feed_bytes only errors in-band (StreamEvent::Error); the
            // Result is for API symmetry and is always Ok today.
            for event in parser.feed_bytes(&chunk).unwrap_or_default() {
                on_event(event);
            }
            if parser.is_terminal() {
                break;
            }
        }
        let (events, result) = parser.finish_with_events();
        for event in events {
            on_event(event);
        }
        // finish_with_events always emits exactly one terminal event.
        (true, result)
    }

    /// Streaming chat completion (channel form), for UIs that consume
    /// events asynchronously (e.g. a Tauri command forwarding each event
    /// to the webview). Events are dropped if the receiver is gone; the
    /// final message / error is still returned to the caller, who should
    /// typically `tokio::spawn` this and join on the handle.
    pub async fn chat_stream_channel(
        &self,
        request: &ChatRequest,
        events: tokio::sync::mpsc::UnboundedSender<StreamEvent>,
    ) -> anyhow::Result<Message> {
        self.chat_stream(request, |event| {
            let _ = events.send(event);
        })
        .await
    }

    /// `GET /models` — live model list for the picker.
    pub async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>> {
        // Round 309: provider-wide timeouts bound
        // the picker refresh too (never retried).
        let started = Instant::now();
        let resp = self
            .send_attempt(self.request(reqwest::Method::GET, "/models"), started)
            .await
            .map_err(|failure| match failure {
                SendFailure::Timeout(err) => {
                    anyhow!("{err} (list models request failed)")
                }
                SendFailure::Transport(err) => anyhow!(err).context("list models request failed"),
            })?;
        let resp = self.error_for_status(resp, started).await?;
        let bytes = self.read_capped(resp, MAX_RESPONSE_BYTES, started).await?;
        let body: Value = serde_json::from_slice(&bytes).context("invalid models response JSON")?;
        let mut models = parse_models_response(&body, &self.provider_id);
        // Round 315: configured metadata overrides
        // discovered values field-for-field, so the
        // picker/pricing read the user's declared
        // name/limits/prices, not the endpoint's.
        for info in &mut models {
            if let Some(metadata) = self.model_metadata_for(&info.id).cloned() {
                metadata.apply_to(info);
            }
        }
        // Round 327: live discovery does not
        // resurrect a declared non-chat model
        // into the picker.
        models.retain(|info| {
            self.model_metadata_for(&info.id)
                .is_none_or(|metadata| metadata.is_chat_type())
        });
        // Round 328: live discovery groups by the
        // configured family too.
        Ok(group_models_by_family(models))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_timeout_parse_serde_and_problem() {
        // Round 309: number-or-false only, bounds
        // named, invalid shapes never echo a value.
        assert_eq!(
            parse_provider_timeout(&json!(600000)),
            Some(ProviderTimeout::Ms(600000))
        );
        assert_eq!(
            parse_provider_timeout(&json!(false)),
            Some(ProviderTimeout::Disabled)
        );
        for bad in [
            json!(true),
            json!(0),
            json!(99),
            json!(86_400_001),
            json!("600000"),
            json!(1.5),
            json!(-5),
        ] {
            assert_eq!(parse_provider_timeout(&bad), None, "{bad}");
        }
        let timeouts = ProviderTimeouts {
            timeout: Some(ProviderTimeout::Ms(600000)),
            header_timeout: Some(ProviderTimeout::Disabled),
            chunk_timeout: Some(ProviderTimeout::Ms(60000)),
        };
        assert_eq!(
            serde_json::to_value(timeouts).unwrap(),
            json!({"timeout": 600000, "headerTimeout": false, "chunkTimeout": 60000})
        );
        let back: ProviderTimeouts = serde_json::from_value(
            json!({"timeout": 600000, "headerTimeout": false, "chunkTimeout": 60000}),
        )
        .unwrap();
        assert_eq!(back, timeouts);
        assert_eq!(
            timeouts.label(),
            "timeout 600000ms, headerTimeout off, chunkTimeout 60000ms"
        );
        assert!(timeouts.problem().is_none());
        // Hand-edited out-of-range: named by field,
        // resolves to no limit, never honoured.
        let bad = ProviderTimeouts {
            timeout: Some(ProviderTimeout::Ms(5)),
            ..Default::default()
        };
        assert!(bad.problem().unwrap().contains("timeouts.timeout"));
        assert_eq!(ProviderTimeout::Ms(5).duration(), None);
        // `true` fails deserialization by shape.
        assert!(serde_json::from_value::<ProviderTimeouts>(json!({"timeout": true})).is_err());
    }

    #[test]
    fn set_cache_key_sends_stable_prompt_cache_key() {
        // Round 310: off/absent sends no field
        // (byte-identical body); on sends a stable
        // derived key — same conversation head and
        // model, same key across turns; a different
        // first prompt or model differs; the value
        // is capped and never contains prompt text;
        // Experiential Labs never receives it.
        let turn = |extra: &str| {
            ChatRequest::new(
                "m",
                vec![
                    Message::system("sys"),
                    Message::user("first prompt"),
                    Message::assistant(extra),
                    Message::user("follow-up"),
                ],
            )
        };
        let off = OpenAiClient::new("https://llm.example/v1", None);
        assert_eq!(off.body_for(&turn("a")), turn("a").to_json());
        assert!(off.body_for(&turn("a")).get("prompt_cache_key").is_none());

        let on = OpenAiClient::new("https://llm.example/v1", None).with_set_cache_key(true);
        let key_a = on.body_for(&turn("a"))["prompt_cache_key"]
            .as_str()
            .unwrap()
            .to_string();
        let key_b = on.body_for(&turn("different later history"))["prompt_cache_key"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(key_a, key_b, "later history must not change the key");
        assert!(key_a.starts_with("boc-") && key_a.len() <= 64, "{key_a}");
        assert!(!key_a.contains("first"), "{key_a}");
        let other = ChatRequest::new(
            "m",
            vec![Message::system("sys"), Message::user("another prompt")],
        );
        assert_ne!(
            on.body_for(&other)["prompt_cache_key"].as_str().unwrap(),
            key_a
        );
        let other_model = ChatRequest::new(
            "m2",
            vec![Message::system("sys"), Message::user("first prompt")],
        );
        assert_ne!(
            on.body_for(&other_model)["prompt_cache_key"]
                .as_str()
                .unwrap(),
            key_a
        );
        // Debug shows the boolean, never the key.
        assert!(format!("{on:?}").contains("set_cache_key: true"));
        assert!(!format!("{on:?}").contains(&key_a));

        // Experiential Labs guard, preset-carried.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.set_cache_key = Some(true);
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(!guarded.set_cache_key());
        assert!(guarded
            .body_for(&turn("a"))
            .get("prompt_cache_key")
            .is_none());
        // A configured true on another preset rides
        // through from_preset.
        let mut preset = preset_by_id("openrouter").unwrap();
        preset.set_cache_key = Some(true);
        assert!(OpenAiClient::from_preset(&preset, Some("key")).set_cache_key());
    }

    #[test]
    fn provider_body_merges_under_turn_and_refuses_reserved() {
        // Round 311: configured `body` fields merge
        // into chat/stream bodies under the turn's
        // own fields; reserved keys never reach the
        // wire even hand-edited; `{env:NAME}` values
        // resolve and unset drops the field; values
        // never appear in Debug; Experiential Labs
        // receives nothing.
        let mut body = BTreeMap::new();
        body.insert(
            "provider".to_string(),
            json!({"order": ["acme"], "allow_fallbacks": false}),
        );
        body.insert("temperature".to_string(), json!(0.1));
        body.insert("model".to_string(), json!("sekrit-model"));
        body.insert("parallel_tool_calls".to_string(), json!(true));
        body.insert("prompt_cache_key".to_string(), json!("sekrit-cache"));
        body.insert("messages".to_string(), json!([]));
        let (kept, refused, unusable) = sanitize_provider_body(&body);
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["provider", "temperature"]);
        assert_eq!(
            refused,
            [
                "messages",
                "model",
                "parallel_tool_calls",
                "prompt_cache_key"
            ]
        );
        assert_eq!(unusable, 0);

        let mut request = ChatRequest::new("m", vec![Message::user("hi")]);
        request.temperature = Some(0.7);
        let client = OpenAiClient::new("https://llm.example/v1", None).with_body(&body);
        let wire = client.body_for(&request);
        assert_eq!(wire["provider"]["order"][0], "acme");
        // The turn's own sampling wins over config.
        assert_eq!(wire["temperature"], json!(0.7));
        assert_eq!(wire["model"], "m");
        assert!(wire.get("parallel_tool_calls").is_none());
        assert!(wire.get("prompt_cache_key").is_none());
        assert_eq!(client.body_keys(), ["provider", "temperature"]);
        let debug = format!("{client:?}");
        assert!(debug.contains("provider"), "{debug}");
        assert!(!debug.contains("sekrit"), "{debug}");
        assert!(!debug.contains("allow_fallbacks"), "{debug}");

        // Env references resolve nested; unset drops.
        let mut env_body = BTreeMap::new();
        env_body.insert("routing".to_string(), json!({"tag": "{env:BOC311_TAG}"}));
        env_body.insert("gone".to_string(), json!("{env:BOC311_MISSING}"));
        let resolved = resolve_provider_body(&env_body, &|name| {
            (name == "BOC311_TAG").then(|| "team-a".to_string())
        });
        assert_eq!(resolved["routing"]["tag"], "team-a");
        assert!(!resolved.contains_key("gone"));

        // Oversized/deep fields refuse by name.
        let mut big = BTreeMap::new();
        big.insert("blob".to_string(), json!("x".repeat(MAX_BODY_BYTES)));
        let (kept, refused, _) = sanitize_provider_body(&big);
        assert!(kept.is_empty() && refused == ["blob"]);

        // Experiential Labs guard, preset-carried.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.body = body;
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.body_keys().is_empty());
        let wire = guarded.body_for(&request);
        assert!(wire.get("provider").is_none());
        assert!(!format!("{preset:?}").contains("sekrit"));
    }

    #[test]
    fn model_body_headers_apply_after_provider() {
        // Round 312: per-model body deep-merges
        // over provider body (nested objects merge,
        // scalars replace), under the turn; model
        // headers replace same-name provider
        // headers case-insensitively; other models
        // and Experiential Labs body are untouched;
        // reserved fields never reach the wire.
        let mut provider_body = BTreeMap::new();
        provider_body.insert(
            "provider".to_string(),
            json!({"order": ["acme"], "allow_fallbacks": false}),
        );
        provider_body.insert("temperature".to_string(), json!(0.1));
        let mut model_request = BTreeMap::new();
        model_request.insert(
            "m1".to_string(),
            ModelRequestConfig {
                headers: [
                    ("x-team".to_string(), "model-team".to_string()),
                    ("X-Route".to_string(), "sekrit-route".to_string()),
                    ("Authorization".to_string(), "sekrit-auth".to_string()),
                ]
                .into_iter()
                .collect(),
                body: [
                    (
                        "provider".to_string(),
                        json!({"order": ["beta"], "sort": "price"}),
                    ),
                    ("metadata".to_string(), json!({"team": "a"})),
                    ("model".to_string(), json!("sekrit-model")),
                    ("parallel_tool_calls".to_string(), json!(true)),
                ]
                .into_iter()
                .collect(),
                cache_ttl: None,
                encoding: None,
                service_tier: None,
            },
        );
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_headers(
                &[
                    ("X-Team".to_string(), "provider-team".to_string()),
                    ("X-Keep".to_string(), "keep".to_string()),
                ]
                .into_iter()
                .collect(),
            )
            .with_body(&provider_body)
            .with_model_request(&model_request);
        let mut request = ChatRequest::new("m1", vec![Message::user("hi")]);
        request.temperature = Some(0.7);
        let wire = client.body_for(&request);
        assert_eq!(wire["provider"]["order"][0], "beta");
        assert_eq!(wire["provider"]["allow_fallbacks"], false);
        assert_eq!(wire["provider"]["sort"], "price");
        assert_eq!(wire["metadata"]["team"], "a");
        assert_eq!(wire["temperature"], json!(0.7));
        assert_eq!(wire["model"], "m1");
        assert!(wire.get("parallel_tool_calls").is_none());
        assert_eq!(client.model_body_keys("m1"), ["metadata", "provider"]);
        assert!(client.model_body_keys("other").is_empty());
        // Model header replaced provider X-Team
        // (one entry, model spelling), X-Keep kept,
        // reserved Authorization dropped.
        assert_eq!(
            client.header_names_for("m1"),
            ["X-Keep", "X-Route", "x-team"]
        );
        assert_eq!(client.header_names_for("other"), ["X-Keep", "X-Team"]);
        let labels = model_request_labels(&model_request);
        assert_eq!(
            labels,
            ["m1 body metadata, provider; headers X-Route, x-team"]
        );
        assert!(!format!("{model_request:?}").contains("sekrit"));
        // Experiential Labs: model body never sent.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.model_request = model_request;
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.model_body_keys("m1").is_empty());
        let wire = guarded.body_for(&request);
        assert!(wire.get("provider").is_none());
        assert!(wire.get("metadata").is_none());
    }

    #[test]
    fn variant_body_headers_apply_after_model() {
        // Round 313: per-variant body deep-merges
        // over provider then model body, under the
        // turn; variant headers replace same-name
        // provider/model headers case-insensitively;
        // only the exact model + selected variant
        // applies; Experiential Labs body is never
        // sent while headers ride; reserved fields
        // and unset env references drop.
        let provider_body: BTreeMap<String, Value> = [(
            "provider".to_string(),
            json!({"order": ["acme"], "allow_fallbacks": false}),
        )]
        .into_iter()
        .collect();
        let model_request: BTreeMap<String, ModelRequestConfig> = [(
            "m1".to_string(),
            ModelRequestConfig {
                headers: [("X-Team".to_string(), "model-team".to_string())]
                    .into_iter()
                    .collect(),
                body: [
                    ("provider".to_string(), json!({"order": ["beta"]})),
                    ("metadata".to_string(), json!({"team": "a", "tier": "base"})),
                ]
                .into_iter()
                .collect(),
                cache_ttl: None,
                encoding: None,
                service_tier: None,
            },
        )]
        .into_iter()
        .collect();
        let variant_request: BTreeMap<String, BTreeMap<String, ModelRequestConfig>> = [(
            "m1".to_string(),
            [(
                "deep".to_string(),
                ModelRequestConfig {
                    headers: [
                        ("x-team".to_string(), "variant-team".to_string()),
                        ("X-Deep".to_string(), "{env:BOC313_MISSING}".to_string()),
                        ("Authorization".to_string(), "sekrit-auth".to_string()),
                    ]
                    .into_iter()
                    .collect(),
                    body: [
                        ("metadata".to_string(), json!({"tier": "deep"})),
                        ("store".to_string(), json!(false)),
                        ("model".to_string(), json!("sekrit-model")),
                        ("parallel_tool_calls".to_string(), json!(true)),
                        ("gone".to_string(), json!("{env:BOC313_MISSING}")),
                    ]
                    .into_iter()
                    .collect(),
                    cache_ttl: None,
                    encoding: None,
                    service_tier: None,
                },
            )]
            .into_iter()
            .collect(),
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_headers(
                &[("X-Team".to_string(), "provider-team".to_string())]
                    .into_iter()
                    .collect(),
            )
            .with_body(&provider_body)
            .with_model_request(&model_request)
            .with_variant_request(&variant_request);
        let request =
            ChatRequest::new("m1", vec![Message::user("hi")]).variant(Some("deep".to_string()));
        let wire = client.body_for(&request);
        assert_eq!(wire["provider"]["order"][0], "beta");
        assert_eq!(wire["provider"]["allow_fallbacks"], false);
        assert_eq!(wire["metadata"]["team"], "a");
        assert_eq!(wire["metadata"]["tier"], "deep");
        assert_eq!(wire["store"], false);
        assert_eq!(wire["model"], "m1");
        assert!(wire.get("parallel_tool_calls").is_none());
        assert!(wire.get("gone").is_none(), "unset env drops the field");
        assert!(wire.get("variant").is_none(), "identity never sent");
        assert_eq!(
            client.variant_body_keys("m1", "deep"),
            ["metadata", "store"]
        );
        assert!(client.variant_body_keys("m1", "fast").is_empty());
        assert!(client.variant_body_keys("other", "deep").is_empty());
        // Variant header replaced model/provider
        // X-Team; unset-env and reserved dropped.
        assert_eq!(client.header_names_for_variant("m1", "deep"), ["x-team"]);
        assert_eq!(client.header_names_for("m1"), ["X-Team"]);
        // No variant selected, or another model:
        // variant fields contribute nothing.
        let plain = ChatRequest::new("m1", vec![Message::user("hi")]);
        assert!(client.body_for(&plain).get("store").is_none());
        let other =
            ChatRequest::new("other", vec![Message::user("hi")]).variant(Some("deep".to_string()));
        assert!(client.body_for(&other).get("store").is_none());
        let labels = variant_request_labels(&variant_request);
        assert_eq!(
            labels,
            ["m1#deep body gone, metadata, store; headers X-Deep, x-team"]
        );
        assert!(!format!("{variant_request:?}").contains("sekrit"));
        // Experiential Labs: variant body never
        // sent, headers ride like provider/model.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.variant_request = variant_request;
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.variant_body_keys("m1", "deep").is_empty());
        assert!(guarded.body_for(&request).get("store").is_none());
        assert_eq!(guarded.header_names_for_variant("m1", "deep"), ["x-team"]);
        assert!(!format!("{preset:?}").contains("sekrit"));
    }

    #[test]
    fn model_wire_id_applies_once_exact_and_never_experiential() {
        // Round 314: `models.<id>.modelID` — the
        // selectable alias sends its wire id, exact
        // match only, one step (never chained),
        // unusable pairs drop, and Experiential Labs
        // identity cannot be remapped.
        let wire_ids: BTreeMap<String, String> = [
            ("coding-default".to_string(), "gpt-6.1-sol".to_string()),
            ("chain-a".to_string(), "chain-b".to_string()),
            ("chain-b".to_string(), "wire-c".to_string()),
            ("same".to_string(), "same".to_string()),
            ("bad alias".to_string(), "wire".to_string()),
            ("env-ref".to_string(), "{env:SEKRET}".to_string()),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            model_wire_labels(&wire_ids),
            [
                "chain-a -> chain-b",
                "chain-b -> wire-c",
                "coding-default -> gpt-6.1-sol"
            ]
        );
        let client =
            OpenAiClient::new("https://llm.example/v1", None).with_model_wire_ids(&wire_ids);
        let request = ChatRequest::new("coding-default", vec![Message::user("hi")]);
        assert_eq!(client.body_for(&request)["model"], "gpt-6.1-sol");
        assert_eq!(client.wire_model_for("coding-default"), "gpt-6.1-sol");
        // One step: chain-a sends chain-b as written.
        let chained = ChatRequest::new("chain-a", vec![Message::user("hi")]);
        assert_eq!(client.body_for(&chained)["model"], "chain-b");
        // Exact only: another model is untouched.
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        assert_eq!(client.body_for(&other)["model"], "other");
        // Experiential Labs: never remapped.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.model_wire_ids = wire_ids;
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert_eq!(guarded.body_for(&request)["model"], "coding-default");
        assert_eq!(guarded.wire_model_for("coding-default"), "coding-default");
        // Resolve: an alias on a built-in preset is
        // selectable beside the static list, with
        // unknown context/pricing (never guessed).
        let mut config = crate::config::AppConfig::default();
        config.providers.push(crate::config::ProviderConfig {
            id: "openrouter".to_string(),
            models: vec!["coding-default".to_string()],
            model_wire_ids: [("coding-default".to_string(), "vendor/model-x".to_string())]
                .into_iter()
                .collect(),
            ..Default::default()
        });
        let resolved = resolve_provider(&config, "openrouter").unwrap();
        let alias = resolved
            .preset
            .models
            .iter()
            .find(|model| model.id == "coding-default")
            .expect("alias selectable");
        assert_eq!(alias.context, None);
        assert_eq!(alias.input_price_per_million, None);
        assert_eq!(
            resolved.preset.model_wire_ids["coding-default"],
            "vendor/model-x"
        );
    }

    #[test]
    fn model_metadata_parses_applies_and_guards() {
        // Round 315: name/limit/cost/capabilities
        // parse (v1 flat + v2 nested cost), apply
        // onto the catalog entry, guard the wire,
        // and never touch Experiential Labs.
        let definition = json!({
            "name": "Acme One",
            "limit": {"context": 200000, "input": 180000, "output": 32000},
            "cost": {"input": 2, "output": 10, "cache_read": 0.2, "cache_write": 2.5,
                     "text": {"input": {"price": 99}}},
            "capabilities": {"tools": false, "temperature": {"supported": false},
                             "input": ["text"], "output": ["text"], "freeform": ["lark"]},
            "family": "acme"
        });
        let mut warnings = Vec::new();
        let metadata = parse_model_metadata(&definition, "user", "acme", "acme-1", &mut warnings);
        assert_eq!(metadata.name.as_deref(), Some("Acme One"));
        assert_eq!(metadata.context_limit, Some(200000));
        assert_eq!(metadata.input_limit, Some(180000));
        assert_eq!(metadata.output_limit, Some(32000));
        // Flat cost wins over the nested spelling.
        assert_eq!(metadata.input_price_per_million, Some(2.0));
        assert_eq!(metadata.cache_read_price_per_million, Some(0.2));
        assert_eq!(metadata.tools_supported, Some(false));
        assert_eq!(metadata.temperature_supported, Some(false));
        let joined = warnings.join(" ");
        assert!(
            joined.contains("capabilities.freeform is not applied"),
            "{joined}"
        );
        assert_eq!(metadata.family.as_deref(), Some("acme"));
        assert_eq!(
            metadata.label("acme-1").unwrap(),
            "acme-1 (Acme One); family acme; context 200000, input 180000, output 32000; \
             cost in $2/M, out $10/M, cache-read $0.2/M, cache-write $2.5/M; \
             tools no, temperature no, input text, output text"
        );
        // Junk warns by field, value never echoed.
        let mut warnings = Vec::new();
        let junk = parse_model_metadata(
            &json!({"limit": {"context": "sekrit"}, "cost": {"input": -1},
                    "capabilities": {"input": ["hologram"]}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert!(junk.is_empty());
        let joined = warnings.join(" ");
        assert!(joined.contains("limit.context"), "{joined}");
        assert!(!joined.contains("sekrit"), "{joined}");
        // Resolve: metadata lands on a config-only
        // model and makes a metadata-only model on a
        // built-in preset selectable.
        let mut config = crate::config::AppConfig::default();
        config.providers.push(crate::config::ProviderConfig {
            id: "acme".to_string(),
            base_url: Some("https://llm.example/v1".to_string()),
            models: vec!["acme-1".to_string()],
            model_metadata: [("acme-1".to_string(), metadata.clone())]
                .into_iter()
                .collect(),
            ..Default::default()
        });
        let resolved = resolve_provider(&config, "acme").unwrap();
        let info = &resolved.preset.models[0];
        assert_eq!(info.name, "Acme One");
        assert_eq!(info.context, Some(200000));
        assert_eq!(info.effective_context(), Some(180000));
        assert_eq!(info.max_output_tokens, Some(32000));
        assert_eq!(info.input_price_per_million, Some(2.0));
        assert!(!info.free);
        // Client guards: tools/temperature withheld,
        // max_tokens capped, image refused pre-send.
        let client = OpenAiClient::from_preset(&resolved.preset, Some("key"));
        let request = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .tools(vec![
                json!({"type": "function", "function": {"name": "read"}}),
            ])
            .temperature(0.7)
            .max_tokens(64000);
        let wire = client.body_for(&request);
        assert!(wire.get("tools").is_none());
        assert!(wire.get("temperature").is_none());
        assert_eq!(wire["max_tokens"], 32000);
        let image = ChatRequest::new(
            "acme-1",
            vec![Message::user_with_images(
                "look",
                vec![crate::types::ImageAttachment {
                    media_type: "image/png".to_string(),
                    data_base64: "aGk=".to_string(),
                    name: None,
                }],
            )],
        );
        let err = client.check_model_capabilities(&image).unwrap_err();
        assert!(err.to_string().contains("without image"), "{err}");
        assert!(!err.to_string().contains("aGk="), "{err}");
        // Another model is untouched; Experiential
        // Labs metadata never applies.
        let other = ChatRequest::new("other", vec![Message::user("hi")]).temperature(0.7);
        assert_eq!(client.body_for(&other)["temperature"], 0.7);
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.model_metadata = [("acme-1".to_string(), metadata)].into_iter().collect();
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.model_metadata_for("acme-1").is_none());
        assert_eq!(guarded.body_for(&request)["temperature"], 0.7);
    }

    #[test]
    fn model_family_type_release_date_apply() {
        // Round 327: family/type/releaseDate parse,
        // label, overlay and native round-trip; a
        // declared non-chat type leaves chat
        // selection and refuses a chat request
        // pre-send; junk warns un-echoed and
        // guesses nothing; Experiential untouched.
        let mut warnings = Vec::new();
        let embed = parse_model_metadata(
            &json!({"family": "acme", "type": "embedding",
                    "releaseDate": "2026-02-29"}),
            "user",
            "acme",
            "acme-embed",
            &mut warnings,
        );
        // 2026 is not a leap year: the date warns
        // and drops, family/type still apply.
        assert_eq!(embed.family.as_deref(), Some("acme"));
        assert_eq!(embed.model_type.as_deref(), Some("embedding"));
        assert!(embed.release_date.is_none());
        assert!(!embed.is_chat_type());
        assert_eq!(
            embed.label("acme-embed").unwrap(),
            "acme-embed family acme; type embedding (not offered for chat)"
        );
        assert!(warnings.join(" ").contains("releaseDate is not a usable"));
        let mut warnings = Vec::new();
        let chat = parse_model_metadata(
            &json!({"family": "acme", "type": "chat",
                    "releaseDate": "2024-02-29"}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(chat.is_chat_type());
        assert_eq!(
            chat.label("acme-1").unwrap(),
            "acme-1 family acme; type chat; releaseDate 2024-02-29"
        );
        // YYYY-MM form and overlay: a higher layer
        // retyping embedding -> chat replaces the
        // field; omission keeps it.
        let mut merged = embed.clone();
        merged.overlay(&ModelMetadata::default());
        assert_eq!(merged.model_type.as_deref(), Some("embedding"));
        merged.overlay(&chat);
        assert_eq!(merged.model_type.as_deref(), Some("chat"));
        assert_eq!(merged.release_date.as_deref(), Some("2024-02-29"));
        let month = parse_model_metadata(
            &json!({"releaseDate": "2026-01"}),
            "user",
            "acme",
            "acme-1",
            &mut Vec::new(),
        );
        assert_eq!(month.release_date.as_deref(), Some("2026-01"));
        // Junk: capitalised/unknown type, bad
        // family/date warn by field, value never
        // echoed, nothing guessed.
        let mut warnings = Vec::new();
        let junk = parse_model_metadata(
            &json!({"family": " sekrit ", "type": "Embedding",
                    "releaseDate": "sekrit"}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        // Family trims like the display name; the
        // rest drops.
        assert_eq!(junk.family.as_deref(), Some("sekrit"));
        assert!(junk.model_type.is_none() && junk.release_date.is_none());
        assert!(junk.is_chat_type(), "unusable type guesses neither way");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("type is not a usable model type"),
            "{joined}"
        );
        assert!(joined.contains("releaseDate is not a usable"), "{joined}");
        // Native round-trip.
        let back: ModelMetadata =
            serde_json::from_str(&serde_json::to_string(&embed).unwrap()).unwrap();
        assert!(back == embed);
        // Selection + pre-send refusal end to end.
        let mut config = crate::config::AppConfig::default();
        config.providers.push(crate::config::ProviderConfig {
            id: "acme".to_string(),
            base_url: Some("https://llm.example/v1".to_string()),
            models: vec!["acme-1".to_string(), "acme-embed".to_string()],
            model_metadata: [
                ("acme-1".to_string(), chat),
                ("acme-embed".to_string(), embed),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        });
        let resolved = resolve_provider(&config, "acme").unwrap();
        let ids: Vec<&str> = resolved
            .preset
            .models
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(ids, ["acme-1"], "non-chat leaves chat selection");
        // Its metadata label still names it.
        assert!(model_metadata_labels(&resolved.preset.model_metadata)
            .iter()
            .any(|l| l.contains("type embedding (not offered for chat)")));
        let client = OpenAiClient::from_preset(&resolved.preset, Some("key"));
        let err = client
            .check_model_capabilities(&ChatRequest::new("acme-embed", vec![Message::user("hi")]))
            .unwrap_err();
        assert!(err.to_string().contains("declared type embedding"), "{err}");
        assert!(err.to_string().contains("nothing was sent"), "{err}");
        assert!(client
            .check_model_capabilities(&ChatRequest::new("acme-1", vec![Message::user("hi")],))
            .is_ok());
        // Experiential Labs: metadata never applies,
        // exact free identity stays selectable.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.model_metadata = [(
            "deepseek-v4.1-flash-1214-uncensored:free".to_string(),
            ModelMetadata {
                model_type: Some("embedding".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded
            .check_model_capabilities(&ChatRequest::new(
                "deepseek-v4.1-flash-1214-uncensored:free",
                vec![Message::user("hi")],
            ))
            .is_ok());
    }

    #[test]
    fn model_family_groups_related_models() {
        // Round 328: declared family groups related
        // models in the listing (first-appearance
        // group order, original order inside, no
        // release-date sort); undeclared models keep
        // their place; Experiential Labs is never
        // grouped or retyped by metadata.
        let meta = |family: Option<&str>, date: Option<&str>| ModelMetadata {
            family: family.map(str::to_string),
            release_date: date.map(str::to_string),
            ..Default::default()
        };
        let mut config = crate::config::AppConfig::default();
        config.providers.push(crate::config::ProviderConfig {
            id: "acme".to_string(),
            base_url: Some("https://llm.example/v1".to_string()),
            models: vec![
                "acme-1".to_string(),
                "solo".to_string(),
                "acme-2".to_string(),
                "beta-1".to_string(),
                "acme-0".to_string(),
            ],
            model_metadata: [
                ("acme-1".to_string(), meta(Some("acme"), Some("2026-02"))),
                ("acme-2".to_string(), meta(Some("acme"), Some("2025-01-15"))),
                ("beta-1".to_string(), meta(Some("beta"), None)),
                ("acme-0".to_string(), meta(Some("acme"), None)),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        });
        let resolved = resolve_provider(&config, "acme").unwrap();
        let ids: Vec<&str> = resolved
            .preset
            .models
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        // acme group first (its first member led),
        // original order inside it — acme-1 (2026)
        // stays before acme-2 (2025): no date sort.
        assert_eq!(ids, ["acme-1", "acme-2", "acme-0", "solo", "beta-1"]);
        assert_eq!(
            model_family_groups(&resolved.preset.models),
            [
                (
                    "acme".to_string(),
                    vec![
                        "acme-1".to_string(),
                        "acme-2".to_string(),
                        "acme-0".to_string()
                    ]
                ),
                ("beta".to_string(), vec!["beta-1".to_string()]),
            ]
        );
        let first = &resolved.preset.models[0];
        assert_eq!(first.family.as_deref(), Some("acme"));
        assert_eq!(first.release_date.as_deref(), Some("2026-02"));
        let solo = resolved
            .preset
            .models
            .iter()
            .find(|m| m.id == "solo")
            .unwrap();
        assert!(solo.family.is_none() && solo.release_date.is_none());
        // Undeclared-only listings are untouched.
        let plain = vec![model("a", "acme", false), model("b", "acme", false)];
        assert_eq!(group_models_by_family(plain.clone()), plain);
        assert!(model_family_groups(&plain).is_empty());
        // Experiential Labs: no family ever lands.
        let experiential = resolve_provider(&config, EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        assert!(experiential
            .preset
            .models
            .iter()
            .all(|m| m.family.is_none() && m.release_date.is_none()));
        assert_eq!(
            experiential.preset.models[0].name,
            EXPERIENTIAL_LABS_MODEL_NAME
        );
        assert_eq!(
            experiential.preset.models[0].context,
            Some(EXPERIENTIAL_LABS_CONTEXT_TOKENS)
        );
    }

    #[test]
    fn model_cost_tiers_parse_label_and_apply() {
        // Round 316: `cost.tiers` context bands
        // plus the v1 `context_over_200k` band
        // (which wins its threshold), junk warned
        // un-echoed, multipliers not applied.
        let definition = json!({
            "cost": {"input": 2, "output": 10, "cache_read": 0.2,
                     "tiers": [
                        {"input": 4, "output": 20, "cache_read": 0.4,
                         "tier": {"type": "context", "size": 180000}},
                        {"input": 3, "output": 15,
                         "tier": {"type": "context", "size": 200000}},
                        {"input": "sekrit", "output": 1,
                         "tier": {"type": "context", "size": 50000}},
                        {"input": 1, "output": 1,
                         "tier": {"type": "speed", "size": 1000}}],
                     "context_over_200k": {"input": 6, "output": 30,
                                           "cache_write": 7.5},
                     "multipliers": {"peak": 2}}
        });
        let mut warnings = Vec::new();
        let metadata = parse_model_metadata(&definition, "user", "acme", "acme-1", &mut warnings);
        assert_eq!(metadata.cost_tiers.len(), 2);
        assert_eq!(metadata.cost_tiers[0].context_over_tokens, 180000);
        assert_eq!(
            metadata.cost_tiers[0].cache_read_price_per_million,
            Some(0.4)
        );
        // context_over_200k replaced the 200000 tier.
        assert_eq!(metadata.cost_tiers[1].context_over_tokens, 200000);
        assert_eq!(metadata.cost_tiers[1].input_price_per_million, 6.0);
        assert_eq!(
            metadata.cost_tiers[1].cache_write_price_per_million,
            Some(7.5)
        );
        let joined = warnings.join(" ");
        assert!(joined.contains("cost.tiers needs usable"), "{joined}");
        assert!(joined.contains("without a usable context size"), "{joined}");
        assert!(
            joined.contains("cost.multipliers is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        assert_eq!(
            metadata.label("acme-1").unwrap(),
            "acme-1 cost in $2/M, out $10/M, cache-read $0.2/M, \
             over 180000 in $4/M, out $20/M, cache-read $0.4/M, \
             over 200000 in $6/M, out $30/M, cache-write $7.5/M"
        );
        // Apply: bands land on the entry and a
        // priced band clears a base-$0 free flag.
        let mut info = model("acme-1", "acme", true);
        metadata.apply_to(&mut info);
        assert_eq!(info.cost_tiers.len(), 2);
        assert!(!info.free);
        // Overlay: a higher layer's bands replace
        // the list whole; omission keeps it.
        let mut merged = metadata.clone();
        merged.overlay(&ModelMetadata::default());
        assert_eq!(merged.cost_tiers.len(), 2);
        let over = ModelMetadata {
            cost_tiers: vec![ModelCostTier {
                context_over_tokens: 1000,
                input_price_per_million: 1.0,
                output_price_per_million: 2.0,
                cache_read_price_per_million: None,
                cache_write_price_per_million: None,
            }],
            ..Default::default()
        };
        merged.overlay(&over);
        assert_eq!(merged.cost_tiers.len(), 1);
        // Native round-trip through serde.
        let text = serde_json::to_string(&metadata).unwrap();
        let back: ModelMetadata = serde_json::from_str(&text).unwrap();
        assert_eq!(back.cost_tiers, metadata.cost_tiers);
    }

    #[test]
    fn compatibility_reasoning_and_max_tokens_fields_apply() {
        // Round 317: provider `compatibility`
        // applies to every model, the model's own
        // overrides field-for-field; reasoning is
        // read from and restored under
        // `reasoningField`, a stated cap is sent
        // as `maxTokensField`, junk/other fields
        // warn un-echoed, Experiential never.
        let definition = json!({
            "compatibility": {"reasoningField": "thinking_text",
                              "cacheFormat": "sekrit-format"}
        });
        let mut warnings = Vec::new();
        let metadata = parse_model_metadata(&definition, "user", "acme", "acme-1", &mut warnings);
        assert_eq!(
            metadata.compatibility.reasoning_field.as_deref(),
            Some("thinking_text")
        );
        let joined = warnings.join(" ");
        assert!(
            joined.contains("compatibility.cacheFormat is not anthropic or alibaba"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit-format"), "{joined}");
        assert_eq!(
            metadata.label("acme-1").unwrap(),
            "acme-1 compatibility reasoningField thinking_text"
        );
        // Junk shapes drop by field name.
        let (junk, problems) = parse_compatibility(&json!({
            "reasoningField": "content",
            "maxTokensField": "sekrit-field",
            "requireReasoning": "yes",
            "mediaInput": "sekrit-media"
        }));
        assert!(junk.is_empty());
        let joined = problems.join(" ");
        assert!(joined.contains("compatibility.reasoningField"), "{joined}");
        assert!(joined.contains("compatibility.maxTokensField"), "{joined}");
        assert!(
            joined.contains("compatibility.requireReasoning is not true or false"),
            "{joined}"
        );
        assert!(
            joined.contains("compatibility.mediaInput is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit-field"), "{joined}");
        assert!(!joined.contains("sekrit-media"), "{joined}");

        let provider_compat = ProviderCompatibility {
            reasoning_field: Some("provider_thinking".to_string()),
            max_tokens_field: Some("max_completion_tokens".to_string()),
            ..Default::default()
        };
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_compatibility(&provider_compat)
            .with_model_metadata(
                &[("acme-1".to_string(), metadata.clone())]
                    .into_iter()
                    .collect(),
            );
        // Model reasoningField wins; provider
        // maxTokensField is kept.
        let effective = client.compatibility_for("acme-1");
        assert_eq!(effective.reasoning_field.as_deref(), Some("thinking_text"));
        assert_eq!(
            effective.max_tokens_field.as_deref(),
            Some("max_completion_tokens")
        );
        let mut prior = Message::assistant("done");
        prior.reasoning = Some("thought it through".to_string());
        let request = ChatRequest::new("acme-1", vec![Message::user("hi"), prior]).max_tokens(4096);
        let wire = client.body_for(&request);
        assert_eq!(wire["max_completion_tokens"], 4096);
        assert!(wire.get("max_tokens").is_none(), "{wire}");
        assert_eq!(wire["messages"][1]["thinking_text"], "thought it through");
        assert!(wire["messages"][0].get("thinking_text").is_none());
        // Another model takes the provider field;
        // no stated cap stays unstated.
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        let wire = client.body_for(&other);
        assert!(wire.get("max_tokens").is_none(), "{wire}");
        assert!(wire.get("max_completion_tokens").is_none(), "{wire}");
        assert_eq!(
            client.compatibility_for("other").reasoning_field.as_deref(),
            Some("provider_thinking")
        );
        // Streamed + non-streamed reasoning read
        // from the declared field.
        let mut parser = SseStreamParser::new().with_reasoning_field(Some("thinking_text"));
        let events = parser
            .feed("data: {\"choices\":[{\"delta\":{\"thinking_text\":\"deep \",\"content\":\"hi\"}}]}\n\n")
            .unwrap();
        assert!(events
            .iter()
            .any(|e| matches!(e, StreamEvent::ReasoningDelta(r) if r == "deep ")));
        let (message, _) = parse_chat_response_with_reasoning_field(
            &json!({"choices": [{"message": {"role": "assistant", "content": "hi",
                                             "thinking_text": "deep thought"}}]}),
            Some("thinking_text"),
        )
        .unwrap();
        assert_eq!(message.reasoning.as_deref(), Some("deep thought"));
        // Native round-trip keeps the spellings.
        let text = serde_json::to_string(&provider_compat).unwrap();
        assert!(text.contains("\"reasoningField\""), "{text}");
        assert!(text.contains("\"maxTokensField\""), "{text}");
        // Experiential Labs: never reshaped.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.compatibility = provider_compat;
        preset.model_metadata = [("acme-1".to_string(), metadata)].into_iter().collect();
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.compatibility_for("acme-1").is_empty());
        let wire = guarded.body_for(&request);
        assert_eq!(wire["max_tokens"], 4096);
        assert!(wire["messages"][1].get("thinking_text").is_none());
    }

    #[test]
    fn compatibility_cache_and_shape_fields_apply() {
        // Round 318: cacheFormat markers,
        // requireReasoning empty field,
        // requireAssistantAfterTool insertion,
        // streamUsage, supportsPromptCacheKey
        // veto, requireFinishReason; unset keeps
        // the standing wire byte-identical.
        let (compat, problems) = parse_compatibility(&json!({
            "requireReasoning": true,
            "requireFinishReason": true,
            "requireAssistantAfterTool": true,
            "supportsPromptCacheKey": false,
            "streamUsage": true,
            "cacheFormat": "anthropic"
        }));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            compat.label(),
            "requireReasoning true, requireFinishReason true, requireAssistantAfterTool true, supportsPromptCacheKey false, streamUsage true, cacheFormat anthropic"
        );
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_compatibility(&compat)
            .with_set_cache_key(true);
        let mut tool_result = Message::user("");
        tool_result.role = Role::Tool;
        tool_result.content = "file contents".to_string();
        tool_result.tool_call_id = Some("call_1".to_string());
        let mut request = ChatRequest::new(
            "acme-1",
            vec![
                Message::system("be terse"),
                Message::user("hi"),
                Message::assistant("done"),
                tool_result,
                Message::user("next"),
            ],
        );
        request.stream = true;
        request.tools = vec![json!({"type": "function", "function": {"name": "read"}})];
        let wire = client.body_for(&request);
        // requireReasoning: empty reasoning_content
        // on the prior assistant (no declared
        // reasoningField), nowhere else.
        assert_eq!(wire["messages"][2]["reasoning_content"], "");
        assert!(wire["messages"][1].get("reasoning_content").is_none());
        // requireAssistantAfterTool: assistant
        // inserted between tool result and user.
        let roles: Vec<&str> = wire["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["role"].as_str().unwrap())
            .collect();
        assert_eq!(
            roles,
            ["system", "user", "assistant", "tool", "assistant", "user"]
        );
        // cacheFormat anthropic: last tool, system
        // prompt and latest message marked; the
        // middle user message is not.
        assert_eq!(wire["tools"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(
            wire["messages"][0]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        assert_eq!(wire["messages"][0]["content"][0]["text"], "be terse");
        assert_eq!(
            wire["messages"][5]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        assert!(wire["messages"][1]["content"].is_string());
        // streamUsage on, prompt cache key vetoed.
        assert_eq!(wire["stream_options"]["include_usage"], true);
        assert!(wire.get("prompt_cache_key").is_none(), "{wire}");
        // alibaba skips tool definitions.
        let (alibaba, _) = parse_compatibility(&json!({"cacheFormat": "alibaba"}));
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_compatibility(&alibaba)
            .body_for(&request);
        assert!(wire["tools"][0].get("cache_control").is_none());
        assert_eq!(
            wire["messages"][0]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        // streamUsage false withholds even when
        // the turn asked for usage.
        let (no_usage, _) = parse_compatibility(&json!({"streamUsage": false}));
        let mut usage_request = request.clone();
        usage_request.include_usage = true;
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_compatibility(&no_usage)
            .body_for(&usage_request);
        assert!(wire.get("stream_options").is_none(), "{wire}");
        // requireFinishReason: no finish_reason is
        // an incomplete-response error; with one
        // it finishes normally; unset accepts.
        let mut parser = SseStreamParser::new().with_require_finish_reason(true);
        parser
            .feed("data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\ndata: [DONE]\n\n")
            .unwrap();
        let err = parser.finish().unwrap_err().to_string();
        assert!(err.contains("without finish_reason"), "{err}");
        let mut parser = SseStreamParser::new().with_require_finish_reason(true);
        parser
            .feed("data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n")
            .unwrap();
        assert_eq!(parser.finish().unwrap().content, "hi");
        // Native round-trip keeps the spellings.
        let text = serde_json::to_string(&compat).unwrap();
        for key in [
            "requireReasoning",
            "requireFinishReason",
            "requireAssistantAfterTool",
            "supportsPromptCacheKey",
            "streamUsage",
            "cacheFormat",
        ] {
            assert!(text.contains(&format!("\"{key}\"")), "{text}");
        }
    }

    #[test]
    fn cache_ttl_applies_provider_model_variant() {
        // Round 319: settings.cache.ttl — provider
        // applies, model overrides, selected
        // variant wins; 24h maps to
        // prompt_cache_retention, other durations
        // to prompt_cache_options.ttl; a configured
        // body field wins; unset is byte-identical;
        // junk warns un-echoed; Experiential never.
        let settings = json!({"cache": {"ttl": "1h", "warming": true}});
        let (ttl, problems) = parse_cache_ttl(settings.as_object().unwrap());
        assert_eq!(ttl.as_deref(), Some("1h"));
        assert!(problems
            .join(" ")
            .contains("settings.cache.warming is not applied"));
        let (junk, problems) =
            parse_cache_ttl(json!({"cache": {"ttl": "sekrit"}}).as_object().unwrap());
        assert!(junk.is_none());
        assert!(!problems.join(" ").contains("sekrit"));
        assert!(!usable_cache_ttl("0h"));
        assert!(!usable_cache_ttl("1.5h"));
        assert!(usable_cache_ttl("500ms"));

        let mut request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("prompt_cache_retention").is_none());
        assert!(plain.get("prompt_cache_options").is_none());

        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                cache_ttl: Some("30m".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let variant_request: BTreeMap<String, BTreeMap<String, ModelRequestConfig>> = [(
            "acme-1".to_string(),
            [(
                "deep".to_string(),
                ModelRequestConfig {
                    cache_ttl: Some("24h".to_string()),
                    ..Default::default()
                },
            )]
            .into_iter()
            .collect(),
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_cache_ttl(Some("1h"))
            .with_model_metadata(&metadata)
            .with_variant_request(&variant_request);
        // Model beats provider.
        let wire = client.body_for(&request);
        assert_eq!(wire["prompt_cache_options"]["ttl"], "30m");
        assert!(wire.get("prompt_cache_retention").is_none());
        // Selected variant beats model; 24h is retention.
        request.variant = Some("deep".to_string());
        let wire = client.body_for(&request);
        assert_eq!(wire["prompt_cache_retention"], "24h");
        assert!(wire.get("prompt_cache_options").is_none());
        // A variant named for another model contributes nothing.
        let mut other = ChatRequest::new("other", vec![Message::user("hi")]);
        other.variant = Some("deep".to_string());
        let wire = client.body_for(&other);
        assert_eq!(wire["prompt_cache_options"]["ttl"], "1h");
        // Configured body wins over the ttl.
        let body: BTreeMap<String, Value> = [(
            "prompt_cache_options".to_string(),
            json!({"ttl": "5m", "mode": "explicit"}),
        )]
        .into_iter()
        .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_cache_ttl(Some("24h"))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["prompt_cache_options"]["ttl"], "5m");
        assert!(wire.get("prompt_cache_retention").is_none());
        // Model metadata parse + label carry it.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"settings": {"cache": {"ttl": "30m"}, "reasoningEffort": "high"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.cache_ttl.as_deref(), Some("30m"));
        // Round 320: model reasoningEffort now
        // applies and labels; no warning.
        assert_eq!(parsed.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(
            parsed.label("acme-1").unwrap(),
            "acme-1 cache ttl 30m; reasoningEffort high"
        );
        assert!(!warnings
            .join(" ")
            .contains("settings.reasoningEffort is not applied"));
        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.cache_ttl = Some("24h".to_string());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.cache_ttl_for("acme-1", Some("deep")).is_none());
        let wire = guarded.body_for(&request);
        assert!(wire.get("prompt_cache_retention").is_none());
        assert!(wire.get("prompt_cache_options").is_none());
    }

    #[test]
    fn settings_reasoning_effort_applies_provider_model() {
        // Round 320: provider settings.reasoningEffort
        // applies, model overrides, turn sampling and
        // configured body win, unset byte-identical,
        // junk warns un-echoed, Experiential never.
        let (effort, problems) = parse_settings_reasoning_effort(
            json!({"reasoningEffort": "medium"}).as_object().unwrap(),
        );
        assert_eq!(effort.as_deref(), Some("medium"));
        assert!(problems.is_empty());
        let (junk, problems) = parse_settings_reasoning_effort(
            json!({"reasoningEffort": "sekrit"}).as_object().unwrap(),
        );
        assert!(junk.is_none());
        assert!(!problems.join(" ").contains("sekrit"));
        assert!(!usable_reasoning_effort("High"));
        assert!(!usable_reasoning_effort("none"));

        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("reasoning_effort").is_none(), "{plain}");

        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                reasoning_effort: Some("high".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_reasoning_effort(Some("low"))
            .with_model_metadata(&metadata);
        // Model beats provider.
        assert_eq!(client.body_for(&request)["reasoning_effort"], "high");
        // Another model takes the provider level.
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        assert_eq!(client.body_for(&other)["reasoning_effort"], "low");
        // Turn sampling (flag/config/agent/variant,
        // already in the request) wins.
        let mut turn = request.clone();
        turn.reasoning_effort = Some(ReasoningEffort::Max);
        assert_eq!(client.body_for(&turn)["reasoning_effort"], "max");
        // Configured body wins over the default.
        let body: BTreeMap<String, Value> = [("reasoning_effort".to_string(), json!("minimal"))]
            .into_iter()
            .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_reasoning_effort(Some("low"))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["reasoning_effort"], "minimal");
        // A nested reasoning body object also wins.
        let body: BTreeMap<String, Value> =
            [("reasoning".to_string(), json!({"effort": "minimal"}))]
                .into_iter()
                .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_reasoning_effort(Some("low"))
            .with_body(&body)
            .body_for(&request);
        assert!(wire.get("reasoning_effort").is_none(), "{wire}");
        assert_eq!(wire["reasoning"]["effort"], "minimal");
        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.reasoning_effort = Some("low".to_string());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.reasoning_effort_for("acme-1").is_none());
        assert!(guarded.body_for(&request).get("reasoning_effort").is_none());
    }

    #[test]
    fn model_options_reasoning_effort_applies() {
        // Round 322: the documented V1 model
        // `options.reasoningEffort` applies (it
        // warned as not applied while provider
        // `options.` and model `settings.` both
        // applied); a usable V2 settings level
        // wins, an unusable one warns un-echoed
        // and leaves the options level standing,
        // and `reasoningSummary` / `include`
        // stay warn-only.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"reasoningEffort": "high",
                                "reasoningSummary": "sekrit",
                                "include": ["sekrit"]}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(
            parsed.label("acme-1").unwrap(),
            "acme-1 reasoningEffort high"
        );
        let joined = warnings.join(" ");
        assert!(
            joined.contains("options.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(
            joined.contains("options.include is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        // V2 settings wins over v1 options.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"reasoningEffort": "high"},
                    "settings": {"reasoningEffort": "low"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.reasoning_effort.as_deref(), Some("low"));
        assert!(warnings.is_empty(), "{warnings:?}");
        // Settings without the key, or with an
        // unusable level, leaves options standing.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"reasoningEffort": "medium"},
                    "settings": {"reasoningEffort": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.reasoning_effort.as_deref(), Some("medium"));
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningEffort is not a usable level"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        // Junk options level warns un-echoed and
        // applies nothing.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"reasoningEffort": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert!(parsed.reasoning_effort.is_none());
        let joined = warnings.join(" ");
        assert!(
            joined.contains("options.reasoningEffort is not a usable level"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
    }

    #[test]
    fn settings_text_verbosity_applies_provider_model() {
        // Round 321: provider settings.textVerbosity
        // applies, model overrides (settings wins
        // over v1 options), turn sampling and
        // configured body win, unset byte-identical,
        // junk warns un-echoed, Experiential never.
        let (verbosity, problems) =
            parse_settings_text_verbosity(json!({"textVerbosity": "low"}).as_object().unwrap());
        assert_eq!(verbosity.as_deref(), Some("low"));
        assert!(problems.is_empty());
        let (junk, problems) =
            parse_settings_text_verbosity(json!({"textVerbosity": "sekrit"}).as_object().unwrap());
        assert!(junk.is_none());
        assert!(!problems.join(" ").contains("sekrit"));
        assert!(!usable_text_verbosity("Low"));
        assert!(!usable_text_verbosity("none"));

        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("verbosity").is_none(), "{plain}");

        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                text_verbosity: Some("low".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_text_verbosity(Some("high"))
            .with_model_metadata(&metadata);
        // Model beats provider.
        assert_eq!(client.body_for(&request)["verbosity"], "low");
        // Another model takes the provider level.
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        assert_eq!(client.body_for(&other)["verbosity"], "high");
        // Turn sampling (agent/variant, already in
        // the request) wins.
        let mut turn = request.clone();
        turn.verbosity = Some(Verbosity::Medium);
        assert_eq!(client.body_for(&turn)["verbosity"], "medium");
        // Configured body wins over the default.
        let body: BTreeMap<String, Value> = [("verbosity".to_string(), json!("medium"))]
            .into_iter()
            .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_text_verbosity(Some("low"))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["verbosity"], "medium");
        // A nested text body object also wins.
        let body: BTreeMap<String, Value> = [("text".to_string(), json!({"verbosity": "medium"}))]
            .into_iter()
            .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_text_verbosity(Some("low"))
            .with_body(&body)
            .body_for(&request);
        assert!(wire.get("verbosity").is_none(), "{wire}");
        assert_eq!(wire["text"]["verbosity"], "medium");
        // Model parse: v1 options applies, V2
        // settings wins, sibling keys warn.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"textVerbosity": "high", "reasoningSummary": "sekrit"},
                    "settings": {"textVerbosity": "low"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.text_verbosity.as_deref(), Some("low"));
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 textVerbosity low");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("options.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.text_verbosity = Some("low".to_string());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.text_verbosity_for("acme-1").is_none());
        assert!(guarded.body_for(&request).get("verbosity").is_none());
    }

    #[test]
    fn settings_service_tier_applies_provider_model_variant() {
        // Round 329: provider/model/variant
        // settings.serviceTier (v1
        // options.serviceTier at model level)
        // sent as Chat service_tier,
        // most-specific wins, configured
        // body.service_tier wins, unset
        // byte-identical, junk warns un-echoed,
        // Experiential never.
        let (tier, problems) =
            parse_settings_service_tier(json!({"serviceTier": "priority"}).as_object().unwrap());
        assert_eq!(tier.as_deref(), Some("priority"));
        assert!(problems.is_empty());
        let (junk, problems) =
            parse_settings_service_tier(json!({"serviceTier": "sekrit"}).as_object().unwrap());
        assert!(junk.is_none());
        assert!(!problems.join(" ").contains("sekrit"));
        assert!(!usable_service_tier("Priority"));
        assert!(usable_service_tier("fast"));

        let mut request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("service_tier").is_none(), "{plain}");

        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                service_tier: Some("priority".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let variant_request: BTreeMap<String, BTreeMap<String, ModelRequestConfig>> = [(
            "acme-1".to_string(),
            [(
                "deep".to_string(),
                ModelRequestConfig {
                    service_tier: Some("fast".to_string()),
                    ..Default::default()
                },
            )]
            .into_iter()
            .collect(),
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_service_tier(Some("flex"))
            .with_model_metadata(&metadata)
            .with_variant_request(&variant_request);
        // Model beats provider.
        assert_eq!(client.body_for(&request)["service_tier"], "priority");
        // Selected variant beats model, sent as written.
        request.variant = Some("deep".to_string());
        assert_eq!(client.body_for(&request)["service_tier"], "fast");
        // Another model takes the provider tier; a
        // variant named for another model adds nothing.
        let mut other = ChatRequest::new("other", vec![Message::user("hi")]);
        other.variant = Some("deep".to_string());
        assert_eq!(client.body_for(&other)["service_tier"], "flex");
        // Configured body.service_tier wins.
        let body: BTreeMap<String, Value> = [("service_tier".to_string(), json!("default"))]
            .into_iter()
            .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_service_tier(Some("priority"))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["service_tier"], "default");
        // Model parse: v1 options applies, a usable
        // settings value wins over it, label carries
        // it, sibling Responses keys still warn.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"serviceTier": "flex"},
                    "settings": {"serviceTier": "priority",
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.service_tier.as_deref(), Some("priority"));
        assert_eq!(
            parsed.label("acme-1").unwrap(),
            "acme-1 serviceTier priority"
        );
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.service_tier = Some("priority".to_string());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.service_tier_for("acme-1", Some("deep")).is_none());
        assert!(guarded.body_for(&request).get("service_tier").is_none());
    }

    #[test]
    fn settings_parallel_tool_calls_applies_provider_model() {
        // Round 330: provider/model
        // settings.parallelToolCalls (v1
        // options.parallelToolCalls at model
        // level) sent as Chat
        // parallel_tool_calls only with tools,
        // model wins over provider, explicit turn
        // sampling wins over both, unset
        // byte-identical, junk warns un-echoed,
        // capabilities.tools false and
        // Experiential never resurrect it.
        let (value, problems) = parse_settings_parallel_tool_calls(
            json!({"parallelToolCalls": false}).as_object().unwrap(),
        );
        assert_eq!(value, Some(false));
        assert!(problems.is_empty());
        let (junk, problems) = parse_settings_parallel_tool_calls(
            json!({"parallelToolCalls": "sekrit"}).as_object().unwrap(),
        );
        assert!(junk.is_none());
        assert!(!problems.join(" ").contains("sekrit"));

        let tool = json!({"type": "function", "function": {"name": "read"}});
        let request =
            ChatRequest::new("acme-1", vec![Message::user("hi")]).tools(vec![tool.clone()]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("parallel_tool_calls").is_none(), "{plain}");

        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                parallel_tool_calls: Some(false),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_parallel_tool_calls(Some(true))
            .with_model_metadata(&metadata);
        // Model beats provider.
        assert_eq!(client.body_for(&request)["parallel_tool_calls"], false);
        // Another model takes the provider value.
        let other = ChatRequest::new("other", vec![Message::user("hi")]).tools(vec![tool.clone()]);
        assert_eq!(client.body_for(&other)["parallel_tool_calls"], true);
        // Explicit turn sampling wins over both.
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .tools(vec![tool.clone()])
            .parallel_tool_calls(true);
        assert_eq!(client.body_for(&explicit)["parallel_tool_calls"], true);
        // No tools: nothing sent.
        let no_tools = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        assert!(client
            .body_for(&no_tools)
            .get("parallel_tool_calls")
            .is_none());
        // capabilities.tools false withholding is
        // not resurrected by the default.
        let no_tool_metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                tools_supported: Some(false),
                parallel_tool_calls: Some(true),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let withheld = OpenAiClient::new("https://llm.example/v1", None)
            .with_parallel_tool_calls(Some(true))
            .with_model_metadata(&no_tool_metadata)
            .body_for(&request);
        assert!(withheld.get("tools").is_none(), "{withheld}");
        assert!(withheld.get("parallel_tool_calls").is_none(), "{withheld}");
        // Configured body.parallel_tool_calls stays
        // reserved, never a back door.
        let body: BTreeMap<String, Value> = [("parallel_tool_calls".to_string(), json!(true))]
            .into_iter()
            .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_body(&body)
            .body_for(&request);
        assert!(wire.get("parallel_tool_calls").is_none(), "{wire}");
        // Model parse: v1 options applies, a usable
        // settings value wins over it, label carries
        // it, sibling Responses keys still warn.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"parallelToolCalls": true},
                    "settings": {"parallelToolCalls": false,
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.parallel_tool_calls, Some(false));
        assert_eq!(
            parsed.label("acme-1").unwrap(),
            "acme-1 parallelToolCalls false"
        );
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.parallel_tool_calls = Some(true);
        assert!(preset.parallel_tool_calls_for("acme-1").is_none());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.parallel_tool_calls_for("acme-1").is_none());
        assert!(guarded
            .body_for(&request)
            .get("parallel_tool_calls")
            .is_none());
    }

    #[test]
    fn settings_temperature_applies_provider_model() {
        // Round 331: provider/model
        // settings.temperature (v1
        // options.temperature at model level)
        // sent as Chat temperature only when the
        // turn set none, model wins over
        // provider, explicit turn sampling and a
        // configured body.temperature win over
        // both, unset byte-identical, junk warns
        // un-echoed, capabilities.temperature
        // false and Experiential never
        // resurrect it.
        let (value, problems) =
            parse_settings_temperature(json!({"temperature": 0.2}).as_object().unwrap());
        assert_eq!(value, Some(0.2));
        assert!(problems.is_empty());
        for junk in [json!({"temperature": "sekrit"}), json!({"temperature": 3})] {
            let (value, problems) = parse_settings_temperature(junk.as_object().unwrap());
            assert!(value.is_none());
            assert!(!problems.join(" ").contains("sekrit"));
        }

        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("temperature").is_none(), "{plain}");

        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                temperature: Some(0.2),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_temperature(Some(0.7))
            .with_model_metadata(&metadata);
        // Model beats provider.
        assert_eq!(client.body_for(&request)["temperature"], json!(0.2f32));
        // Another model takes the provider value.
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        assert_eq!(client.body_for(&other)["temperature"], json!(0.7f32));
        // Explicit turn sampling wins over both.
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")]).temperature(1.5);
        assert_eq!(client.body_for(&explicit)["temperature"], json!(1.5f32));
        // Configured body.temperature wins too.
        let body: BTreeMap<String, Value> = [("temperature".to_string(), json!(0.9))]
            .into_iter()
            .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_temperature(Some(0.7))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["temperature"], json!(0.9));
        // capabilities.temperature false
        // withholding is not resurrected.
        let no_temp_metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                temperature_supported: Some(false),
                temperature: Some(0.2),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let withheld = OpenAiClient::new("https://llm.example/v1", None)
            .with_temperature(Some(0.7))
            .with_model_metadata(&no_temp_metadata)
            .body_for(&request);
        assert!(withheld.get("temperature").is_none(), "{withheld}");
        // Model parse: v1 options applies, a
        // usable settings value wins over it,
        // label carries it, sibling Responses
        // keys still warn.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"temperature": 0.9},
                    "settings": {"temperature": 0.2,
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.temperature, Some(0.2));
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 temperature 0.2");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.temperature = Some(0.7);
        assert!(preset.temperature_for("acme-1").is_none());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.temperature_for("acme-1").is_none());
        assert!(guarded.body_for(&request).get("temperature").is_none());
    }

    #[test]
    fn settings_top_p_applies_provider_model() {
        // Round 332: provider/model
        // settings.topP (v1 options.topP at
        // model level) sent as Chat top_p only
        // when the turn set none, model wins
        // over provider, explicit turn sampling
        // and a configured body.top_p win over
        // both, unset byte-identical, junk
        // warns un-echoed, Experiential never.
        let (value, problems) = parse_settings_top_p(json!({"topP": 0.95}).as_object().unwrap());
        assert_eq!(value, Some(0.95));
        assert!(problems.is_empty());
        for junk in [json!({"topP": "sekrit"}), json!({"topP": 2})] {
            let (value, problems) = parse_settings_top_p(junk.as_object().unwrap());
            assert!(value.is_none());
            assert!(!problems.join(" ").contains("sekrit"));
        }
        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("top_p").is_none(), "{plain}");
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                top_p: Some(0.95),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_top_p(Some(0.9))
            .with_model_metadata(&metadata);
        assert_eq!(client.body_for(&request)["top_p"], json!(0.95f32));
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        assert_eq!(client.body_for(&other)["top_p"], json!(0.9f32));
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")]).top_p(0.5);
        assert_eq!(client.body_for(&explicit)["top_p"], json!(0.5f32));
        let body: BTreeMap<String, Value> =
            [("top_p".to_string(), json!(0.8))].into_iter().collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_top_p(Some(0.9))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["top_p"], json!(0.8));
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"topP": 0.8},
                    "settings": {"topP": 0.95,
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.top_p, Some(0.95));
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 topP 0.95");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.top_p = Some(0.9);
        assert!(preset.top_p_for("acme-1").is_none());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.top_p_for("acme-1").is_none());
        assert!(guarded.body_for(&request).get("top_p").is_none());
    }

    #[test]
    fn settings_penalties_apply_provider_model() {
        // Round 333: provider/model
        // settings.frequencyPenalty /
        // settings.presencePenalty (v1
        // options.* at model level) sent as
        // Chat penalties only when the turn
        // set none, model wins over provider
        // field-for-field, explicit turn
        // sampling and configured body
        // penalties win over both, zero is a
        // real value, unset byte-identical,
        // junk warns un-echoed, Experiential
        // never.
        let (value, problems) =
            parse_settings_frequency_penalty(json!({"frequencyPenalty": 0.6}).as_object().unwrap());
        assert_eq!(value, Some(0.6));
        assert!(problems.is_empty());
        let (value, problems) =
            parse_settings_presence_penalty(json!({"presencePenalty": -0.2}).as_object().unwrap());
        assert_eq!(value, Some(-0.2));
        assert!(problems.is_empty());
        for junk in [
            json!({"frequencyPenalty": "sekrit"}),
            json!({"frequencyPenalty": 2.5}),
        ] {
            let (value, problems) = parse_settings_frequency_penalty(junk.as_object().unwrap());
            assert!(value.is_none());
            assert!(!problems.join(" ").contains("sekrit"));
        }
        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("frequency_penalty").is_none(), "{plain}");
        assert!(plain.get("presence_penalty").is_none(), "{plain}");
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                frequency_penalty: Some(0.6),
                presence_penalty: Some(-0.2),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_frequency_penalty(Some(0.4))
            .with_presence_penalty(Some(0.3))
            .with_model_metadata(&metadata);
        let wire = client.body_for(&request);
        assert_eq!(wire["frequency_penalty"], json!(0.6));
        assert_eq!(wire["presence_penalty"], json!(-0.2));
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        let wire = client.body_for(&other);
        assert_eq!(wire["frequency_penalty"], json!(0.4));
        assert_eq!(wire["presence_penalty"], json!(0.3));
        // Zero from the model is a real
        // override, not unset.
        let zero_metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                frequency_penalty: Some(0.0),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_frequency_penalty(Some(0.4))
            .with_model_metadata(&zero_metadata)
            .body_for(&request);
        assert_eq!(wire["frequency_penalty"], json!(0.0));
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .frequency_penalty(0.1)
            .presence_penalty(0.9);
        let wire = client.body_for(&explicit);
        assert_eq!(wire["frequency_penalty"], json!(0.1));
        assert_eq!(wire["presence_penalty"], json!(0.9));
        let body: BTreeMap<String, Value> = [
            ("frequency_penalty".to_string(), json!(0.8)),
            ("presence_penalty".to_string(), json!(-0.8)),
        ]
        .into_iter()
        .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_frequency_penalty(Some(0.4))
            .with_presence_penalty(Some(0.3))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["frequency_penalty"], json!(0.8));
        assert_eq!(wire["presence_penalty"], json!(-0.8));
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"frequencyPenalty": 0.1,
                                "presencePenalty": 0.1},
                    "settings": {"frequencyPenalty": 0.6,
                                 "presencePenalty": -0.2,
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.frequency_penalty, Some(0.6));
        assert_eq!(parsed.presence_penalty, Some(-0.2));
        assert_eq!(
            parsed.label("acme-1").unwrap(),
            "acme-1 frequencyPenalty 0.6; presencePenalty -0.2"
        );
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.frequency_penalty = Some(0.4);
        preset.presence_penalty = Some(0.3);
        assert!(preset.frequency_penalty_for("acme-1").is_none());
        assert!(preset.presence_penalty_for("acme-1").is_none());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.frequency_penalty_for("acme-1").is_none());
        assert!(guarded.presence_penalty_for("acme-1").is_none());
        let wire = guarded.body_for(&request);
        assert!(wire.get("frequency_penalty").is_none(), "{wire}");
        assert!(wire.get("presence_penalty").is_none(), "{wire}");
    }

    #[test]
    fn settings_top_k_min_p_apply_provider_model() {
        // Round 334: provider/model
        // settings.topK / settings.minP (v1
        // options.* at model level) sent as
        // Chat top_k / min_p only when the
        // turn set none, model wins over
        // provider field-for-field, explicit
        // turn sampling and configured body
        // values win over both, unset
        // byte-identical, junk warns
        // un-echoed, Experiential never.
        let (value, problems) = parse_settings_top_k(json!({"topK": 20}).as_object().unwrap());
        assert_eq!(value, Some(20));
        assert!(problems.is_empty());
        let (value, problems) = parse_settings_min_p(json!({"minP": 0.1}).as_object().unwrap());
        assert_eq!(value, Some(0.1));
        assert!(problems.is_empty());
        for junk in [
            json!({"topK": "sekrit"}),
            json!({"topK": 0}),
            json!({"topK": 1001}),
            json!({"topK": 2.5}),
        ] {
            let (value, problems) = parse_settings_top_k(junk.as_object().unwrap());
            assert!(value.is_none());
            assert!(!problems.join(" ").contains("sekrit"));
        }
        for junk in [
            json!({"minP": "sekrit"}),
            json!({"minP": 0}),
            json!({"minP": 1.5}),
        ] {
            let (value, problems) = parse_settings_min_p(junk.as_object().unwrap());
            assert!(value.is_none());
            assert!(!problems.join(" ").contains("sekrit"));
        }
        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("top_k").is_none(), "{plain}");
        assert!(plain.get("min_p").is_none(), "{plain}");
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                top_k: Some(20),
                min_p: Some(0.1),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_top_k(Some(40))
            .with_min_p(Some(0.05))
            .with_model_metadata(&metadata);
        let wire = client.body_for(&request);
        assert_eq!(wire["top_k"], json!(20));
        assert_eq!(wire["min_p"], json!(0.1));
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        let wire = client.body_for(&other);
        assert_eq!(wire["top_k"], json!(40));
        assert_eq!(wire["min_p"], json!(0.05));
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .top_k(5)
            .min_p(0.2);
        let wire = client.body_for(&explicit);
        assert_eq!(wire["top_k"], json!(5));
        assert_eq!(wire["min_p"], json!(0.2));
        let body: BTreeMap<String, Value> = [
            ("top_k".to_string(), json!(7)),
            ("min_p".to_string(), json!(0.3)),
        ]
        .into_iter()
        .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_top_k(Some(40))
            .with_min_p(Some(0.05))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["top_k"], json!(7));
        assert_eq!(wire["min_p"], json!(0.3));
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"topK": 10, "minP": 0.02},
                    "settings": {"topK": 20,
                                 "minP": 0.1,
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.top_k, Some(20));
        assert_eq!(parsed.min_p, Some(0.1));
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 topK 20; minP 0.1");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.top_k = Some(40);
        preset.min_p = Some(0.05);
        assert!(preset.top_k_for("acme-1").is_none());
        assert!(preset.min_p_for("acme-1").is_none());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.top_k_for("acme-1").is_none());
        assert!(guarded.min_p_for("acme-1").is_none());
        let wire = guarded.body_for(&request);
        assert!(wire.get("top_k").is_none(), "{wire}");
        assert!(wire.get("min_p").is_none(), "{wire}");
    }

    #[test]
    fn settings_seed_applies_provider_model() {
        // Round 335: provider/model
        // settings.seed (v1 options.* at
        // model level) sent as Chat seed
        // only when the turn set none,
        // model wins over provider,
        // explicit turn sampling and a
        // configured body value win over
        // both, unset byte-identical,
        // junk warns un-echoed,
        // Experiential never. Seed 0 is
        // a real seed.
        let (value, problems) = parse_settings_seed(json!({"seed": 42}).as_object().unwrap());
        assert_eq!(value, Some(42));
        assert!(problems.is_empty());
        let (value, problems) = parse_settings_seed(json!({"seed": 0}).as_object().unwrap());
        assert_eq!(value, Some(0));
        assert!(problems.is_empty());
        for junk in [
            json!({"seed": "sekrit"}),
            json!({"seed": -1}),
            json!({"seed": 2147483648i64}),
            json!({"seed": 1.5}),
        ] {
            let (value, problems) = parse_settings_seed(junk.as_object().unwrap());
            assert!(value.is_none());
            assert!(!problems.join(" ").contains("sekrit"));
        }
        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("seed").is_none(), "{plain}");
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                seed: Some(42),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_seed(Some(7))
            .with_model_metadata(&metadata);
        let wire = client.body_for(&request);
        assert_eq!(wire["seed"], json!(42));
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        let wire = client.body_for(&other);
        assert_eq!(wire["seed"], json!(7));
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")]).seed(0);
        let wire = client.body_for(&explicit);
        assert_eq!(wire["seed"], json!(0));
        let body: BTreeMap<String, Value> = [("seed".to_string(), json!(99))].into_iter().collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_seed(Some(7))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["seed"], json!(99));
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"seed": 11},
                    "settings": {"seed": 42,
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.seed, Some(42));
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 seed 42");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.seed = Some(7);
        assert!(preset.seed_for("acme-1").is_none());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.seed_for("acme-1").is_none());
        let wire = guarded.body_for(&request);
        assert!(wire.get("seed").is_none(), "{wire}");
    }

    #[test]
    fn settings_max_tokens_applies_provider_model() {
        // Round 336: provider/model
        // settings.maxTokens (v1 options.*
        // at model level) sent as Chat
        // max_tokens only when the turn
        // set none under either spelling,
        // model wins over provider,
        // explicit turn sampling and a
        // configured body value win over
        // both, a declared limit.output
        // still caps the filled value,
        // maxTokensField renames it, unset
        // byte-identical, junk warns
        // un-echoed, Experiential never.
        let (value, problems) =
            parse_settings_max_tokens(json!({"maxTokens": 4096}).as_object().unwrap());
        assert_eq!(value, Some(4096));
        assert!(problems.is_empty());
        for junk in [
            json!({"maxTokens": "sekrit"}),
            json!({"maxTokens": 0}),
            json!({"maxTokens": 1000001}),
            json!({"maxTokens": 1.5}),
        ] {
            let (value, problems) = parse_settings_max_tokens(junk.as_object().unwrap());
            assert!(value.is_none());
            assert!(!problems.join(" ").contains("sekrit"));
        }
        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("max_tokens").is_none(), "{plain}");
        assert!(plain.get("max_completion_tokens").is_none(), "{plain}");
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                max_tokens: Some(4096),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_max_tokens_default(Some(8192))
            .with_model_metadata(&metadata);
        let wire = client.body_for(&request);
        assert_eq!(wire["max_tokens"], json!(4096));
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        let wire = client.body_for(&other);
        assert_eq!(wire["max_tokens"], json!(8192));
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")]).max_tokens(512);
        let wire = client.body_for(&explicit);
        assert_eq!(wire["max_tokens"], json!(512));
        for key in ["max_tokens", "max_completion_tokens"] {
            let body: BTreeMap<String, Value> =
                [(key.to_string(), json!(99))].into_iter().collect();
            let wire = OpenAiClient::new("https://llm.example/v1", None)
                .with_max_tokens_default(Some(8192))
                .with_body(&body)
                .body_for(&request);
            assert_eq!(wire[key], json!(99), "{wire}");
            let other_key = if key == "max_tokens" {
                "max_completion_tokens"
            } else {
                "max_tokens"
            };
            assert!(wire.get(other_key).is_none(), "{wire}");
        }
        // A declared output limit caps the
        // filled default, and
        // maxTokensField renames it.
        let capped: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                max_tokens: Some(64000),
                output_limit: Some(32000),
                compatibility: ProviderCompatibility {
                    max_tokens_field: Some("max_completion_tokens".to_string()),
                    ..Default::default()
                },
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_model_metadata(&capped)
            .body_for(&request);
        assert_eq!(wire["max_completion_tokens"], json!(32000), "{wire}");
        assert!(wire.get("max_tokens").is_none(), "{wire}");
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"maxTokens": 2048},
                    "settings": {"maxTokens": 4096,
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.max_tokens, Some(4096));
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 maxTokens 4096");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.max_tokens = Some(8192);
        assert!(preset.max_tokens_for("acme-1").is_none());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.max_tokens_for("acme-1").is_none());
        let wire = guarded.body_for(&request);
        assert!(wire.get("max_tokens").is_none(), "{wire}");
        assert!(wire.get("max_completion_tokens").is_none(), "{wire}");
    }

    #[test]
    fn settings_stop_sequences_applies_provider_model() {
        // Round 337: provider/model
        // settings.stopSequences (v1
        // options.* at model level, Chat
        // spelling `stop`) sent as Chat
        // `stop` only when the turn set
        // none, model wins over provider,
        // explicit turn sampling and a
        // configured body value win over
        // both, unset byte-identical, junk
        // warns un-echoed, labels/Debug name
        // the count only, Experiential
        // never.
        let (value, problems) = parse_settings_stop_sequences(
            json!({"stopSequences": ["ENDMARK", "STOPMARK"]})
                .as_object()
                .unwrap(),
        );
        assert_eq!(
            value,
            Some(vec!["ENDMARK".to_string(), "STOPMARK".to_string()])
        );
        assert!(problems.is_empty());
        let (value, problems) =
            parse_settings_stop_sequences(json!({"stop": ["ENDMARK"]}).as_object().unwrap());
        assert_eq!(value, Some(vec!["ENDMARK".to_string()]));
        assert!(problems.is_empty());
        for junk in [
            json!({"stopSequences": "sekrit"}),
            json!({"stopSequences": []}),
            json!({"stopSequences": ["a", "b", "c", "d", "e"]}),
            json!({"stopSequences": ["sekrit", "sekrit"]}),
            json!({"stopSequences": [42]}),
        ] {
            let (value, problems) = parse_settings_stop_sequences(junk.as_object().unwrap());
            assert!(value.is_none());
            assert!(!problems.join(" ").contains("sekrit"));
        }
        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("stop").is_none());
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                stop_sequences: Some(vec!["ENDMARK".to_string(), "STOPMARK".to_string()]),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_stop_sequences_default(Some(vec!["PROVMARK".to_string()]))
            .with_model_metadata(&metadata);
        let wire = client.body_for(&request);
        assert!(wire["stop"] == json!(["ENDMARK", "STOPMARK"]));
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        let wire = client.body_for(&other);
        assert!(wire["stop"] == json!(["PROVMARK"]));
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .stop_sequences(vec!["TURNMARK".to_string()]);
        let wire = client.body_for(&explicit);
        assert!(wire["stop"] == json!(["TURNMARK"]));
        let body: BTreeMap<String, Value> = [("stop".to_string(), json!(["BODYMARK"]))]
            .into_iter()
            .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_stop_sequences_default(Some(vec!["PROVMARK".to_string()]))
            .with_body(&body)
            .body_for(&request);
        assert!(wire["stop"] == json!(["BODYMARK"]));
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"stopSequences": ["OPTMARK"]},
                    "settings": {"stopSequences": ["ENDMARK", "STOPMARK"],
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(
            parsed.stop_sequences,
            Some(vec!["ENDMARK".to_string(), "STOPMARK".to_string()])
        );
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 stopSequences 2");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        assert!(!joined.contains("ENDMARK"), "{joined}");
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.stop_sequences = Some(vec!["ENDMARK".to_string()]);
        assert!(preset.stop_sequences_for("acme-1").is_none());
        assert!(!format!("{preset:?}").contains("ENDMARK"));
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.stop_sequences_for("acme-1").is_none());
        let wire = guarded.body_for(&request);
        assert!(wire.get("stop").is_none());
    }

    #[test]
    fn settings_response_format_tool_choice_apply_provider_model() {
        // Round 338: provider/model
        // settings.responseFormat /
        // settings.toolChoice (v1 options.*
        // at model level) sent as Chat
        // response_format / tool_choice only
        // when the turn set none, model wins
        // over provider, explicit turn
        // sampling and a configured
        // body.response_format win, tool
        // choice only beside final tools,
        // internal prose jobs suppress the
        // response-format default, unset
        // byte-identical (auto stands),
        // junk/incomplete-schema/specific-tool forms
        // warn un-echoed, Experiential never.
        let (value, schema, problems) =
            parse_settings_response_format(json!({"responseFormat": "json"}).as_object().unwrap());
        assert!(schema.is_none());
        assert_eq!(value.as_deref(), Some("json"));
        assert!(problems.is_empty());
        let (value, _, _) = parse_settings_response_format(
            json!({"response_format": {"type": "json_object"}})
                .as_object()
                .unwrap(),
        );
        assert_eq!(value.as_deref(), Some("json"));
        for junk in [
            json!({"responseFormat": "sekrit"}),
            json!({"responseFormat": {"type": "json_schema", "json_schema": {"name": "sekrit"}}}),
            json!({"responseFormat": {"type": "json", "schema": "sekrit"}}),
            json!({"responseFormat": 42}),
        ] {
            let (value, schema, problems) =
                parse_settings_response_format(junk.as_object().unwrap());
            assert!(value.is_none() && schema.is_none());
            assert!(!problems.join(" ").contains("sekrit"), "{problems:?}");
        }
        let (value, name, problems) =
            parse_settings_tool_choice(json!({"toolChoice": "required"}).as_object().unwrap());
        assert_eq!(value.as_deref(), Some("required"));
        assert!(name.is_none());
        assert!(problems.is_empty());
        for junk in [
            json!({"toolChoice": "sekrit"}),
            json!({"tool_choice": "any"}),
        ] {
            let (value, name, problems) = parse_settings_tool_choice(junk.as_object().unwrap());
            assert!(value.is_none() && name.is_none());
            assert!(!problems.join(" ").contains("sekrit"), "{problems:?}");
        }
        let tools = vec![json!({"type": "function", "function": {"name": "read"}})];
        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]).tools(tools.clone());
        let plain = OpenAiClient::new("https://llm.example/v1", None).body_for(&request);
        assert!(plain.get("response_format").is_none(), "{plain}");
        assert_eq!(plain["tool_choice"], json!("auto"));
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                response_format: Some("json".to_string()),
                tool_choice: Some("required".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_response_format_default(Some("text"), None)
            .with_tool_choice_default(Some("none"), None)
            .with_model_metadata(&metadata);
        let wire = client.body_for(&request);
        assert_eq!(wire["response_format"], json!({"type": "json_object"}));
        assert_eq!(wire["tool_choice"], json!("required"));
        let other = ChatRequest::new("other", vec![Message::user("hi")]).tools(tools.clone());
        let wire = client.body_for(&other);
        assert_eq!(wire["response_format"], json!({"type": "text"}));
        assert_eq!(wire["tool_choice"], json!("none"));
        // Explicit turn sampling wins.
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .tools(tools.clone())
            .response_format(ResponseFormat::Text)
            .tool_choice(ToolChoice::Auto);
        let wire = client.body_for(&explicit);
        assert_eq!(wire["response_format"], json!({"type": "text"}));
        assert_eq!(wire["tool_choice"], json!("auto"));
        // A configured body.response_format
        // wins; body.tool_choice stays
        // reserved and never resurrects.
        let body: BTreeMap<String, Value> = [
            ("response_format".to_string(), json!({"type": "text"})),
            ("tool_choice".to_string(), json!("none")),
        ]
        .into_iter()
        .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_response_format_default(Some("json"), None)
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["response_format"], json!({"type": "text"}));
        assert_eq!(wire["tool_choice"], json!("auto"));
        // No tools: no tool_choice at all.
        let no_tools = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let wire = client.body_for(&no_tools);
        assert!(wire.get("tool_choice").is_none(), "{wire}");
        assert_eq!(wire["response_format"], json!({"type": "json_object"}));
        // Internal prose jobs suppress the
        // response-format default.
        let prose = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .suppress_response_format_default();
        let wire = client.body_for(&prose);
        assert!(wire.get("response_format").is_none(), "{wire}");
        // capabilities.tools: false
        // withholding is not resurrected.
        let no_tools_meta: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                tools_supported: Some(false),
                tool_choice: Some("required".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_tool_choice_default(Some("required"), None)
            .with_model_metadata(&no_tools_meta)
            .body_for(&request);
        assert!(wire.get("tools").is_none(), "{wire}");
        assert!(wire.get("tool_choice").is_none(), "{wire}");
        // Model parse + label; settings win
        // over v1 options; sibling keys warn.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"responseFormat": "text", "toolChoice": "none"},
                    "settings": {"responseFormat": "json", "toolChoice": "required",
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.response_format.as_deref(), Some("json"));
        assert_eq!(parsed.tool_choice.as_deref(), Some("required"));
        assert_eq!(
            parsed.label("acme-1").unwrap(),
            "acme-1 responseFormat json; toolChoice required"
        );
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        // Experiential Labs never receives
        // either default.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.response_format = Some("json".to_string());
        preset.tool_choice = Some("required".to_string());
        assert!(preset.response_format_for("acme-1").is_none());
        assert!(preset.tool_choice_for("acme-1").is_none());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.response_format_for("acme-1").is_none());
        assert!(guarded.tool_choice_for("acme-1").is_none());
        let wire = guarded.body_for(&request);
        assert!(wire.get("response_format").is_none(), "{wire}");
        assert_eq!(wire["tool_choice"], json!("auto"));
    }

    #[test]
    fn settings_specific_tool_choice_applies_safely() {
        // Round 340: provider/model specific-tool
        // toolChoice (AI-SDK and Chat shapes)
        // forces that tool only on a turn's
        // opening call and only when it is
        // actually offered; after tool results
        // auto returns (no forced loop), an
        // absent/withheld tool is never
        // resurrected, explicit turn sampling
        // wins, labels/Debug name `tool` only
        // (never the tool name), junk shapes
        // warn un-echoed, a higher string layer
        // clears a lower name, Experiential
        // never.
        for shape in [
            json!({"toolChoice": {"type": "tool", "toolName": "sekrit_tool"}}),
            json!({"tool_choice": {"type": "function",
                                    "function": {"name": "sekrit_tool"}}}),
        ] {
            let (value, name, problems) = parse_settings_tool_choice(shape.as_object().unwrap());
            assert_eq!(value.as_deref(), Some("tool"));
            assert_eq!(name.as_deref(), Some("sekrit_tool"));
            assert!(problems.is_empty());
        }
        for junk in [
            json!({"toolChoice": {"type": "tool", "toolName": "sekrit tool"}}),
            json!({"toolChoice": {"type": "tool", "toolName": "sekrit_tool", "x": 1}}),
            json!({"toolChoice": {"type": "function",
                                   "function": {"name": "sekrit_tool", "x": 1}}}),
            json!({"toolChoice": {"type": "tool"}}),
            json!({"toolChoice": "tool"}),
        ] {
            let (value, name, problems) = parse_settings_tool_choice(junk.as_object().unwrap());
            assert!(value.is_none() && name.is_none(), "{junk}");
            assert!(!problems.join(" ").contains("sekrit"), "{problems:?}");
        }
        let tools = vec![
            json!({"type": "function", "function": {"name": "sekrit_tool"}}),
            json!({"type": "function", "function": {"name": "read"}}),
        ];
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                tool_choice: Some("tool".to_string()),
                tool_choice_name: Some("sekrit_tool".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        assert_eq!(
            metadata["acme-1"].label("acme-1").unwrap(),
            "acme-1 toolChoice tool"
        );
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_tool_choice_default(Some("none"), None)
            .with_model_metadata(&metadata);
        // Opening call, tool offered: forced.
        let opening = ChatRequest::new("acme-1", vec![Message::user("hi")]).tools(tools.clone());
        let wire = client.body_for(&opening);
        assert_eq!(
            wire["tool_choice"],
            json!({"type": "function", "function": {"name": "sekrit_tool"}})
        );
        // After a tool result: auto returns.
        let follow = ChatRequest::new(
            "acme-1",
            vec![Message::user("hi"), Message::tool("call_1", "done")],
        )
        .tools(tools.clone());
        assert_eq!(client.body_for(&follow)["tool_choice"], json!("auto"));
        // Named tool not offered: auto, never
        // resurrected.
        let absent = ChatRequest::new("acme-1", vec![Message::user("hi")]).tools(vec![
            json!({"type": "function", "function": {"name": "read"}}),
        ]);
        let wire = client.body_for(&absent);
        assert_eq!(wire["tool_choice"], json!("auto"));
        assert_eq!(wire["tools"].as_array().unwrap().len(), 1);
        // Explicit turn sampling wins; no
        // tools sends nothing.
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .tools(tools.clone())
            .tool_choice(ToolChoice::None);
        assert_eq!(client.body_for(&explicit)["tool_choice"], json!("none"));
        let no_tools = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        assert!(client.body_for(&no_tools).get("tool_choice").is_none());
        // Provider-level specific tool; a
        // model string choice clears it.
        let provider_client = OpenAiClient::new("https://llm.example/v1", None)
            .with_tool_choice_default(Some("tool"), Some("sekrit_tool"));
        assert_eq!(
            provider_client.body_for(&opening)["tool_choice"],
            json!({"type": "function", "function": {"name": "sekrit_tool"}})
        );
        let cleared: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                tool_choice: Some("auto".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let wire = provider_client
            .with_model_metadata(&cleared)
            .body_for(&opening);
        assert_eq!(wire["tool_choice"], json!("auto"));
        // Model parse: settings object wins
        // over v1 options string; label only.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"toolChoice": "none"},
                    "settings": {"toolChoice": {"type": "tool",
                                                 "toolName": "sekrit_tool"},
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.tool_choice.as_deref(), Some("tool"));
        assert_eq!(parsed.tool_choice_name.as_deref(), Some("sekrit_tool"));
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 toolChoice tool");
        assert!(!warnings.join(" ").contains("sekrit_tool"));
        // Overlay: a higher string choice
        // clears a lower name.
        let mut layered = parsed.clone();
        layered.overlay(&ModelMetadata {
            tool_choice: Some("none".to_string()),
            ..Default::default()
        });
        assert_eq!(layered.tool_choice.as_deref(), Some("none"));
        assert!(layered.tool_choice_name.is_none());
        // Experiential Labs never; Debug and
        // labels never carry the name.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.tool_choice = Some("tool".to_string());
        preset.tool_choice_name = Some("sekrit_tool".to_string());
        assert!(preset.tool_choice_for("acme-1").is_none());
        assert!(!format!("{preset:?}").contains("sekrit_tool"));
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert_eq!(guarded.body_for(&opening)["tool_choice"], json!("auto"));
    }

    #[test]
    fn settings_response_schema_applies_provider_model() {
        // Round 339: provider/model
        // settings.responseFormat json_schema
        // object (v1 options.* too) sent as
        // the exact Chat response_format only
        // when the turn set none, model wins
        // over provider, explicit turn and a
        // configured body.response_format win,
        // internal prose jobs suppress it,
        // labels name json_schema only (never
        // the schema/name/description), junk
        // shapes warn un-echoed, a higher
        // text layer clears a lower schema,
        // Experiential never.
        let schema = json!({"type": "json_schema", "json_schema": {
            "name": "sekrit-name", "description": "sekrit-desc", "strict": true,
            "schema": {"type": "object",
                       "properties": {"answer": {"type": "string"}},
                       "required": ["answer"], "additionalProperties": false}}});
        let (value, parsed_schema, problems) =
            parse_settings_response_format(json!({"responseFormat": schema}).as_object().unwrap());
        assert_eq!(value.as_deref(), Some("json_schema"));
        assert_eq!(parsed_schema.as_ref(), Some(&schema));
        assert!(problems.is_empty());
        for junk in [
            // External $ref: endpoint fetch
            // of an unvetted document.
            json!({"responseFormat": {"type": "json_schema", "json_schema": {
                "name": "x", "schema": {"$ref": "https://sekrit.example/s.json"}}}}),
            // Extra outer/inner keys.
            json!({"responseFormat": {"type": "json_schema", "sekrit": 1, "json_schema": {
                "name": "x", "schema": {"type": "object"}}}}),
            json!({"responseFormat": {"type": "json_schema", "json_schema": {
                "name": "x", "sekrit": 1, "schema": {"type": "object"}}}}),
            // Bad name / strict / schema type.
            json!({"responseFormat": {"type": "json_schema", "json_schema": {
                "name": "sekrit name!", "schema": {"type": "object"}}}}),
            json!({"responseFormat": {"type": "json_schema", "json_schema": {
                "name": "x", "strict": "sekrit", "schema": {"type": "object"}}}}),
            json!({"responseFormat": {"type": "json_schema", "json_schema": {
                "name": "x", "schema": "sekrit"}}}),
        ] {
            let (value, parsed_schema, problems) =
                parse_settings_response_format(junk.as_object().unwrap());
            assert!(value.is_none() && parsed_schema.is_none());
            assert!(!problems.join(" ").contains("sekrit"), "{problems:?}");
        }
        // Oversized schema warns, applies nothing.
        let big = json!({"type": "json_schema", "json_schema": {
            "name": "x", "schema": {"type": "object",
                "description": "s".repeat(MAX_RESPONSE_SCHEMA_BYTES)}}});
        assert!(!usable_response_schema(&big));
        // Local fragment $ref is fine.
        let local = json!({"type": "json_schema", "json_schema": {
            "name": "x", "schema": {"$ref": "#/$defs/thing",
                "$defs": {"thing": {"type": "object"}}}}});
        assert!(usable_response_schema(&local));

        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                response_format: Some("json_schema".to_string()),
                response_schema: Some(schema.clone()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_response_format_default(Some("text"), None)
            .with_model_metadata(&metadata);
        // Model schema wins over provider text.
        assert_eq!(client.body_for(&request)["response_format"], schema);
        // Provider schema applies to other models.
        let provider_client = OpenAiClient::new("https://llm.example/v1", None)
            .with_response_format_default(Some("json_schema"), Some(&schema));
        let other = ChatRequest::new("other", vec![Message::user("hi")]);
        assert_eq!(provider_client.body_for(&other)["response_format"], schema);
        // Explicit turn format wins.
        let explicit = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .response_format(ResponseFormat::Text);
        assert_eq!(
            client.body_for(&explicit)["response_format"],
            json!({"type": "text"})
        );
        // Configured body.response_format wins.
        let body: BTreeMap<String, Value> =
            [("response_format".to_string(), json!({"type": "text"}))]
                .into_iter()
                .collect();
        let wire = OpenAiClient::new("https://llm.example/v1", None)
            .with_response_format_default(Some("json_schema"), Some(&schema))
            .with_body(&body)
            .body_for(&request);
        assert_eq!(wire["response_format"], json!({"type": "text"}));
        // Internal prose jobs suppress it.
        let prose = ChatRequest::new("acme-1", vec![Message::user("hi")])
            .suppress_response_format_default();
        assert!(client.body_for(&prose).get("response_format").is_none());
        // Unpaired halves apply nothing.
        let unpaired = OpenAiClient::new("https://llm.example/v1", None)
            .with_response_format_default(Some("json_schema"), None);
        assert!(unpaired.body_for(&request).get("response_format").is_none());
        let stray = OpenAiClient::new("https://llm.example/v1", None)
            .with_response_format_default(Some("text"), Some(&schema));
        assert!(stray.body_for(&request).get("response_format").is_none());

        // Model parse + label: settings schema
        // wins over v1 options text; label and
        // warnings never echo schema content.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"options": {"responseFormat": "text"},
                    "settings": {"responseFormat": schema,
                                 "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.response_format.as_deref(), Some("json_schema"));
        assert_eq!(parsed.response_schema.as_ref(), Some(&schema));
        let label = parsed.label("acme-1").unwrap();
        assert_eq!(label, "acme-1 responseFormat json_schema");
        assert!(!label.contains("sekrit"), "{label}");
        assert!(!warnings.join(" ").contains("sekrit"), "{warnings:?}");
        // A higher text layer clears the schema.
        let mut layered = parsed.clone();
        layered.overlay(&ModelMetadata {
            response_format: Some("text".to_string()),
            ..Default::default()
        });
        assert_eq!(layered.response_format.as_deref(), Some("text"));
        assert!(layered.response_schema.is_none());
        // Sanitized drops an unpaired label.
        let bad = ModelMetadata {
            response_format: Some("json_schema".to_string()),
            ..Default::default()
        };
        assert!(bad.sanitized().is_none());

        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.response_format = Some("json_schema".to_string());
        preset.response_schema = Some(schema);
        assert!(preset.response_format_for("acme-1").is_none());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.response_format_for("acme-1").is_none());
        assert!(guarded.body_for(&request).get("response_format").is_none());
        assert!(!format!("{preset:?}").contains("sekrit"));
    }

    #[test]
    fn settings_encoding_applies_provider_model_variant() {
        // Round 323: provider/model/variant
        // settings.encoding, most specific wins
        // (none included); unset/none plain and
        // byte-identical; gzip really compresses;
        // zstd is a valid stored frame; junk
        // warns un-echoed; Experiential never.
        let (encoding, problems) =
            parse_settings_encoding(json!({"encoding": "gzip"}).as_object().unwrap());
        assert_eq!(encoding.as_deref(), Some("gzip"));
        assert!(problems.is_empty());
        let (junk, problems) =
            parse_settings_encoding(json!({"encoding": "sekrit"}).as_object().unwrap());
        assert!(junk.is_none());
        assert!(!problems.join(" ").contains("sekrit"));
        assert!(!usable_encoding("GZIP"));
        assert!(usable_encoding("none"));

        let body = br#"{"model":"acme-1","messages":[{"role":"user","content":"hello hello hello hello hello hello hello hello"}]}"#;
        let (plain, header) = encode_request_body(None, body);
        assert_eq!(plain, body);
        assert!(header.is_none());
        let (plain, header) = encode_request_body(Some("none"), body);
        assert_eq!(plain, body);
        assert!(header.is_none());
        let (gz, header) = encode_request_body(Some("gzip"), body);
        assert_eq!(header, Some("gzip"));
        assert_eq!(&gz[..3], &[0x1f, 0x8b, 8]);
        assert!(gz.len() < body.len(), "{} !< {}", gz.len(), body.len());
        assert_eq!(
            u32::from_le_bytes(gz[gz.len() - 8..gz.len() - 4].try_into().unwrap()),
            crc32(body)
        );
        assert_eq!(
            u32::from_le_bytes(gz[gz.len() - 4..].try_into().unwrap()),
            body.len() as u32
        );
        // Empty and incompressible bodies still
        // produce a member (stored literals).
        let (gz_empty, _) = encode_request_body(Some("gzip"), b"");
        assert_eq!(&gz_empty[..3], &[0x1f, 0x8b, 8]);
        assert_eq!(&gz_empty[gz_empty.len() - 8..], &[0; 8]);
        let (zst, header) = encode_request_body(Some("zstd"), b"hello");
        assert_eq!(header, Some("zstd"));
        assert_eq!(
            zst,
            [
                0x28, 0xb5, 0x2f, 0xfd, 0x80, 0x68, 5, 0, 0, 0, 0x29, 0, 0, b'h', b'e', b'l', b'l',
                b'o'
            ]
        );
        let (zst_empty, _) = encode_request_body(Some("zstd"), b"");
        assert_eq!(zst_empty.len(), 13);
        assert_eq!(zst_empty[10], 1);

        // Precedence: variant none beats model
        // zstd beats provider gzip.
        let metadata: BTreeMap<String, ModelMetadata> = [(
            "acme-1".to_string(),
            ModelMetadata {
                encoding: Some("zstd".to_string()),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect();
        let variant_request: BTreeMap<String, BTreeMap<String, ModelRequestConfig>> = [(
            "acme-1".to_string(),
            [(
                "deep".to_string(),
                ModelRequestConfig {
                    encoding: Some("none".to_string()),
                    ..Default::default()
                },
            )]
            .into_iter()
            .collect(),
        )]
        .into_iter()
        .collect();
        let client = OpenAiClient::new("https://llm.example/v1", None)
            .with_encoding(Some("gzip"))
            .with_model_metadata(&metadata)
            .with_variant_request(&variant_request);
        assert_eq!(client.encoding_for("acme-1", None), Some("zstd"));
        assert_eq!(client.encoding_for("acme-1", Some("deep")), Some("none"));
        assert_eq!(client.encoding_for("other", None), Some("gzip"));
        let mut request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        request.variant = Some("deep".to_string());
        let (wire, header) = client.encoded_body(&request, &client.body_for(&request));
        assert!(header.is_none());
        assert!(wire.starts_with(b"{"));
        // Model parse + label; sibling keys warn.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"settings": {"encoding": "zstd", "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.encoding.as_deref(), Some("zstd"));
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 encoding zstd");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.encoding = Some("gzip".to_string());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.encoding_for("acme-1", None).is_none());
        let (_, header) = guarded.encoded_body(&request, &guarded.body_for(&request));
        assert!(header.is_none());
    }

    #[test]
    fn settings_transport_applies_http_websocket_falls_back() {
        // Round 324: provider settings.transport
        // — http applies exactly (wire
        // byte-identical), websocket is carried
        // with the fallback warning and still
        // sends HTTP, junk warns un-echoed,
        // model-level spelling still warns,
        // Experiential never takes it.
        let (transport, problems) =
            parse_settings_transport(json!({"transport": "http"}).as_object().unwrap());
        assert_eq!(transport.as_deref(), Some("http"));
        assert!(problems.is_empty());
        let (transport, problems) =
            parse_settings_transport(json!({"transport": "websocket"}).as_object().unwrap());
        assert_eq!(transport.as_deref(), Some("websocket"));
        assert!(
            problems.join(" ").contains("fall back to HTTP"),
            "{problems:?}"
        );
        let (junk, problems) =
            parse_settings_transport(json!({"transport": "sekrit"}).as_object().unwrap());
        assert!(junk.is_none());
        assert!(!problems.join(" ").contains("sekrit"));
        assert!(!usable_transport("HTTP"));
        assert!(usable_transport("websocket"));

        let request = ChatRequest::new("acme-1", vec![Message::user("hi")]);
        let plain = OpenAiClient::new("https://llm.example/v1", None);
        let plain_body = plain.body_for(&request);
        for value in ["http", "websocket"] {
            let client =
                OpenAiClient::new("https://llm.example/v1", None).with_transport(Some(value));
            assert_eq!(client.transport(), Some(value));
            assert_eq!(client.body_for(&request), plain_body);
            let (wire, header) = client.encoded_body(&request, &client.body_for(&request));
            assert!(header.is_none());
            assert!(wire.starts_with(b"{"));
        }
        // Model-level transport is not a
        // documented spelling: warns, applies
        // nothing.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"settings": {"transport": "websocket"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert!(parsed.is_empty());
        assert!(
            warnings
                .join(" ")
                .contains("settings.transport is not applied"),
            "{warnings:?}"
        );
        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.transport = Some("websocket".to_string());
        let guarded = OpenAiClient::from_preset(&preset, Some("key"));
        assert!(guarded.transport().is_none());
    }

    #[test]
    fn settings_compaction_summary_exact_native_falls_back() {
        // Round 325: provider/model
        // settings.compaction.type — summary
        // applies exactly (local summary),
        // native is carried with the fallback
        // warning and never sent anywhere, junk
        // warns un-echoed, model wins over
        // provider, Experiential never takes it.
        let (kind, problems) = parse_settings_compaction(
            json!({"compaction": {"type": "summary"}})
                .as_object()
                .unwrap(),
        );
        assert_eq!(kind.as_deref(), Some("summary"));
        assert!(problems.is_empty());
        let (kind, problems) = parse_settings_compaction(
            json!({"compaction": {"type": "native"}})
                .as_object()
                .unwrap(),
        );
        assert_eq!(kind.as_deref(), Some("native"));
        assert!(
            problems
                .join(" ")
                .contains("falls back to the local summary"),
            "{problems:?}"
        );
        for junk in [
            json!({"compaction": {"type": "sekrit"}}),
            json!({"compaction": {"type": "Native"}}),
            json!({"compaction": {"type": 7}}),
            json!({"compaction": {}}),
            json!({"compaction": "native"}),
        ] {
            let (kind, problems) = parse_settings_compaction(junk.as_object().unwrap());
            assert!(kind.is_none(), "{junk}");
            assert!(!problems.is_empty(), "{junk}");
            assert!(!problems.join(" ").contains("sekrit"), "{problems:?}");
        }
        // Unknown sibling keys warn by name.
        let (kind, problems) = parse_settings_compaction(
            json!({"compaction": {"type": "summary", "sekritKey": 1}})
                .as_object()
                .unwrap(),
        );
        assert_eq!(kind.as_deref(), Some("summary"));
        assert!(
            problems.join(" ").contains("settings.compaction.sekritKey"),
            "{problems:?}"
        );
        assert!(!usable_compaction_type("SUMMARY"));
        assert_eq!(compaction_type_label(Some("summary")), "summary");
        assert_eq!(
            compaction_type_label(Some("native")),
            "native (falls back to summary)"
        );
        assert_eq!(compaction_type_label(Some("sekrit")), "");
        assert_eq!(compaction_type_label(None), "");
        // Model parse + label; sibling settings
        // keys still warn.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"settings": {"compaction": {"type": "summary"},
                                  "reasoningSummary": "sekrit"}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(parsed.compaction_type.as_deref(), Some("summary"));
        assert_eq!(parsed.label("acme-1").unwrap(), "acme-1 compaction summary");
        let joined = warnings.join(" ");
        assert!(
            joined.contains("settings.reasoningSummary is not applied"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        // Model wins over provider; unset model
        // takes the provider type.
        let mut preset = ProviderPreset::custom("https://llm.example/v1", None);
        preset.compaction_type = Some("native".to_string());
        preset.model_metadata.insert("acme-1".to_string(), parsed);
        assert_eq!(preset.compaction_type_for("acme-1"), Some("summary"));
        assert_eq!(preset.compaction_type_for("other"), Some("native"));
        // Experiential Labs never receives it.
        let mut preset = preset_by_id(EXPERIENTIAL_LABS_PRESET_ID).unwrap();
        preset.compaction_type = Some("native".to_string());
        assert!(preset
            .compaction_type_for(EXPERIENTIAL_LABS_MODEL_ID)
            .is_none());
        assert_eq!(preset.models[0].context, Some(655_360));
        assert_eq!(preset.models[0].max_output_tokens, Some(128_000));
    }

    /// Round 309 fake provider: one handler per
    /// connection, in order. Reads the request, then
    /// the handler writes (or delays) the response.
    type DelayHandler = Box<dyn FnOnce(&mut std::net::TcpStream) + Send>;

    fn delay_server(handlers: Vec<DelayHandler>) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for handler in handlers {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                // One thread per connection: a sleeping
                // first handler must not block the
                // retry's connection behind it.
                std::thread::spawn(move || {
                    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 4096];
                    let header_end = loop {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break pos + 4;
                        }
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => buf.extend_from_slice(&chunk[..n]),
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                    let content_length: usize = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse().ok())
                        })
                        .unwrap_or(0);
                    while buf.len() < header_end + content_length {
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => buf.extend_from_slice(&chunk[..n]),
                        }
                    }
                    handler(&mut stream);
                    let _ = stream.flush();
                });
            }
        });
        format!("http://{addr}/v1")
    }

    fn chat_json_body() -> String {
        json!({"choices": [{"message": {"role": "assistant", "content": "hi"},
                            "finish_reason": "stop"}]})
        .to_string()
    }

    fn write_response(stream: &mut std::net::TcpStream, content_type: &str, body: &str) {
        use std::io::Write;
        let _ = stream.write_all(
            format!(
                "HTTP/1.1 200 OK\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
    }

    #[tokio::test]
    async fn provider_timeouts_enforced_by_name() {
        // Round 309: header, chunk and total limits
        // each fire by name against a delaying fake
        // provider; `false` disables its limit. The
        // delays (1.5s) sit far past the limits
        // (100-200ms) so CI jitter cannot flip them.
        let request = || ChatRequest::new("m", vec![Message::user("hi")]);

        // headerTimeout: headers never arrive in time.
        let base = delay_server(vec![Box::new(|stream| {
            std::thread::sleep(Duration::from_millis(1500));
            write_response(stream, "application/json", &chat_json_body());
        })]);
        let client = OpenAiClient::new(base, None).with_timeouts(ProviderTimeouts {
            header_timeout: Some(ProviderTimeout::Ms(100)),
            ..Default::default()
        });
        let err = client.chat(&request()).await.unwrap_err().to_string();
        assert!(err.contains("headerTimeout 100ms"), "{err}");

        // chunkTimeout: first SSE chunk, then silence.
        let first = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n";
        let rest = "data: [DONE]\n\n";
        let base = delay_server(vec![Box::new(move |stream| {
            use std::io::Write;
            let _ = stream.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{first}",
                    first.len() + rest.len()
                )
                .as_bytes(),
            );
            let _ = stream.flush();
            std::thread::sleep(Duration::from_millis(1500));
            let _ = stream.write_all(rest.as_bytes());
        })]);
        let client = OpenAiClient::new(base, None).with_timeouts(ProviderTimeouts {
            chunk_timeout: Some(ProviderTimeout::Ms(100)),
            ..Default::default()
        });
        let mut events = Vec::new();
        let err = client
            .chat_stream(&request(), |event| events.push(format!("{event:?}")))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("chunkTimeout 100ms"), "{err}");
        assert!(
            events.iter().any(|e| e.contains("chunkTimeout")),
            "{events:?}"
        );

        // timeout (total): headers + partial body,
        // chunk limit disabled — the whole-request
        // bound still fires, named as `timeout`.
        let body = chat_json_body();
        let (head, tail) = body.split_at(body.len() / 2);
        let (head, tail, total_len) = (head.to_string(), tail.to_string(), body.len());
        let base = delay_server(vec![Box::new(move |stream| {
            use std::io::Write;
            let _ = stream.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {total_len}\r\nconnection: close\r\n\r\n{head}"
                )
                .as_bytes(),
            );
            let _ = stream.flush();
            std::thread::sleep(Duration::from_millis(1500));
            let _ = stream.write_all(tail.as_bytes());
        })]);
        let client = OpenAiClient::new(base, None).with_timeouts(ProviderTimeouts {
            timeout: Some(ProviderTimeout::Ms(200)),
            chunk_timeout: Some(ProviderTimeout::Disabled),
            ..Default::default()
        });
        let err = client.chat(&request()).await.unwrap_err().to_string();
        assert!(err.contains("timeout 200ms"), "{err}");

        // headerTimeout: false — a slow-but-arriving
        // response succeeds (false is off, not zero).
        let base = delay_server(vec![Box::new(|stream| {
            std::thread::sleep(Duration::from_millis(300));
            write_response(stream, "application/json", &chat_json_body());
        })]);
        let client = OpenAiClient::new(base, None).with_timeouts(ProviderTimeouts {
            header_timeout: Some(ProviderTimeout::Disabled),
            chunk_timeout: Some(ProviderTimeout::Disabled),
            ..Default::default()
        });
        let message = client.chat(&request()).await.unwrap();
        assert_eq!(message.content, "hi");
    }

    #[tokio::test]
    async fn provider_header_timeout_retries_before_stream() {
        // Round 309: a header timeout under an opted-in
        // retry policy retries (no output exists yet)
        // and the second attempt succeeds.
        let base = delay_server(vec![
            Box::new(|stream| {
                std::thread::sleep(Duration::from_millis(1500));
                write_response(stream, "application/json", &chat_json_body());
            }),
            Box::new(|stream| {
                write_response(stream, "application/json", &chat_json_body());
            }),
        ]);
        let client = OpenAiClient::new(base, None)
            .with_timeouts(ProviderTimeouts {
                header_timeout: Some(ProviderTimeout::Ms(100)),
                ..Default::default()
            })
            .with_retry_policy(RetryPolicy::with_delays(
                1,
                Duration::from_millis(1),
                Duration::from_millis(10),
            ));
        let message = client
            .chat(&ChatRequest::new("m", vec![Message::user("hi")]))
            .await
            .unwrap();
        assert_eq!(message.content, "hi");
    }

    #[test]
    fn cache_warming_disabled_exact_enabled_parked() {
        // Round 326: false applies exactly,
        // true/object is carried with the parked
        // warning (no billed request sent),
        // prompt never stored/echoed, junk and
        // interval>=duration warn un-echoed and
        // override nothing, model wins.
        let (warming, problems) = parse_warming_value(&json!(false), "warming", true);
        assert_eq!(warming.unwrap().label(), "disabled");
        assert!(problems.is_empty());
        let (warming, problems) = parse_warming_value(&json!(true), "warming", true);
        assert_eq!(
            warming.unwrap().label(),
            "enabled (not applied \u{2014} no warming requests sent)"
        );
        assert!(problems.join(" ").contains("billed and parked"));
        let (warming, problems) = parse_warming_value(
            &json!({"prompt": "sekrit-prompt", "interval": "4.5m",
                    "duration": "30m"}),
            "warming",
            true,
        );
        let warming = warming.unwrap();
        assert_eq!(warming.interval.as_deref(), Some("4.5m"));
        assert!(warming.label().contains("interval 4.5m, duration 30m"));
        assert!(!format!("{warming:?}").contains("sekrit"));
        assert!(!problems.join(" ").contains("sekrit"));
        // Provider/model objects take no prompt.
        let (_, problems) = parse_warming_value(
            &json!({"prompt": "sekrit-prompt"}),
            "settings.cache.warming",
            false,
        );
        assert!(problems
            .join(" ")
            .contains("settings.cache.warming.prompt is not applied"));
        for junk in [
            json!("sekrit"),
            json!(7),
            json!({"interval": "30m", "duration": "30m"}),
            json!({"interval": "sekrit"}),
        ] {
            let (warming, problems) = parse_warming_value(&junk, "warming", true);
            if junk.get("interval").and_then(Value::as_str) == Some("sekrit") {
                // Unusable field drops, object stands.
                assert!(warming.is_some());
            } else {
                assert!(warming.is_none(), "{junk}");
            }
            assert!(!problems.join(" ").contains("sekrit"), "{problems:?}");
        }
        assert!(usable_warming_duration("4.5m"));
        assert!(!usable_warming_duration("0m"));
        assert!(!usable_warming_duration("-5m"));
        // Model parse + label.
        let mut warnings = Vec::new();
        let parsed = parse_model_metadata(
            &json!({"settings": {"cache": {"ttl": "5m", "warming": false}}}),
            "user",
            "acme",
            "acme-1",
            &mut warnings,
        );
        assert_eq!(
            parsed.label("acme-1").unwrap(),
            "acme-1 cache ttl 5m; cache warming disabled"
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        // Variant spelling still warns not applied.
        let (_, problems) =
            parse_cache_ttl(json!({"cache": {"warming": true}}).as_object().unwrap());
        assert!(problems
            .join(" ")
            .contains("settings.cache.warming is not applied"));
    }

    #[test]
    fn resolve_headers_substitutes_and_drops_reserved() {
        // Round 226: configured headers resolve
        // `{env:…}`, reserved/malformed/unset drop,
        // and a client built from a preset carries
        // names only in Debug.
        let headers: BTreeMap<String, String> = [
            ("Authorization".to_string(), "Bearer nope".to_string()),
            ("X-Missing".to_string(), "{env:NOPE}".to_string()),
            ("X-Team".to_string(), "blue".to_string()),
            ("X-Token".to_string(), "{env:TEAM_TOKEN}".to_string()),
        ]
        .into_iter()
        .collect();
        let env = |name: &str| (name == "TEAM_TOKEN").then(|| "tok-secret".to_string());
        assert_eq!(
            resolve_headers(&headers, &env),
            vec![
                ("X-Team".to_string(), "blue".to_string()),
                ("X-Token".to_string(), "tok-secret".to_string()),
            ]
        );
        let mut preset = preset_by_id("openrouter").unwrap();
        preset.headers = headers;
        let client = OpenAiClient::from_preset(&preset, Some("key"));
        // TEAM_TOKEN is not set in the test env, so
        // only the literal header survives here.
        assert!(client.header_names().contains(&"X-Team"));
        assert!(!client.header_names().contains(&"Authorization"));
        assert!(!format!("{client:?}").contains("blue"));
    }

    #[test]
    fn presets_cover_required_providers() {
        let all = presets();
        let zen = preset_by_id("opencode-zen").unwrap();
        assert_eq!(zen.base_url, "https://opencode.ai/zen/v1");
        let inferway = preset_by_id("inferway").unwrap();
        assert_eq!(inferway.base_url, "https://api.inferway.ai/v1");
        let inferway_models = models_for(&inferway);
        let ids: Vec<&str> = inferway_models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "qwen/qwen4-35b-a3b-uncensored",
                "inferway/qwen3.8-27b-uncensored"
            ]
        );
        assert!(models_for(&inferway).iter().all(|m| m.free));
        let labs = preset_by_id("uncensoredlabs").unwrap();
        assert_eq!(labs.base_url, "https://uncensoredlabs.dev/v1");
        assert_eq!(models_for(&labs)[0].id, "qwen4-35b-a3b-abliterated:free");
        assert!(models_for(&labs)[0].free);
        // Round 83: Experiential Labs free promo preset.
        let el = preset_by_id("experiential-labs").unwrap();
        assert_eq!(el.name, "Experiential Labs");
        assert_eq!(el.base_url, "https://api.experientiallabs.ai/v1");
        assert_eq!(el.api_key_env.as_deref(), Some("EXPERIENTIAL_LABS_API_KEY"));
        let el_models = models_for(&el);
        assert_eq!(el_models.len(), 1);
        assert_eq!(el_models[0].id, "deepseek-v4.1-flash-1214-uncensored:free");
        assert_eq!(
            el_models[0].name,
            "Experiential Labs DeepSeek V4.1 Flash 1214 Abliterated"
        );
        assert_eq!(el_models[0].provider, "experiential-labs");
        assert_eq!(el_models[0].context, Some(655_360));
        assert_eq!(el_models[0].max_output_tokens, Some(128_000));
        assert!(el_models[0].free);
        assert_eq!(el_models[0].input_price_per_million, Some(0.0));
        assert_eq!(el_models[0].output_price_per_million, Some(0.0));
        assert_eq!(
            preset_by_id("openrouter").unwrap().base_url,
            "https://openrouter.ai/api/v1"
        );
        assert!(all.iter().any(|p| p.id == "custom"));
        assert!(preset_by_id("nope").is_none());
    }

    #[test]
    fn api_key_resolution_prefers_explicit_then_env() {
        let preset = ProviderPreset {
            id: "t".into(),
            name: "T".into(),
            base_url: "https://example.invalid/v1".into(),
            api_key_env: Some("BOC_TEST_PROVIDER_KEY_XYZ".into()),
            models: vec![],
            api_key_env_fallbacks: Vec::new(),
            headers: BTreeMap::new(),
            timeouts: ProviderTimeouts::default(),
            set_cache_key: None,
            body: BTreeMap::new(),
            model_request: BTreeMap::new(),
            variant_request: BTreeMap::new(),
            model_wire_ids: BTreeMap::new(),
            model_metadata: BTreeMap::new(),
            compatibility: ProviderCompatibility::default(),
            cache_ttl: None,
            reasoning_effort: None,
            text_verbosity: None,
            service_tier: None,
            parallel_tool_calls: None,
            temperature: None,
            top_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            top_k: None,
            min_p: None,
            seed: None,
            max_tokens: None,
            stop_sequences: None,
            response_format: None,
            response_schema: None,
            tool_choice: None,
            tool_choice_name: None,
            encoding: None,
            transport: None,
            compaction_type: None,
            cache_warming: None,
        };
        std::env::remove_var("BOC_TEST_PROVIDER_KEY_XYZ");
        assert_eq!(resolve_api_key(&preset, None), None);
        assert_eq!(
            resolve_api_key(&preset, Some(" explicit ")).as_deref(),
            Some("explicit")
        );
        std::env::set_var("BOC_TEST_PROVIDER_KEY_XYZ", "from-env");
        assert_eq!(resolve_api_key(&preset, None).as_deref(), Some("from-env"));
        assert_eq!(
            resolve_api_key(&preset, Some("explicit")).as_deref(),
            Some("explicit")
        );
        std::env::remove_var("BOC_TEST_PROVIDER_KEY_XYZ");
    }

    #[test]
    fn api_key_env_fallback_chain_first_set_wins() {
        // Round 299: ordered env chain — blank primary
        // falls through, first set non-empty wins,
        // invalid/duplicate names never looked up,
        // explicit key still beats the whole chain.
        let preset = ProviderPreset {
            id: "t".into(),
            name: "T".into(),
            base_url: "https://example.invalid/v1".into(),
            api_key_env: Some("ACME_API_KEY".into()),
            api_key_env_fallbacks: vec![
                "ACME_FALLBACK_KEY".into(),
                "ACME_API_KEY".into(),
                "not a name!".into(),
                "ACME_LAST_KEY".into(),
            ],
            models: vec![],
            headers: BTreeMap::new(),
            timeouts: ProviderTimeouts::default(),
            set_cache_key: None,
            body: BTreeMap::new(),
            model_request: BTreeMap::new(),
            variant_request: BTreeMap::new(),
            model_wire_ids: BTreeMap::new(),
            model_metadata: BTreeMap::new(),
            compatibility: ProviderCompatibility::default(),
            cache_ttl: None,
            reasoning_effort: None,
            text_verbosity: None,
            service_tier: None,
            parallel_tool_calls: None,
            temperature: None,
            top_p: None,
            frequency_penalty: None,
            presence_penalty: None,
            top_k: None,
            min_p: None,
            seed: None,
            max_tokens: None,
            stop_sequences: None,
            response_format: None,
            response_schema: None,
            tool_choice: None,
            tool_choice_name: None,
            encoding: None,
            transport: None,
            compaction_type: None,
            cache_warming: None,
        };
        assert_eq!(
            preset.api_key_env_chain(),
            vec!["ACME_API_KEY", "ACME_FALLBACK_KEY", "ACME_LAST_KEY"]
        );
        let env = |name: &str| match name {
            "ACME_API_KEY" => Some("   ".to_string()),
            "ACME_FALLBACK_KEY" => Some(" fallback-secret ".to_string()),
            "ACME_LAST_KEY" => Some("last-secret".to_string()),
            _ => None,
        };
        let (name, key) = resolve_api_key_with_env(&preset, None, &env).unwrap();
        assert_eq!(name, Some("ACME_FALLBACK_KEY"));
        assert_eq!(key, "fallback-secret");
        let (name, key) = resolve_api_key_with_env(&preset, Some("explicit"), &env).unwrap();
        assert_eq!(name, None);
        assert_eq!(key, "explicit");
        assert!(resolve_api_key_with_env(&preset, None, &|_| None).is_none());
        // Config resolution carries the chain, and
        // fallbacks without a primary promote in order.
        use crate::config::{AppConfig, ProviderConfig};
        let config = AppConfig {
            providers: vec![ProviderConfig {
                id: "acme".into(),
                base_url: Some("https://api.acme.example/v1".into()),
                api_key_env_fallbacks: vec!["ACME_API_KEY".into(), "ACME_FALLBACK_KEY".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let resolved = resolve_provider(&config, "acme").unwrap();
        assert_eq!(
            resolved.preset.api_key_env_chain(),
            vec!["ACME_API_KEY", "ACME_FALLBACK_KEY"]
        );
    }

    #[test]
    fn resolve_provider_applies_config_without_losing_builtin_facts() {
        use crate::config::{AppConfig, ProviderConfig};
        let config = AppConfig {
            providers: vec![
                // Built-in override: endpoint + key env change, but
                // the canonical name and known-free static models
                // (pricing depends on them) must survive.
                ProviderConfig {
                    id: "inferway".into(),
                    name: Some("Renamed".into()),
                    base_url: Some("https://proxy.example.com/v1/".into()),
                    api_key: Some("literal-secret".into()),
                    api_key_env: Some("MY_INFERWAY_KEY".into()),
                    models: vec!["someone/elses-model".into()],
                    headers: [("X-Team".to_string(), "blue".to_string())]
                        .into_iter()
                        .collect(),
                    ..Default::default()
                },
                // The configured custom endpoint.
                ProviderConfig {
                    id: "custom".into(),
                    name: Some("Local Qwen".into()),
                    base_url: Some("http://localhost:11434/v1".into()),
                    api_key_env: Some("LOCAL_KEY".into()),
                    models: vec!["qwen-local".into(), " qwen-local ".into(), "".into()],
                    ..Default::default()
                },
                // Config-only provider (e.g. imported), plus a
                // duplicate id that must collapse to the first.
                ProviderConfig {
                    id: "acme".into(),
                    name: Some("Acme".into()),
                    base_url: Some("https://api.acme.example/v1".into()),
                    models: vec!["acme-1".into()],
                    ..Default::default()
                },
                ProviderConfig {
                    id: "acme".into(),
                    base_url: Some("https://dupe.example/v1".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let inferway = resolve_provider(&config, "inferway").unwrap();
        assert!(inferway.configured && !inferway.config_only);
        assert_eq!(inferway.preset.name, "Inferway");
        // Round 226: configured headers apply even to a
        // built-in override.
        assert_eq!(
            inferway.preset.headers.get("X-Team").map(String::as_str),
            Some("blue")
        );
        assert_eq!(inferway.preset.base_url, "https://proxy.example.com/v1");
        assert_eq!(
            inferway.preset.api_key_env.as_deref(),
            Some("MY_INFERWAY_KEY")
        );
        assert!(inferway.preset.models.iter().all(|m| m.free));
        assert_eq!(inferway.literal_api_key.as_deref(), Some("literal-secret"));
        assert!(
            !format!("{inferway:?}").contains("literal-secret"),
            "Debug must redact the literal key"
        );

        let custom = resolve_provider(&config, "custom").unwrap();
        assert_eq!(custom.preset.name, "Local Qwen");
        assert_eq!(custom.preset.base_url, "http://localhost:11434/v1");
        assert_eq!(custom.preset.models.len(), 1, "deduped, empties dropped");
        assert!(
            !custom.preset.models[0].free,
            "config models: price unknown"
        );

        let acme = resolve_provider(&config, "acme").unwrap();
        assert!(acme.config_only && acme.configured);
        assert_eq!(acme.preset.base_url, "https://api.acme.example/v1");
        assert_eq!(acme.preset.models[0].provider, "acme");

        assert!(resolve_provider(&config, "nope").is_none());
        let all = resolved_providers(&config);
        let ids: Vec<&str> = all.iter().map(|r| r.preset.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "opencode-zen",
                "inferway",
                "uncensoredlabs",
                "experiential-labs",
                "openrouter",
                "custom",
                "acme"
            ]
        );
        // Unconfigured: built-ins only, custom has no endpoint yet.
        let bare = resolved_providers(&AppConfig::default());
        assert_eq!(bare.len(), 6);
        assert!(bare.iter().all(|r| !r.configured));
    }

    #[test]
    fn disabled_models_leave_builtin_and_config_lists() {
        // Round 295: `models.<id>.disabled` removes the
        // model from selection even for a built-in
        // preset whose static list otherwise survives
        // config overrides.
        use crate::config::{AppConfig, ProviderConfig};
        let builtin_model = presets()
            .into_iter()
            .find(|p| p.id == "inferway")
            .unwrap()
            .models[0]
            .id
            .clone();
        let config = AppConfig {
            providers: vec![
                ProviderConfig {
                    id: "inferway".into(),
                    disabled_models: vec![builtin_model.clone()],
                    ..Default::default()
                },
                ProviderConfig {
                    id: "acme".into(),
                    base_url: Some("https://api.acme.example/v1".into()),
                    models: vec!["a1".into(), "a-old".into()],
                    disabled_models: vec!["a-old".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let inferway = resolve_provider(&config, "inferway").unwrap();
        assert!(
            inferway.preset.models.iter().all(|m| m.id != builtin_model),
            "disabled built-in model still listed"
        );
        assert!(!inferway.preset.models.is_empty());
        let acme = resolve_provider(&config, "acme").unwrap();
        assert_eq!(
            acme.preset
                .models
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            ["a1"]
        );
    }

    #[test]
    fn endpoint_problem_refuses_unsafe_without_echoing_the_url() {
        assert!(endpoint_problem("https://api.example.com/v1").is_none());
        assert!(endpoint_problem("http://localhost:11434/v1").is_none());
        assert!(endpoint_problem("http://dev.localhost:8080/v1").is_none());
        assert!(endpoint_problem("http://127.0.0.1:11434/v1").is_none());
        assert!(endpoint_problem("http://[::1]:8080/v1").is_none());
        for bad in [
            "",
            "http://api.example.com/v1",
            "https://user:p4ss@api.example.com/v1",
            "https://api.example.com/v1?key=QUERYSECRET",
            "https://api.example.com/v1#frag",
            "ftp://api.example.com/v1",
            "not a url",
            "api.example.com/v1",
        ] {
            let problem = endpoint_problem(bad).unwrap_or_else(|| panic!("{bad} accepted"));
            for secret in ["p4ss", "QUERYSECRET"] {
                assert!(!problem.contains(secret), "{bad}: {problem}");
            }
        }
        assert!(endpoint_problem("").unwrap().contains("no base URL"));
        assert!(valid_api_key_env_name("ACME_API_KEY"));
        assert!(valid_api_key_env_name("_KEY2"));
        for bad in ["", "1KEY", "MY-KEY", "key with spaces", "sk-live-secret!"] {
            assert!(!valid_api_key_env_name(bad), "{bad}");
        }
    }

    #[test]
    fn request_wire_format_includes_tool_calls_and_results() {
        let assistant = Message {
            id: None,
            role: Role::Assistant,
            content: String::new(),
            tool_calls: vec![ToolCall {
                id: "call_1".into(),
                name: "read_file".into(),
                arguments: json!({"path": "a.txt"}),
            }],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        };
        let req = ChatRequest::new(
            "some-model",
            vec![
                Message::system("be brief"),
                Message::user("hi"),
                assistant,
                Message::tool("call_1", "file body"),
            ],
        )
        .tools(vec![
            json!({"type": "function", "function": {"name": "read_file"}}),
        ])
        .temperature(0.2);
        let body = req.to_json();
        assert_eq!(body["model"], "some-model");
        assert_eq!(body["stream"], false);
        assert_eq!(body["messages"][0]["role"], "system");
        let call = &body["messages"][2]["tool_calls"][0];
        assert_eq!(call["type"], "function");
        assert_eq!(call["function"]["name"], "read_file");
        // Arguments are a JSON *string* on the wire.
        assert_eq!(call["function"]["arguments"], "{\"path\":\"a.txt\"}");
        assert_eq!(body["messages"][3]["role"], "tool");
        assert_eq!(body["messages"][3]["tool_call_id"], "call_1");
        assert_eq!(body["tool_choice"], "auto");
    }

    #[test]
    fn user_images_become_vision_content_parts() {
        let png = crate::types::image_attachment_from_bytes(
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3],
            Some("shot.png"),
        )
        .unwrap();
        let wire = message_to_wire(&Message::user_with_images(
            "what is this?",
            vec![png.clone()],
        ));
        assert_eq!(wire["role"], "user");
        assert_eq!(wire["content"][0]["type"], "text");
        assert_eq!(wire["content"][0]["text"], "what is this?");
        assert_eq!(wire["content"][1]["type"], "image_url");
        let url = wire["content"][1]["image_url"]["url"].as_str().unwrap();
        assert!(url.starts_with("data:image/png;base64,"), "{url}");
        assert!(url.ends_with(&png.data_base64));
        // Image-only message: no empty text part.
        let wire = message_to_wire(&Message::user_with_images("", vec![png]));
        assert_eq!(wire["content"].as_array().unwrap().len(), 1);
        assert_eq!(wire["content"][0]["type"], "image_url");
        // No images: plain string content, exactly as before.
        assert_eq!(message_to_wire(&Message::user("hi"))["content"], "hi");
    }

    #[test]
    fn parse_non_streaming_response_with_tool_call() {
        let body = json!({
            "choices": [{"message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_9", "type": "function",
                    "function": {"name": "bash", "arguments": "{\"command\":\"ls\"}"}
                }]
            }}]
        });
        let msg = parse_chat_response(&body).unwrap();
        assert_eq!(msg.content, "");
        assert_eq!(msg.tool_calls.len(), 1);
        assert_eq!(msg.tool_calls[0].id, "call_9");
        assert_eq!(msg.tool_calls[0].arguments["command"], "ls");

        let err = parse_chat_response(&json!({"error": {"message": "bad key"}})).unwrap_err();
        assert!(err.to_string().contains("bad key"));
    }

    #[test]
    fn parse_non_streaming_response_keeps_reported_usage() {
        // Round 272: the usage object beside choices
        // is kept (job calls record it); absent or
        // partial usage stays absent/partial, never
        // invented zeroes.
        let body = json!({
            "choices": [{"message": {"role": "assistant", "content": "title"}}],
            "usage": {"prompt_tokens": 120, "completion_tokens": 8, "total_tokens": 128}
        });
        let (msg, usage) = parse_chat_response_with_usage(&body).unwrap();
        assert_eq!(msg.content, "title");
        assert_eq!(
            usage,
            Some(Usage {
                prompt_tokens: Some(120),
                completion_tokens: Some(8),
                total_tokens: Some(128),
                ..Default::default()
            })
        );
        let body = json!({"choices": [{"message": {"role": "assistant", "content": "x"}}]});
        assert_eq!(parse_chat_response_with_usage(&body).unwrap().1, None);
        let body = json!({
            "choices": [{"message": {"role": "assistant", "content": "x"}}],
            "usage": {"total_tokens": 42}
        });
        let usage = parse_chat_response_with_usage(&body).unwrap().1.unwrap();
        assert_eq!(usage.prompt_tokens, None);
        assert_eq!(usage.total_tokens, Some(42));
    }

    #[test]
    fn usage_split_spellings_and_inconsistent_reports() {
        // Round 287: nested OpenAI/OpenRouter details,
        // DeepSeek top-level hit tokens, Anthropic-shaped
        // proxy fields — recorded only as reported.
        let body = json!({
            "choices": [{"message": {"role": "assistant", "content": "x"}}],
            "usage": {"prompt_tokens": 1000, "completion_tokens": 200,
                      "total_tokens": 1200,
                      "prompt_tokens_details": {"cached_tokens": 640,
                                                "cache_write_tokens": 100},
                      "completion_tokens_details": {"reasoning_tokens": 150}}
        });
        let usage = parse_chat_response_with_usage(&body).unwrap().1.unwrap();
        assert_eq!(usage.cached_tokens, Some(640));
        assert_eq!(usage.cache_write_tokens, Some(100));
        assert_eq!(usage.reasoning_tokens, Some(150));
        // DeepSeek + Anthropic-shaped spellings.
        let usage = parse_usage(Some(&json!({
            "prompt_tokens": 500, "completion_tokens": 50,
            "prompt_cache_hit_tokens": 320,
            "cache_creation_input_tokens": 40,
            "reasoning_tokens": 30
        })))
        .unwrap();
        assert_eq!(usage.cached_tokens, Some(320));
        assert_eq!(usage.cache_write_tokens, Some(40));
        assert_eq!(usage.reasoning_tokens, Some(30));
        // Nested wins over a disagreeing top level.
        let usage = parse_usage(Some(&json!({
            "prompt_tokens": 500,
            "prompt_tokens_details": {"cached_tokens": 10},
            "prompt_cache_hit_tokens": 320
        })))
        .unwrap();
        assert_eq!(usage.cached_tokens, Some(10));
        // Absent stays absent; a reported 0 stays 0.
        let usage = parse_usage(Some(&json!({"prompt_tokens": 5}))).unwrap();
        assert_eq!(usage.cached_tokens, None);
        assert_eq!(usage.reasoning_tokens, None);
        let usage = parse_usage(Some(&json!({
            "prompt_tokens": 5,
            "prompt_tokens_details": {"cached_tokens": 0}
        })))
        .unwrap();
        assert_eq!(usage.cached_tokens, Some(0));
        // Inconsistent splits (over the parent total)
        // are dropped, not recorded over 100%; junk
        // types are ignored like the totals.
        let usage = parse_usage(Some(&json!({
            "prompt_tokens": 100, "completion_tokens": 10,
            "prompt_tokens_details": {"cached_tokens": 90,
                                      "cache_write_tokens": 20},
            "completion_tokens_details": {"reasoning_tokens": 11}
        })))
        .unwrap();
        assert_eq!(usage.cached_tokens, None);
        assert_eq!(usage.cache_write_tokens, None);
        assert_eq!(usage.reasoning_tokens, None);
        let usage = parse_usage(Some(&json!({
            "prompt_tokens": 100,
            "prompt_tokens_details": {"cached_tokens": "many"}
        })))
        .unwrap();
        assert_eq!(usage.cached_tokens, None);
        // No parent total: the split stands as reported.
        let usage = parse_usage(Some(&json!({
            "prompt_tokens_details": {"cached_tokens": 42}
        })))
        .unwrap();
        assert_eq!(usage.cached_tokens, Some(42));
        // R10-04: u64 counts above i64::MAX were cast to i64 on storage,
        // wrapping negative. Provider-reported counts are clamped to the
        // storable range before any cast so one hostile response cannot
        // poison usage totals with negative numbers.
        let cap = i64::MAX as u64;
        let usage = parse_usage(Some(&json!({
            "prompt_tokens": u64::MAX,
            "completion_tokens": u64::MAX,
            "total_tokens": u64::MAX,
            "prompt_tokens_details": {"cached_tokens": u64::MAX},
            "completion_tokens_details": {"reasoning_tokens": u64::MAX}
        })))
        .unwrap();
        assert_eq!(usage.prompt_tokens, Some(cap));
        assert_eq!(usage.completion_tokens, Some(cap));
        assert_eq!(usage.total_tokens, Some(cap));
        assert_eq!(usage.cached_tokens, Some(cap));
        assert_eq!(usage.reasoning_tokens, Some(cap));
    }

    #[test]
    fn reasoning_is_kept_on_the_message_but_never_sent_back() {
        // Round 87: streaming fragments accumulate onto the
        // stored message (they used to be dropped at finish),
        // a non-streaming body keeps its reasoning too, blank
        // reasoning stores nothing, and the wire form omits it
        // either way — history goes out as before.
        let mut parser = SseStreamParser::new();
        parser
            .feed(concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"first \"}}]}\n",
                "data: {\"choices\":[{\"delta\":{\"reasoning\":\"second\",\"content\":\"answer\"}}]}\n",
                "data: [DONE]\n",
            ))
            .unwrap();
        let msg = parser.finish().unwrap();
        assert_eq!(msg.content, "answer");
        assert_eq!(msg.reasoning.as_deref(), Some("first second"));
        let wire = message_to_wire(&msg);
        assert!(wire.get("reasoning").is_none(), "{wire}");
        assert!(wire.get("reasoning_content").is_none(), "{wire}");
        assert_eq!(wire["content"], "answer");
        // Round 382: the stored message ID is
        // display/storage only too, never wire data.
        let mut identified = Message::assistant("answer");
        identified.id = Some("msg_wire-secret".into());
        let wire = message_to_wire(&identified);
        assert!(wire.get("id").is_none(), "{wire}");
        assert!(!wire.to_string().contains("msg_wire-secret"), "{wire}");

        let body = json!({"choices": [{"message": {
            "role": "assistant", "content": "done",
            "reasoning_content": "thought it through",
        }}]});
        let msg = parse_chat_response(&body).unwrap();
        assert_eq!(msg.reasoning.as_deref(), Some("thought it through"));

        let body = json!({"choices": [{"message": {
            "role": "assistant", "content": "done", "reasoning": "  ",
        }}]});
        assert_eq!(parse_chat_response(&body).unwrap().reasoning, None);
    }

    #[test]
    fn message_reasoning_serde_is_backward_compatible() {
        // Older stored payloads have no reasoning field; plain
        // messages still serialize without one.
        let old: Message = serde_json::from_str(r#"{"role":"assistant","content":"hi"}"#).unwrap();
        assert_eq!(old.reasoning, None);
        let plain = serde_json::to_value(Message::assistant("hi")).unwrap();
        assert!(plain.get("reasoning").is_none(), "{plain}");
        let kept = serde_json::to_value(Message::assistant_with_reasoning(
            "hi",
            Some("because".to_string()),
        ))
        .unwrap();
        assert_eq!(kept["reasoning"], "because");
        assert_eq!(
            Message::assistant_with_reasoning("hi", Some("  ".to_string())).reasoning,
            None
        );
    }

    #[test]
    fn sse_parser_accumulates_text_and_tool_call_deltas() {
        let payload = concat!(
            ": keep-alive\n",
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"Hel\"}}]}\n",
            "\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"read_\",\"arguments\":\"{\\\"pa\"}}]}}]}\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"file\",\"arguments\":\"th\\\":\\\"a.txt\\\"}\"}}]}}]}\n",
            "data: [DONE]\n",
        );
        let msg = parse_sse(payload).unwrap();
        assert_eq!(msg.content, "Hello");
        assert_eq!(msg.tool_calls.len(), 1);
        assert_eq!(msg.tool_calls[0].id, "call_1");
        assert_eq!(msg.tool_calls[0].name, "read_file");
        assert_eq!(msg.tool_calls[0].arguments["path"], "a.txt");
    }

    #[test]
    fn sse_parser_handles_chunks_split_mid_line_and_emits_events() {
        let mut parser = SseStreamParser::new();
        let mut events = Vec::new();
        // Split inside a JSON line and inside the [DONE] marker.
        for chunk in [
            "data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\ndata: {\"cho",
            "ices\":[{\"delta\":{\"content\":\"b\"}}]}\ndata: [DO",
            "NE]\n",
        ] {
            events.extend(parser.feed(chunk).unwrap());
        }
        assert_eq!(
            events,
            vec![
                StreamEvent::TextDelta("a".into()),
                StreamEvent::TextDelta("b".into()),
                StreamEvent::Done,
            ]
        );
        assert_eq!(parser.finish().unwrap().content, "ab");
    }

    #[test]
    fn sse_interleaved_parallel_tool_calls_and_finish_reason() {
        // Two calls interleaved by index; second gets its id late, first
        // resends its whole name, arguments arrive in fragments.
        let payload = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\r\n",
            "\r\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1,\"function\":{\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"ls\\\"}\"}}]}}]}\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"read_file\",\"arguments\":\"\\\"x.txt\\\"}\"}},{\"index\":1,\"id\":\"b\",\"function\":{\"arguments\":\"\"}}]},\"finish_reason\":\"tool_calls\"}]}\n",
            "data: [DONE]\n",
        );
        let mut parser = SseStreamParser::new();
        let mut events = parser.feed(payload).unwrap();
        let (flushed, result) = parser.finish_with_events();
        events.extend(flushed);
        let msg = result.unwrap();
        assert_eq!(parser.finish_reason(), Some("tool_calls"));
        assert_eq!(msg.tool_calls.len(), 2);
        assert_eq!(msg.tool_calls[0].id, "a");
        assert_eq!(msg.tool_calls[0].name, "read_file");
        assert_eq!(msg.tool_calls[0].arguments["path"], "x.txt");
        assert_eq!(msg.tool_calls[1].id, "b");
        assert_eq!(msg.tool_calls[1].arguments["command"], "ls");
        // Exactly one terminal event, and it is last.
        assert_eq!(events.iter().filter(|e| e.is_terminal()).count(), 1);
        assert_eq!(events.last(), Some(&StreamEvent::Done));
    }

    #[test]
    fn sse_indexless_deltas_and_reused_index() {
        // No index at all: first call, its continuation, then a second
        // call announced only by a new id.
        let payload = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"id\":\"a\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\\\"x\\\"}\"}}]}}]}\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"id\":\"b\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"pwd\\\"}\"}}]}}]}\n",
            "data: [DONE]\n",
        );
        let msg = parse_sse(payload).unwrap();
        assert_eq!(msg.tool_calls.len(), 2);
        assert_eq!(msg.tool_calls[0].name, "read_file");
        assert_eq!(msg.tool_calls[1].name, "bash");

        // Index 0 reused for a second sequential call with a new id after
        // the first call's arguments are complete.
        let payload = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\\\"x\\\"}\"}}]}}]}\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"b\",\"function\":{\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\\\"pwd\\\"}\"}}]}}]}\n",
            "data: [DONE]\n",
        );
        let msg = parse_sse(payload).unwrap();
        assert_eq!(msg.tool_calls.len(), 2);
        assert_eq!(msg.tool_calls[1].id, "b");
        assert_eq!(msg.tool_calls[1].name, "bash");
    }

    #[test]
    fn sse_cumulative_snapshots_object_arguments_and_legacy_function_call() {
        // Cumulative name/arguments snapshots (each delta resends all).
        let payload = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"read_\",\"arguments\":\"{\\\"pa\"}}]}}]}\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\\\"x.txt\\\"}\"}}]}}]}\n",
            "data: [DONE]\n",
        );
        let msg = parse_sse(payload).unwrap();
        assert_eq!(msg.tool_calls[0].name, "read_file");
        assert_eq!(msg.tool_calls[0].arguments["path"], "x.txt");

        // Arguments as a JSON object snapshot, replaced not appended.
        let payload = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"bash\",\"arguments\":{\"command\":\"ls\"}}}]}}]}\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":{\"command\":\"ls -la\"}}}]}}]}\n",
            "data: [DONE]\n",
        );
        let msg = parse_sse(payload).unwrap();
        assert_eq!(msg.tool_calls[0].arguments["command"], "ls -la");

        // Legacy function_call delta.
        let payload = concat!(
            "data: {\"choices\":[{\"delta\":{\"function_call\":{\"name\":\"bash\",\"arguments\":\"{\\\"command\\\":\"}}}]}\n",
            "data: {\"choices\":[{\"delta\":{\"function_call\":{\"arguments\":\"\\\"ls\\\"}\"}}}]}\n",
            "data: [DONE]\n",
        );
        let msg = parse_sse(payload).unwrap();
        assert_eq!(msg.tool_calls.len(), 1);
        assert_eq!(msg.tool_calls[0].name, "bash");
        assert_eq!(msg.tool_calls[0].arguments["command"], "ls");
    }

    #[test]
    fn sse_error_events_are_terminal_and_in_band() {
        for payload in [
            "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\ndata: {\"error\":{\"message\":\"rate limited\"}}\ndata: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n",
            "event: error\ndata: {\"message\":\"boom\"}\n\n",
            "data: {\"error\":\"plain string error\"}\n",
            "data: {not json}\n\n",
        ] {
            let (events, result) = parse_sse_events(payload);
            assert!(result.is_err(), "{payload}");
            assert_eq!(
                events.iter().filter(|e| e.is_terminal()).count(),
                1,
                "{payload}: {events:?}"
            );
            assert!(
                matches!(events.last(), Some(StreamEvent::Error(_))),
                "{payload}: {events:?}"
            );
        }
        // Text before the error is still delivered, text after is not.
        let (events, _) = parse_sse_events(
            "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\ndata: {\"error\":{\"message\":\"x\"}}\ndata: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n",
        );
        assert_eq!(events[0], StreamEvent::TextDelta("hi".into()));
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn sse_close_without_done_multiline_data_reasoning_and_usage() {
        // No [DONE]: finish synthesizes Done. Multi-line data event,
        // reasoning_content, usage-only final chunk.
        let payload = concat!(
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think\",\n",
            "data: \"content\":\"answer\"}}]}\n",
            "\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5,\"total_tokens\":15}}\n",
        );
        let mut parser = SseStreamParser::new();
        let mut events = parser.feed(payload).unwrap();
        let (flushed, result) = parser.finish_with_events();
        events.extend(flushed);
        let msg = result.unwrap();
        assert_eq!(msg.content, "answer");
        assert_eq!(parser.reasoning(), "think");
        assert_eq!(
            parser.usage(),
            Some(Usage {
                prompt_tokens: Some(10),
                completion_tokens: Some(5),
                total_tokens: Some(15),
                ..Default::default()
            })
        );
        assert!(events.contains(&StreamEvent::ReasoningDelta("think".into())));
        assert_eq!(events.last(), Some(&StreamEvent::Done));
    }

    #[test]
    fn sse_feed_bytes_split_utf8_and_bom() {
        let payload =
            "\u{feff}data: {\"choices\":[{\"delta\":{\"content\":\"héllo→\"}}]}\ndata: [DONE]\n";
        let bytes = payload.as_bytes();
        let mut parser = SseStreamParser::new();
        let mut events = Vec::new();
        // One byte at a time: splits every multi-byte character.
        for byte in bytes {
            events.extend(parser.feed_bytes(&[*byte]).unwrap());
        }
        let (flushed, result) = parser.finish_with_events();
        events.extend(flushed);
        assert_eq!(result.unwrap().content, "héllo→");
        assert_eq!(events.last(), Some(&StreamEvent::Done));
    }

    #[test]
    fn stream_event_serializes_for_tauri() {
        assert_eq!(
            serde_json::to_value(StreamEvent::TextDelta("hi".into())).unwrap(),
            json!({"type": "text_delta", "data": "hi"})
        );
        assert_eq!(
            serde_json::to_value(StreamEvent::Done).unwrap(),
            json!({"type": "done"})
        );
        assert_eq!(
            serde_json::to_value(StreamEvent::ToolCallDelta {
                index: 0,
                id: Some("call_1".into()),
                name: None,
                arguments_delta: "{".into(),
            })
            .unwrap(),
            json!({"type": "tool_call_delta", "data": {"index": 0, "id": "call_1", "arguments_delta": "{"}})
        );
    }

    #[test]
    fn retry_policy_delays_and_retry_after_parsing() {
        // Default is off; the cap clamps instead of trusting callers.
        assert_eq!(RetryPolicy::default().max_retries, 0);
        assert_eq!(RetryPolicy::new(99).max_retries, MAX_PROVIDER_RETRIES);
        let policy =
            RetryPolicy::with_delays(3, Duration::from_millis(100), Duration::from_secs(60));
        // Exponential backoff, capped.
        assert_eq!(policy.delay_for(1, None), Some(Duration::from_millis(100)));
        assert_eq!(policy.delay_for(2, None), Some(Duration::from_millis(200)));
        assert_eq!(policy.delay_for(3, None), Some(Duration::from_millis(400)));
        assert_eq!(
            RetryPolicy::new(5).delay_for(5, None),
            Some(Duration::from_secs(16))
        );
        // Retry-After is honoured exactly — and refused, not
        // shortened, when it exceeds the cap.
        assert_eq!(
            policy.delay_for(1, Some(Duration::from_secs(7))),
            Some(Duration::from_secs(7))
        );
        assert_eq!(policy.delay_for(1, Some(Duration::from_secs(61))), None);
        // Delta-seconds and HTTP-date forms; junk is not guessed.
        assert_eq!(parse_retry_after("120", 0), Some(Duration::from_secs(120)));
        assert_eq!(parse_retry_after("0", 0), Some(Duration::ZERO));
        // Sun, 06 Nov 1994 08:49:37 GMT == epoch 784111777.
        assert_eq!(
            parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_700),
            Some(Duration::from_secs(77))
        );
        assert_eq!(
            parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_900),
            Some(Duration::ZERO),
            "a past date means retry now"
        );
        assert_eq!(parse_retry_after("soon", 0), None);
        assert_eq!(parse_retry_after("-5", 0), None);
        assert_eq!(parse_retry_after("Sun, 06 Foo 1994 08:49:37 GMT", 0), None);
        // R10-03: extreme but syntactically valid years used to overflow the
        // civil-date arithmetic (debug panic / release wrap) in a header that
        // comes straight from the provider.
        assert_eq!(
            parse_retry_after("Sun, 06 Nov 999999999999999999 08:49:37 GMT", 0),
            None
        );
        assert_eq!(
            parse_retry_after("Thu, 01 Jan -9223372036854775808 00:00:00 GMT", 0),
            None
        );
        assert_eq!(parse_retry_after("Sun, 06 Nov 10000 08:49:37 GMT", 0), None);
        // Only transient statuses retry.
        for code in [408, 429, 500, 502, 503, 504, 529] {
            assert!(
                retryable_status(reqwest::StatusCode::from_u16(code).unwrap()),
                "{code}"
            );
        }
        for code in [200, 400, 401, 403, 404, 422] {
            assert!(
                !retryable_status(reqwest::StatusCode::from_u16(code).unwrap()),
                "{code}"
            );
        }
        assert_eq!(retries_note(0), "");
        assert_eq!(retries_note(1), " (after 1 retry)");
        assert_eq!(retries_note(3), " (after 3 retries)");
        // The event serializes in the shell/UI envelope and is
        // not terminal.
        let event = StreamEvent::Retrying {
            attempt: 1,
            max_retries: 3,
            delay_ms: 1000,
            reason: "provider returned 429 Too Many Requests".into(),
        };
        assert!(!event.is_terminal());
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            json!({"type": "retrying", "data": {"attempt": 1, "max_retries": 3,
                "delay_ms": 1000, "reason": "provider returned 429 Too Many Requests"}})
        );
    }

    #[test]
    fn parse_models_flags_free_and_stamps_provider() {
        let body = json!({"data": [
            {"id": "qwen4-35b-a3b-abliterated:free"},
            {"id": "big-model", "name": "Big", "context_length": 128000},
            {"no_id": true}
        ]});
        let models = parse_models_response(&body, "uncensoredlabs");
        assert_eq!(models.len(), 2);
        assert!(models[0].free);
        assert_eq!(models[0].provider, "uncensoredlabs");
        assert!(!models[1].free);
        assert_eq!(models[1].context, Some(128000));
        // No pricing published -> unknown, never guessed.
        assert_eq!(models[1].input_price_per_million, None);
    }

    #[test]
    fn parse_models_reads_openrouter_pricing() {
        let body = json!({"data": [
            {"id": "paid", "pricing": {"prompt": "0.000003", "completion": "0.000015"}},
            {"id": "zero", "pricing": {"prompt": "0", "completion": "0"}},
            {"id": "junk", "pricing": {"prompt": "soon", "completion": "-1"}}
        ]});
        let models = parse_models_response(&body, "openrouter");
        assert_eq!(models[0].input_price_per_million, Some(3.0));
        assert_eq!(models[0].output_price_per_million, Some(15.0));
        assert!(!models[0].free);
        assert!(models[1].free, "zero pricing is free");
        assert_eq!(models[2].input_price_per_million, None);
        assert_eq!(models[2].output_price_per_million, None);
        assert!(!models[2].free);
    }

    #[test]
    fn sampling_validation_resolution_and_wire_presence() {
        // Bounds: 0 and 2 are real values; outside, NaN and
        // infinities are refused (they parse as f32, so the
        // validator is the only thing keeping them off the wire).
        assert_eq!(validate_temperature(0.0).unwrap(), 0.0);
        assert_eq!(validate_temperature(2.0).unwrap(), 2.0);
        for bad in [-0.1, 2.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(validate_temperature(bad).is_err(), "{bad}");
        }
        assert_eq!(validate_max_output_tokens(1).unwrap(), 1);
        assert_eq!(
            validate_max_output_tokens(MAX_OUTPUT_TOKENS).unwrap(),
            MAX_OUTPUT_TOKENS
        );
        assert!(validate_max_output_tokens(0).is_err());
        assert!(validate_max_output_tokens(MAX_OUTPUT_TOKENS + 1).is_err());

        // Unset everywhere: nothing sent, sources say so.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params, SamplingParams::default());
        assert_eq!(resolved.temperature_source, SamplingSource::Unset);
        assert_eq!(resolved.max_output_tokens_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("temperature").is_none(), "{body}");
        assert!(body.get("max_tokens").is_none(), "{body}");

        // Flag wins field by field: the flag temperature does
        // not clear the config cap, and vice versa.
        let resolved = SamplingParams::resolve(
            SamplingParams {
                temperature: Some(0.2),
                top_p: None,
                top_k: None,
                min_p: None,
                frequency_penalty: None,
                presence_penalty: None,
                max_output_tokens: None,
                seed: None,
                reasoning_effort: None,
                parallel_tool_calls: None,
                stop_sequences: None,
                response_format: None,
                tool_choice: None,
                verbosity: None,
            },
            SamplingParams {
                temperature: Some(1.5),
                top_p: None,
                top_k: None,
                min_p: None,
                frequency_penalty: None,
                presence_penalty: None,
                max_output_tokens: Some(4096),
                seed: None,
                reasoning_effort: None,
                parallel_tool_calls: None,
                stop_sequences: None,
                response_format: None,
                tool_choice: None,
                verbosity: None,
            },
        )
        .unwrap();
        assert_eq!(resolved.params.temperature, Some(0.2));
        assert_eq!(resolved.temperature_source, SamplingSource::Flag);
        assert_eq!(resolved.params.max_output_tokens, Some(4096));
        assert_eq!(resolved.max_output_tokens_source, SamplingSource::Config);
        let body = ChatRequest::new("m", vec![Message::user("hi")])
            .temperature(resolved.params.temperature.unwrap())
            .max_tokens(resolved.params.max_output_tokens.unwrap())
            .to_json();
        assert_eq!(body["temperature"], json!(0.2));
        assert_eq!(body["max_tokens"], 4096);

        // An invalid winning config value refuses, naming the
        // config key and the fix; a flag overriding it works
        // (the loser is not validated).
        let err = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                temperature: Some(5.0),
                top_p: None,
                top_k: None,
                min_p: None,
                frequency_penalty: None,
                presence_penalty: None,
                max_output_tokens: None,
                seed: None,
                reasoning_effort: None,
                parallel_tool_calls: None,
                stop_sequences: None,
                response_format: None,
                tool_choice: None,
                verbosity: None,
            },
        )
        .unwrap_err();
        assert!(err.contains("config.json temperature"), "{err}");
        assert!(err.contains("boc config set temperature"), "{err}");
        let err = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                temperature: None,
                top_p: None,
                top_k: None,
                min_p: None,
                frequency_penalty: None,
                presence_penalty: None,
                max_output_tokens: Some(0),
                seed: None,
                reasoning_effort: None,
                parallel_tool_calls: None,
                stop_sequences: None,
                response_format: None,
                tool_choice: None,
                verbosity: None,
            },
        )
        .unwrap_err();
        assert!(err.contains("config.json max_output_tokens"), "{err}");
        let resolved = SamplingParams::resolve(
            SamplingParams {
                temperature: Some(0.0),
                top_p: None,
                top_k: None,
                min_p: None,
                frequency_penalty: None,
                presence_penalty: None,
                max_output_tokens: None,
                seed: None,
                reasoning_effort: None,
                parallel_tool_calls: None,
                stop_sequences: None,
                response_format: None,
                tool_choice: None,
                verbosity: None,
            },
            SamplingParams {
                temperature: Some(5.0),
                top_p: None,
                top_k: None,
                min_p: None,
                frequency_penalty: None,
                presence_penalty: None,
                max_output_tokens: None,
                seed: None,
                reasoning_effort: None,
                parallel_tool_calls: None,
                stop_sequences: None,
                response_format: None,
                tool_choice: None,
                verbosity: None,
            },
        )
        .unwrap();
        assert_eq!(resolved.params.temperature, Some(0.0));
    }

    #[test]
    fn seed_validation_resolution_and_wire_presence() {
        // 0 is a real seed; negative (some endpoints read -1
        // as "random") and past-i32 values are refused.
        assert_eq!(validate_seed(0).unwrap(), 0);
        assert_eq!(validate_seed(MAX_SEED).unwrap(), MAX_SEED);
        assert!(validate_seed(-1).is_err());
        assert!(validate_seed(MAX_SEED + 1).is_err());

        // Unset: no field on the wire, source says so.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.seed, None);
        assert_eq!(resolved.seed_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("seed").is_none(), "{body}");

        // Config seed applies; a flag seed wins over it without
        // clearing the other config fields, and seed 0 from a
        // flag still wins (it is a value, not an absence).
        let resolved = SamplingParams::resolve(
            SamplingParams {
                seed: Some(0),
                reasoning_effort: None,
                parallel_tool_calls: None,
                stop_sequences: None,
                response_format: None,
                tool_choice: None,
                verbosity: None,
                ..SamplingParams::default()
            },
            SamplingParams {
                temperature: Some(0.0),
                top_p: None,
                top_k: None,
                min_p: None,
                frequency_penalty: None,
                presence_penalty: None,
                max_output_tokens: None,
                seed: Some(42),
                reasoning_effort: None,
                parallel_tool_calls: None,
                stop_sequences: None,
                response_format: None,
                tool_choice: None,
                verbosity: None,
            },
        )
        .unwrap();
        assert_eq!(resolved.params.seed, Some(0));
        assert_eq!(resolved.seed_source, SamplingSource::Flag);
        assert_eq!(resolved.params.temperature, Some(0.0));
        assert_eq!(resolved.temperature_source, SamplingSource::Config);
        let body = ChatRequest::new("m", vec![Message::user("hi")])
            .seed(resolved.params.seed.unwrap())
            .to_json();
        assert_eq!(body["seed"], 0);

        // An invalid winning config seed refuses, naming the
        // key and the fix; a flag overriding it works.
        let err = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                seed: Some(-1),
                ..SamplingParams::default()
            },
        )
        .unwrap_err();
        assert!(err.contains("config.json seed"), "{err}");
        assert!(err.contains("boc config set seed"), "{err}");
        let resolved = SamplingParams::resolve(
            SamplingParams {
                seed: Some(7),
                reasoning_effort: None,
                parallel_tool_calls: None,
                stop_sequences: None,
                response_format: None,
                tool_choice: None,
                verbosity: None,
                ..SamplingParams::default()
            },
            SamplingParams {
                seed: Some(-1),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.seed, Some(7));
    }

    #[test]
    fn reasoning_effort_parse_resolution_and_wire_presence() {
        // The documented levels parse (max added round
        // 83); anything else —
        // including a capitalised level — is refused naming
        // the accepted values, never normalised silently.
        for (raw, level) in [
            ("minimal", ReasoningEffort::Minimal),
            ("low", ReasoningEffort::Low),
            ("medium", ReasoningEffort::Medium),
            ("high", ReasoningEffort::High),
            ("max", ReasoningEffort::Max),
        ] {
            assert_eq!(parse_reasoning_effort(raw).unwrap(), level);
            assert_eq!(level.as_str(), raw);
        }
        for bad in ["", "High", "xhigh", "none", "turbo", " high"] {
            let err = parse_reasoning_effort(bad).unwrap_err();
            assert!(err.contains("minimal, low, medium, high, max"), "{err}");
        }
        // The config string parses the same way, with the fix
        // named; absent stays absent.
        assert_eq!(parse_config_reasoning_effort(None).unwrap(), None);
        assert_eq!(
            parse_config_reasoning_effort(Some("low")).unwrap(),
            Some(ReasoningEffort::Low)
        );
        let err = parse_config_reasoning_effort(Some("turbo")).unwrap_err();
        assert!(err.contains("config.json reasoning_effort"), "{err}");
        assert!(err.contains("boc config set reasoning_effort"), "{err}");

        // Unset: no field on the wire, source says so.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.reasoning_effort, None);
        assert_eq!(resolved.reasoning_effort_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("reasoning_effort").is_none(), "{body}");

        // Config level applies; a flag level wins over it
        // without clearing the other config fields.
        let resolved = SamplingParams::resolve(
            SamplingParams {
                reasoning_effort: Some(ReasoningEffort::Minimal),
                ..SamplingParams::default()
            },
            SamplingParams {
                temperature: Some(0.0),
                reasoning_effort: Some(ReasoningEffort::High),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(
            resolved.params.reasoning_effort,
            Some(ReasoningEffort::Minimal)
        );
        assert_eq!(resolved.reasoning_effort_source, SamplingSource::Flag);
        assert_eq!(resolved.params.temperature, Some(0.0));
        assert_eq!(resolved.temperature_source, SamplingSource::Config);
        let body = ChatRequest::new("m", vec![Message::user("hi")])
            .reasoning_effort(resolved.params.reasoning_effort.unwrap())
            .to_json();
        assert_eq!(body["reasoning_effort"], "minimal");
    }

    #[test]
    fn experiential_labs_sampling_guard() {
        // Round 83: low/high/max pass; minimal/medium are
        // refused by name (flag and config wording alike);
        // parallel_tool_calls is stripped and reported;
        // other presets are untouched.
        for level in [
            ReasoningEffort::Low,
            ReasoningEffort::High,
            ReasoningEffort::Max,
        ] {
            assert!(reasoning_effort_allowed_for_preset(
                EXPERIENTIAL_LABS_PRESET_ID,
                level
            ));
            let mut resolved = SamplingParams::resolve(
                SamplingParams {
                    reasoning_effort: Some(level),
                    parallel_tool_calls: Some(false),
                    ..SamplingParams::default()
                },
                SamplingParams::default(),
            )
            .unwrap();
            assert!(guard_sampling_for_preset(EXPERIENTIAL_LABS_PRESET_ID, &mut resolved).unwrap());
            assert_eq!(resolved.params.reasoning_effort, Some(level));
            assert_eq!(resolved.params.parallel_tool_calls, None);
            assert_eq!(resolved.parallel_tool_calls_source, SamplingSource::Unset);
        }
        for level in [ReasoningEffort::Minimal, ReasoningEffort::Medium] {
            assert!(!reasoning_effort_allowed_for_preset(
                EXPERIENTIAL_LABS_PRESET_ID,
                level
            ));
            // From a flag: refused, allowed variants named.
            let mut resolved = SamplingParams::resolve(
                SamplingParams {
                    reasoning_effort: Some(level),
                    ..SamplingParams::default()
                },
                SamplingParams::default(),
            )
            .unwrap();
            let err =
                guard_sampling_for_preset(EXPERIENTIAL_LABS_PRESET_ID, &mut resolved).unwrap_err();
            assert!(err.contains("Experiential Labs"), "{err}");
            assert!(err.contains("low/high/max only"), "{err}");
            assert!(err.contains(level.as_str()), "{err}");
            // Round 108: the fix names the app picker too —
            // Flag source is the CLI flag or the UI choice.
            assert!(err.contains("Reasoning picker"), "{err}");
            // From standing config: the config fix is named,
            // and a flag override rescues it (the losing
            // config value never reaches the guard).
            let mut resolved = SamplingParams::resolve(
                SamplingParams::default(),
                SamplingParams {
                    reasoning_effort: Some(level),
                    parallel_tool_calls: Some(true),
                    ..SamplingParams::default()
                },
            )
            .unwrap();
            let err =
                guard_sampling_for_preset(EXPERIENTIAL_LABS_PRESET_ID, &mut resolved).unwrap_err();
            assert!(err.contains("boc config set reasoning_effort"), "{err}");
            assert!(err.contains("boc config unset reasoning_effort"), "{err}");
            assert!(err.contains("Reasoning picker"), "{err}");
            let mut resolved = SamplingParams::resolve(
                SamplingParams {
                    reasoning_effort: Some(ReasoningEffort::Max),
                    ..SamplingParams::default()
                },
                SamplingParams {
                    reasoning_effort: Some(level),
                    ..SamplingParams::default()
                },
            )
            .unwrap();
            guard_sampling_for_preset(EXPERIENTIAL_LABS_PRESET_ID, &mut resolved).unwrap();
            assert_eq!(resolved.params.reasoning_effort, Some(ReasoningEffort::Max));
        }
        // Nothing set: nothing stripped, no refusal.
        let mut resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert!(!guard_sampling_for_preset(EXPERIENTIAL_LABS_PRESET_ID, &mut resolved).unwrap());
        // Other presets: medium + parallel pass untouched.
        let mut resolved = SamplingParams::resolve(
            SamplingParams {
                reasoning_effort: Some(ReasoningEffort::Medium),
                parallel_tool_calls: Some(true),
                ..SamplingParams::default()
            },
            SamplingParams::default(),
        )
        .unwrap();
        assert!(!guard_sampling_for_preset("inferway", &mut resolved).unwrap());
        assert_eq!(
            resolved.params.reasoning_effort,
            Some(ReasoningEffort::Medium)
        );
        assert_eq!(resolved.params.parallel_tool_calls, Some(true));
        // The wire-safety net strips both forbidden fields
        // for the preset and nothing for others.
        let mut params = SamplingParams {
            reasoning_effort: Some(ReasoningEffort::Medium),
            parallel_tool_calls: Some(false),
            ..SamplingParams::default()
        };
        strip_sampling_for_preset(EXPERIENTIAL_LABS_PRESET_ID, &mut params);
        assert_eq!(params.reasoning_effort, None);
        assert_eq!(params.parallel_tool_calls, None);
        let mut params = SamplingParams {
            reasoning_effort: Some(ReasoningEffort::Max),
            parallel_tool_calls: Some(false),
            ..SamplingParams::default()
        };
        strip_sampling_for_preset("inferway", &mut params);
        assert_eq!(params.reasoning_effort, Some(ReasoningEffort::Max));
        assert_eq!(params.parallel_tool_calls, Some(false));
    }

    #[test]
    fn top_p_validation_resolution_and_wire_presence() {
        // Round 75: bounds 0 and 1 are values; outside, NaN
        // and infinities are refused before the wire.
        assert_eq!(validate_top_p(0.0).unwrap(), 0.0);
        assert_eq!(validate_top_p(1.0).unwrap(), 1.0);
        for bad in [-0.1, 1.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(validate_top_p(bad).is_err(), "{bad}");
        }

        // Unset: no field on the wire, source says so.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.top_p, None);
        assert_eq!(resolved.top_p_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("top_p").is_none(), "{body}");

        // Config top-p applies; a flag wins over it without
        // clearing the other config fields, and flag 0 still
        // wins (a value, not an absence). 0.9 serialises as
        // 0.9, not the exact f32 expansion.
        let resolved = SamplingParams::resolve(
            SamplingParams {
                top_p: Some(0.0),
                ..SamplingParams::default()
            },
            SamplingParams {
                temperature: Some(0.2),
                top_p: Some(0.9),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.top_p, Some(0.0));
        assert_eq!(resolved.top_p_source, SamplingSource::Flag);
        assert_eq!(resolved.params.temperature, Some(0.2));
        assert_eq!(resolved.temperature_source, SamplingSource::Config);
        let body = ChatRequest::new("m", vec![Message::user("hi")])
            .top_p(0.9)
            .to_json();
        assert_eq!(body["top_p"], json!(0.9));

        // An invalid winning config value refuses, naming the
        // key and the fix; a flag overriding it works.
        let err = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                top_p: Some(1.5),
                ..SamplingParams::default()
            },
        )
        .unwrap_err();
        assert!(err.contains("config.json top_p"), "{err}");
        assert!(err.contains("boc config set top_p"), "{err}");
        let resolved = SamplingParams::resolve(
            SamplingParams {
                top_p: Some(0.5),
                ..SamplingParams::default()
            },
            SamplingParams {
                top_p: Some(1.5),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.top_p, Some(0.5));
    }

    #[test]
    fn top_k_validation_resolution_and_wire_presence() {
        // Round 81: 1 and the cap are values; zero (whose
        // meaning endpoints disagree on) and over-cap are
        // refused before the wire.
        assert_eq!(validate_top_k(1).unwrap(), 1);
        assert_eq!(validate_top_k(MAX_TOP_K).unwrap(), MAX_TOP_K);
        for bad in [0, MAX_TOP_K + 1, u32::MAX] {
            let err = validate_top_k(bad).unwrap_err();
            assert!(
                err.contains("top_k must be a whole number from 1 to 1000"),
                "{err}"
            );
        }
        // Unset: no field on the wire, source unset.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.top_k, None);
        assert_eq!(resolved.top_k_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("top_k").is_none(), "{body}");
        // Config applies; a flag wins field by field
        // without clearing config top_p, and flag 1 still
        // wins (a value, not an absence).
        let resolved = SamplingParams::resolve(
            SamplingParams {
                top_k: Some(1),
                ..SamplingParams::default()
            },
            SamplingParams {
                top_p: Some(0.9),
                top_k: Some(40),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.top_k, Some(1));
        assert_eq!(resolved.top_k_source, SamplingSource::Flag);
        assert_eq!(resolved.params.top_p, Some(0.9));
        assert_eq!(resolved.top_p_source, SamplingSource::Config);
        let body = ChatRequest::new("m", vec![Message::user("hi")])
            .top_k(40)
            .to_json();
        assert_eq!(body["top_k"], json!(40));
        // An invalid winning config value refuses, naming
        // the key and the fix; a flag overriding it works
        // (the losing value is not validated).
        let err = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                top_k: Some(0),
                ..SamplingParams::default()
            },
        )
        .unwrap_err();
        assert!(err.contains("config.json top_k"), "{err}");
        assert!(err.contains("boc config set top_k"), "{err}");
        assert!(err.contains("boc config unset top_k"), "{err}");
        let resolved = SamplingParams::resolve(
            SamplingParams {
                top_k: Some(10),
                ..SamplingParams::default()
            },
            SamplingParams {
                top_k: Some(0),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.top_k, Some(10));
    }

    #[test]
    fn min_p_validation_resolution_and_wire_presence() {
        // Round 82: small fractions and 1 are values; zero
        // (which would disable the floor — unset spells
        // that), over-1, negative and NaN/inf are refused
        // before the wire.
        assert_eq!(validate_min_p(0.1).unwrap(), 0.1);
        assert_eq!(validate_min_p(MAX_MIN_P).unwrap(), MAX_MIN_P);
        for bad in [0.0, -0.1, 1.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let err = validate_min_p(bad).unwrap_err();
            assert!(
                err.contains("min_p must be a number above 0 and at most 1"),
                "{err}"
            );
        }
        // Unset: no field on the wire, source unset.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.min_p, None);
        assert_eq!(resolved.min_p_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("min_p").is_none(), "{body}");
        // Config applies; a flag wins field by field
        // without clearing config top_k.
        let resolved = SamplingParams::resolve(
            SamplingParams {
                min_p: Some(0.05),
                ..SamplingParams::default()
            },
            SamplingParams {
                top_k: Some(40),
                min_p: Some(0.1),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.min_p, Some(0.05));
        assert_eq!(resolved.min_p_source, SamplingSource::Flag);
        assert_eq!(resolved.params.top_k, Some(40));
        assert_eq!(resolved.top_k_source, SamplingSource::Config);
        let body = ChatRequest::new("m", vec![Message::user("hi")])
            .min_p(0.1)
            .to_json();
        assert_eq!(body["min_p"], json!(0.1));
        // An invalid winning config value refuses, naming
        // the key and the fix; a flag overriding it works
        // (the losing value is not validated).
        let err = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                min_p: Some(0.0),
                ..SamplingParams::default()
            },
        )
        .unwrap_err();
        assert!(err.contains("config.json min_p"), "{err}");
        assert!(err.contains("boc config set min_p"), "{err}");
        assert!(err.contains("boc config unset min_p"), "{err}");
        let resolved = SamplingParams::resolve(
            SamplingParams {
                min_p: Some(0.2),
                ..SamplingParams::default()
            },
            SamplingParams {
                min_p: Some(0.0),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.min_p, Some(0.2));
    }

    #[test]
    fn penalty_validation_resolution_and_wire_presence() {
        // Round 76: both penalties share the -2..2 range;
        // bounds and zero are real values, NaN/inf refused.
        for validate in [validate_frequency_penalty, validate_presence_penalty] {
            assert_eq!(validate(-2.0).unwrap(), -2.0);
            assert_eq!(validate(0.0).unwrap(), 0.0);
            assert_eq!(validate(2.0).unwrap(), 2.0);
            for bad in [-2.5, 2.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert!(validate(bad).is_err(), "{bad}");
            }
        }
        assert!(validate_frequency_penalty(3.0)
            .unwrap_err()
            .contains("frequency_penalty must be a number from -2 to 2"));
        assert!(validate_presence_penalty(-3.0)
            .unwrap_err()
            .contains("presence_penalty must be a number from -2 to 2"));

        // Unset: no field on the wire, source unset.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.frequency_penalty, None);
        assert_eq!(resolved.params.presence_penalty, None);
        assert_eq!(resolved.frequency_penalty_source, SamplingSource::Unset);
        assert_eq!(resolved.presence_penalty_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("frequency_penalty").is_none(), "{body}");
        assert!(body.get("presence_penalty").is_none(), "{body}");

        // Flag wins field by field (flag 0 is a value, not
        // unset); the other penalty still comes from config.
        let resolved = SamplingParams::resolve(
            SamplingParams {
                frequency_penalty: Some(0.0),
                ..SamplingParams::default()
            },
            SamplingParams {
                frequency_penalty: Some(0.5),
                presence_penalty: Some(-0.5),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.frequency_penalty, Some(0.0));
        assert_eq!(resolved.frequency_penalty_source, SamplingSource::Flag);
        assert_eq!(resolved.params.presence_penalty, Some(-0.5));
        assert_eq!(resolved.presence_penalty_source, SamplingSource::Config);
        let body = ChatRequest::new("m", vec![Message::user("hi")])
            .frequency_penalty(0.5)
            .presence_penalty(-0.5)
            .to_json();
        assert_eq!(body["frequency_penalty"], json!(0.5));
        assert_eq!(body["presence_penalty"], json!(-0.5));

        // Invalid winning config values refuse naming key +
        // fix; a flag overriding one rescues that field.
        for (config, key) in [
            (
                SamplingParams {
                    frequency_penalty: Some(3.0),
                    ..SamplingParams::default()
                },
                "frequency_penalty",
            ),
            (
                SamplingParams {
                    presence_penalty: Some(-3.0),
                    ..SamplingParams::default()
                },
                "presence_penalty",
            ),
        ] {
            let err = SamplingParams::resolve(SamplingParams::default(), config).unwrap_err();
            assert!(err.contains(&format!("config.json {key}")), "{err}");
            assert!(err.contains(&format!("boc config set {key}")), "{err}");
        }
        let resolved = SamplingParams::resolve(
            SamplingParams {
                frequency_penalty: Some(0.5),
                presence_penalty: Some(0.5),
                ..SamplingParams::default()
            },
            SamplingParams {
                frequency_penalty: Some(3.0),
                presence_penalty: Some(-3.0),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.frequency_penalty, Some(0.5));
        assert_eq!(resolved.params.presence_penalty, Some(0.5));
    }

    #[test]
    fn parallel_tool_calls_parse_resolution_and_wire_presence() {
        // Round 77: exact lowercase only.
        assert!(parse_parallel_tool_calls("true").unwrap());
        assert!(!parse_parallel_tool_calls("false").unwrap());
        for bad in ["False", "TRUE", "no", "yes", "0", "1", ""] {
            let err = parse_parallel_tool_calls(bad).unwrap_err();
            assert!(err.contains("must be true or false"), "{bad:?} -> {err}");
        }
        // Unset: source unset, no field even with tools.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.parallel_tool_calls, None);
        assert_eq!(resolved.parallel_tool_calls_source, SamplingSource::Unset);
        let tool = json!({"type": "function", "function": {"name": "read_file"}});
        let body = ChatRequest::new("m", vec![Message::user("hi")])
            .tools(vec![tool.clone()])
            .to_json();
        assert!(body.get("parallel_tool_calls").is_none(), "{body}");
        // Config false is a value with config source; a flag
        // true wins over it (and vice versa).
        let resolved = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                parallel_tool_calls: Some(false),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.parallel_tool_calls, Some(false));
        assert_eq!(resolved.parallel_tool_calls_source, SamplingSource::Config);
        let resolved = SamplingParams::resolve(
            SamplingParams {
                parallel_tool_calls: Some(true),
                ..SamplingParams::default()
            },
            SamplingParams {
                parallel_tool_calls: Some(false),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.parallel_tool_calls, Some(true));
        assert_eq!(resolved.parallel_tool_calls_source, SamplingSource::Flag);
        // Wire: sent only alongside tools — a no-tools call
        // (compaction shape) never carries it.
        for value in [true, false] {
            let body = ChatRequest::new("m", vec![Message::user("hi")])
                .tools(vec![tool.clone()])
                .parallel_tool_calls(value)
                .to_json();
            assert_eq!(body["parallel_tool_calls"], json!(value), "{body}");
            let body = ChatRequest::new("m", vec![Message::user("hi")])
                .parallel_tool_calls(value)
                .to_json();
            assert!(body.get("parallel_tool_calls").is_none(), "{body}");
            assert!(body.get("tools").is_none(), "{body}");
        }
    }

    #[test]
    fn stop_sequences_validation_resolution_and_wire_presence() {
        // Round 78: verbatim delimiters — spaces/newlines are
        // legitimate, nothing trimmed.
        let values = vec!["END".to_string(), "\n\n".to_string(), " --".to_string()];
        assert_eq!(validate_stop_sequences(&values).unwrap(), values);
        // Empty list, empty sequence, duplicate, fifth and
        // oversized refused by name.
        for (bad, needle) in [
            (vec![], "at least one"),
            (vec![String::new()], "empty sequence"),
            (vec!["END".to_string(), "END".to_string()], "given twice"),
            (
                (0..5).map(|i| format!("S{i}")).collect::<Vec<_>>(),
                "at most 4",
            ),
            (vec!["x".repeat(257)], "256-character"),
            (vec!["a\0b".to_string()], "NUL"),
        ] {
            let err = validate_stop_sequences(&bad).unwrap_err();
            assert!(err.contains(needle), "{bad:?} -> {err}");
        }
        // Unset: source unset, no field on the wire.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.stop_sequences, None);
        assert_eq!(resolved.stop_sequences_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("stop").is_none(), "{body}");
        // Config list carries with config source; a flag list
        // replaces it whole (never merged), and a flag list
        // rescues a hand-edited invalid config list.
        let resolved = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                stop_sequences: Some(vec!["CFG".to_string()]),
                response_format: None,
                tool_choice: None,
                verbosity: None,
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(
            resolved.params.stop_sequences,
            Some(vec!["CFG".to_string()])
        );
        assert_eq!(resolved.stop_sequences_source, SamplingSource::Config);
        let resolved = SamplingParams::resolve(
            SamplingParams {
                stop_sequences: Some(vec!["FLAG".to_string()]),
                response_format: None,
                tool_choice: None,
                verbosity: None,
                ..SamplingParams::default()
            },
            SamplingParams {
                stop_sequences: Some(vec![]),
                response_format: None,
                tool_choice: None,
                verbosity: None,
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(
            resolved.params.stop_sequences,
            Some(vec!["FLAG".to_string()])
        );
        assert_eq!(resolved.stop_sequences_source, SamplingSource::Flag);
        // An invalid winning config list refuses naming the fix.
        let err = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                stop_sequences: Some(vec!["END".to_string(), "END".to_string()]),
                response_format: None,
                tool_choice: None,
                verbosity: None,
                ..SamplingParams::default()
            },
        )
        .unwrap_err();
        assert!(err.contains("config.json stop_sequences"), "{err}");
        assert!(err.contains("boc config unset stop_sequences"), "{err}");
        // Wire: always the array form, tools or no tools (a
        // compaction summary carries it too).
        for tools in [vec![], vec![json!({"type": "function"})]] {
            let body = ChatRequest::new("m", vec![Message::user("hi")])
                .tools(tools)
                .stop_sequences(values.clone())
                .to_json();
            assert_eq!(body["stop"], json!(values), "{body}");
        }
    }

    #[test]
    fn response_format_parse_resolution_and_wire_presence() {
        // Round 79: exact lowercase text/json only — the
        // wire spelling json_object and capitalised forms
        // are refused naming the accepted values.
        assert_eq!(parse_response_format("text").unwrap(), ResponseFormat::Text);
        assert_eq!(parse_response_format("json").unwrap(), ResponseFormat::Json);
        assert_eq!(ResponseFormat::Text.as_str(), "text");
        assert_eq!(ResponseFormat::Json.as_str(), "json");
        assert_eq!(ResponseFormat::Text.wire_type(), "text");
        assert_eq!(ResponseFormat::Json.wire_type(), "json_object");
        for bad in ["JSON", "Text", "json_object", "json_schema", "yaml", ""] {
            let err = parse_response_format(bad).unwrap_err();
            assert!(err.contains("text, json"), "{bad:?} -> {err}");
        }
        // Config string: absent is unset; a bad value is a
        // named, fixable error.
        assert_eq!(parse_config_response_format(None).unwrap(), None);
        assert_eq!(
            parse_config_response_format(Some("json")).unwrap(),
            Some(ResponseFormat::Json)
        );
        let err = parse_config_response_format(Some("yaml")).unwrap_err();
        assert!(err.contains("config.json response_format"), "{err}");
        assert!(err.contains("boc config unset response_format"), "{err}");
        // Unset: source unset, no field on the wire.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.response_format, None);
        assert_eq!(resolved.response_format_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("response_format").is_none(), "{body}");
        // Config carries with config source; a flag wins —
        // including flag text over config json (text is a
        // real value, not unset).
        let resolved = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                response_format: Some(ResponseFormat::Json),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.response_format, Some(ResponseFormat::Json));
        assert_eq!(resolved.response_format_source, SamplingSource::Config);
        let resolved = SamplingParams::resolve(
            SamplingParams {
                response_format: Some(ResponseFormat::Text),
                ..SamplingParams::default()
            },
            SamplingParams {
                response_format: Some(ResponseFormat::Json),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.response_format, Some(ResponseFormat::Text));
        assert_eq!(resolved.response_format_source, SamplingSource::Flag);
        // Wire: the object form, tools or no tools (the
        // compaction strip lives in the provider adapter,
        // not here — a --no-tools turn still carries it).
        for (format, wire) in [
            (ResponseFormat::Text, "text"),
            (ResponseFormat::Json, "json_object"),
        ] {
            for tools in [vec![], vec![json!({"type": "function"})]] {
                let body = ChatRequest::new("m", vec![Message::user("hi")])
                    .tools(tools)
                    .response_format(format)
                    .to_json();
                assert_eq!(body["response_format"], json!({ "type": wire }), "{body}");
            }
        }
    }

    #[test]
    fn tool_choice_parse_resolution_and_wire_presence() {
        // Round 80: exact lowercase auto/none/required
        // only — capitalised and invented forms are refused
        // naming the accepted values.
        for (raw, want) in [
            ("auto", ToolChoice::Auto),
            ("none", ToolChoice::None),
            ("required", ToolChoice::Required),
        ] {
            assert_eq!(parse_tool_choice(raw).unwrap(), want);
            assert_eq!(want.as_str(), raw);
        }
        for bad in ["Auto", "REQUIRED", "any", "function", ""] {
            let err = parse_tool_choice(bad).unwrap_err();
            assert!(err.contains("auto, none, required"), "{bad:?} -> {err}");
        }
        // Config string: absent is unset; a bad value is a
        // named, fixable error.
        assert_eq!(parse_config_tool_choice(None).unwrap(), None);
        assert_eq!(
            parse_config_tool_choice(Some("required")).unwrap(),
            Some(ToolChoice::Required)
        );
        let err = parse_config_tool_choice(Some("any")).unwrap_err();
        assert!(err.contains("config.json tool_choice"), "{err}");
        assert!(err.contains("boc config unset tool_choice"), "{err}");
        // Unset: source unset, and the wire keeps the
        // pre-round-80 "auto" when tools are offered —
        // absent only when no tools are.
        let resolved =
            SamplingParams::resolve(SamplingParams::default(), SamplingParams::default()).unwrap();
        assert_eq!(resolved.params.tool_choice, None);
        assert_eq!(resolved.tool_choice_source, SamplingSource::Unset);
        let body = ChatRequest::new("m", vec![Message::user("hi")])
            .tools(vec![json!({"type": "function"})])
            .to_json();
        assert_eq!(body["tool_choice"], "auto", "{body}");
        let body = ChatRequest::new("m", vec![Message::user("hi")]).to_json();
        assert!(body.get("tool_choice").is_none(), "{body}");
        // Config carries with config source; a flag wins —
        // including flag auto over config required (auto
        // is a real value, not unset).
        let resolved = SamplingParams::resolve(
            SamplingParams::default(),
            SamplingParams {
                tool_choice: Some(ToolChoice::Required),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.tool_choice, Some(ToolChoice::Required));
        assert_eq!(resolved.tool_choice_source, SamplingSource::Config);
        let resolved = SamplingParams::resolve(
            SamplingParams {
                tool_choice: Some(ToolChoice::Auto),
                ..SamplingParams::default()
            },
            SamplingParams {
                tool_choice: Some(ToolChoice::Required),
                ..SamplingParams::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.params.tool_choice, Some(ToolChoice::Auto));
        assert_eq!(resolved.tool_choice_source, SamplingSource::Flag);
        // Wire: the asked-for string beside tools, absent
        // without them (compaction summaries, --no-tools).
        for choice in [ToolChoice::Auto, ToolChoice::None, ToolChoice::Required] {
            let body = ChatRequest::new("m", vec![Message::user("hi")])
                .tools(vec![json!({"type": "function"})])
                .tool_choice(choice)
                .to_json();
            assert_eq!(body["tool_choice"], choice.as_str(), "{body}");
            let body = ChatRequest::new("m", vec![Message::user("hi")])
                .tool_choice(choice)
                .to_json();
            assert!(body.get("tool_choice").is_none(), "{body}");
        }
    }
}
