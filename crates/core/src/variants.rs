//! Config-declared model variants (round 278, parity
//! rows 2/3/9).
//!
//! OpenCode variants are named request overlays for one
//! model (`provider/model#fast`, an agent's
//! `variant: fast`), defined in the model's `variants`
//! (v1: an object keyed by name whose values are
//! provider options; v2: an array of
//! `{id, settings, headers, body}`), or built from
//! `capabilities.reasoning.effort` levels. Until now a
//! non-reasoning variant name here was reported not
//! applied: there was nothing declared to resolve it
//! against, and inventing a definition from a name
//! would silently change billing/behaviour.
//!
//! This module resolves only *declared* data, from
//! trusted/user config layers (project provider keys
//! stay ignored + warned in `merged_config`, so a
//! checkout cannot declare a variant that raises
//! spend). The sampling overlay is the same allowlist
//! as agent options (round 230). Round 313: a declared
//! variant's `headers`/`body` also apply, after the
//! provider and model values and under the turn's own
//! fields (OpenCode's provider -> model -> variant
//! order), with the round-311/312 bounds: reserved
//! body keys and reserved headers are refused by name,
//! values never echoed, so a variant cannot override
//! `model`/`messages`/`tools` or the client's own
//! headers. Variant identity is threaded to the client
//! only for the turn/child that selected the variant.
//! `disabled: true` removes the variant (a reasoning
//! level name included). Models.dev catalog
//! `reasoning_options` are surfaced read-only in
//! `catalog` — they describe effort/toggle/budget
//! controls per provider package, and applying them
//! would need a fetch at turn time plus per-package
//! wire mapping this OpenAI-dialect client does not
//! have, so they are never applied silently.
//!
//! Round 304: a declared variant's `stop` sequences
//! persist in the native config file. They are user
//! text, so `AgentModelOptions` never serializes
//! them into a listing; `ModelVariant`'s own
//! `Serialize` impl (below) is the one persistence
//! surface and writes them back under
//! `options.stop_sequences`, so import + any later
//! config re-save no longer silently drops them.

use std::collections::BTreeMap;

use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use crate::agents::{
    agent_option_key, set_agent_option_json, valid_variant_name, AgentModelOptions,
};
use crate::provider::{
    parse_reasoning_effort, parse_response_format, parse_tool_choice, parse_verbosity,
    ResolvedSampling, SamplingParams, SamplingSource,
};

/// Most variants one model may declare.
pub const MAX_VARIANTS_PER_MODEL: usize = 32;

/// One declared variant: a name, the allowlisted
/// sampling overlay, whether it is disabled
/// (OpenCode's removal spelling), and (round 313)
/// its request `headers`/`body` overrides, applied
/// after provider and model values when this
/// variant is the one selected for a turn/child.
#[derive(Clone, Default, PartialEq, Deserialize)]
pub struct ModelVariant {
    pub name: String,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub options: AgentModelOptions,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub body: BTreeMap<String, Value>,
    /// Round 319: variant `settings.cache.ttl`
    /// (v2) / `cache.ttl` (v1 options object),
    /// overriding model/provider when selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_ttl: Option<String>,
    /// Round 323: variant `settings.encoding`,
    /// overriding model/provider when selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// Round 329: variant `settings.serviceTier`
    /// (v2) / `serviceTier` (v1 options object),
    /// overriding model/provider when selected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
}

/// Round 313: `Debug` shows names only — header and
/// body values can be secrets and `ProviderConfig`'s
/// Debug prints the variant map.
impl std::fmt::Debug for ModelVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelVariant")
            .field("name", &self.name)
            .field("disabled", &self.disabled)
            .field("option_names", &self.options.names())
            .field("header_names", &self.headers.keys().collect::<Vec<_>>())
            .field("body_keys", &self.body.keys().collect::<Vec<_>>())
            .field("cache_ttl", &self.cache_ttl)
            .field("encoding", &self.encoding)
            .field("service_tier", &self.service_tier)
            .finish()
    }
}

/// Round 304: persistence serialization. The only
/// place a `ModelVariant` is serialized is the
/// native config file (`providers[].model_variants`
/// in `config.json`, written by import and by every
/// later config re-save) — listings carry labels /
/// field names only and never serialize this type.
/// So unlike `AgentModelOptions` (whose `Serialize`
/// omits `stop_sequences` because agent listings
/// serialize it), this impl writes the stop
/// sequences back, or a re-save would silently
/// drop a declared variant's `stop`. Field order
/// and omission match the derived form this
/// replaces: `name`, `disabled` only when true,
/// `options` only when non-empty.
impl Serialize for ModelVariant {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut len = 1;
        if self.disabled {
            len += 1;
        }
        if !self.options.is_empty() {
            len += 1;
        }
        if !self.headers.is_empty() {
            len += 1;
        }
        if !self.body.is_empty() {
            len += 1;
        }
        if self.cache_ttl.is_some() {
            len += 1;
        }
        if self.encoding.is_some() {
            len += 1;
        }
        if self.service_tier.is_some() {
            len += 1;
        }
        let mut map = serializer.serialize_map(Some(len))?;
        map.serialize_entry("name", &self.name)?;
        if self.disabled {
            map.serialize_entry("disabled", &true)?;
        }
        if !self.options.is_empty() {
            // The options' own serialization omits
            // stop sequences (listing safety); add
            // them back for the config file only.
            let mut options = serde_json::to_value(&self.options)
                .unwrap_or_else(|_| Value::Object(Default::default()));
            if let (Value::Object(map), Some(sequences)) =
                (&mut options, &self.options.stop_sequences)
            {
                map.insert(
                    "stop_sequences".to_string(),
                    Value::Array(sequences.iter().cloned().map(Value::String).collect()),
                );
            }
            map.serialize_entry("options", &options)?;
        }
        // Round 313: request overrides persist in
        // the native config file only, like `stop`;
        // listings carry names only.
        if !self.headers.is_empty() {
            map.serialize_entry("headers", &self.headers)?;
        }
        if !self.body.is_empty() {
            map.serialize_entry("body", &self.body)?;
        }
        if let Some(ttl) = &self.cache_ttl {
            map.serialize_entry("cache_ttl", ttl)?;
        }
        if let Some(encoding) = &self.encoding {
            map.serialize_entry("encoding", encoding)?;
        }
        if let Some(tier) = &self.service_tier {
            map.serialize_entry("service_tier", tier)?;
        }
        map.end()
    }
}

impl ModelVariant {
    /// Sampling field names this variant would set
    /// (names only).
    pub fn field_names(&self) -> Vec<&'static str> {
        self.options.names()
    }

    /// Round 313: whether this variant carries
    /// request overrides that may be sent (sanitized
    /// body fields / usable headers; names only are
    /// ever reported).
    pub fn has_request_overrides(&self) -> bool {
        self.encoding
            .as_deref()
            .is_some_and(crate::provider::usable_encoding)
            || self
                .service_tier
                .as_deref()
                .is_some_and(crate::provider::usable_service_tier)
            || self
                .cache_ttl
                .as_deref()
                .is_some_and(crate::provider::usable_cache_ttl)
            || !crate::provider::sanitize_provider_body(&self.body)
                .0
                .is_empty()
            || self
                .headers
                .iter()
                .any(|(name, value)| crate::config::header_problem(name, value).is_none())
    }

    /// Round 313: which request override kinds
    /// this variant would apply (`body`/`headers`,
    /// names only), for applied-field reports.
    pub fn request_applied_names(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if !crate::provider::sanitize_provider_body(&self.body)
            .0
            .is_empty()
        {
            out.push("body");
        }
        if self
            .headers
            .iter()
            .any(|(name, value)| crate::config::header_problem(name, value).is_none())
        {
            out.push("headers");
        }
        if self
            .cache_ttl
            .as_deref()
            .is_some_and(crate::provider::usable_cache_ttl)
        {
            out.push("cache ttl");
        }
        if self
            .encoding
            .as_deref()
            .is_some_and(crate::provider::usable_encoding)
        {
            out.push("encoding");
        }
        if self
            .service_tier
            .as_deref()
            .is_some_and(crate::provider::usable_service_tier)
        {
            out.push("serviceTier");
        }
        out
    }

    /// Round 313: name-only request labels, e.g.
    /// `body metadata; headers X-Team` (reserved or
    /// unusable names omitted, values never shown).
    pub fn request_label(&self) -> Option<String> {
        let request = crate::provider::ModelRequestConfig {
            headers: self.headers.clone(),
            body: self.body.clone(),
            cache_ttl: self.cache_ttl.clone(),
            encoding: self.encoding.clone(),
            service_tier: self.service_tier.clone(),
        };
        let labels = crate::provider::model_request_labels(&BTreeMap::from([(
            "variant".to_string(),
            request,
        )]));
        labels
            .into_iter()
            .next()
            .and_then(|label| label.strip_prefix("variant ").map(str::to_string))
    }
}

fn warn(warnings: &mut Vec<String>, source: &str, provider: &str, model: &str, msg: String) {
    warnings.push(format!(
        "{source}: provider {provider:?} model {model:?} {msg}"
    ));
}

/// Apply one options object (`settings`, `body`, or a
/// v1 variant value) through the agent-option
/// allowlist. `headers` and reserved/unknown keys warn
/// by name and are never passed through.
fn apply_options_object(
    options: &mut AgentModelOptions,
    obj: &serde_json::Map<String, Value>,
    source: &str,
    provider: &str,
    model: &str,
    variant: &str,
    warnings: &mut Vec<String>,
) {
    for (key, value) in obj {
        if key == "disabled" {
            continue;
        }
        let mut local = Vec::new();
        set_agent_option_json(options, key, value, &mut local);
        for w in local {
            warn(
                warnings,
                source,
                provider,
                model,
                format!("variant {variant:?}: {w}"),
            );
        }
    }
}

/// Round 319: parse a variant cache ttl from a
/// settings/options object (`settings.cache.ttl`
/// v2, `cache.ttl` in a v1 variant object).
fn parse_variant_cache_ttl(
    obj: &serde_json::Map<String, Value>,
    source: &str,
    provider: &str,
    model: &str,
    variant: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    let (ttl, problems) = crate::provider::parse_cache_ttl(obj);
    for problem in problems {
        warn(
            warnings,
            source,
            provider,
            model,
            format!("variant {variant:?}: {problem}"),
        );
    }
    ttl
}

/// Round 323: parse a variant encoding from a
/// settings object (`settings.encoding` v2; a
/// v1 variant object carries provider options,
/// where `encoding` is not a documented key, so
/// it warns there through the option allowlist
/// instead of applying).
fn parse_variant_encoding(
    obj: &serde_json::Map<String, Value>,
    source: &str,
    provider: &str,
    model: &str,
    variant: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    let (encoding, problems) = crate::provider::parse_settings_encoding(obj);
    for problem in problems {
        warn(
            warnings,
            source,
            provider,
            model,
            format!("variant {variant:?}: {problem}"),
        );
    }
    encoding
}

/// Round 329: parse a variant service tier
/// from a settings/options object
/// (`settings.serviceTier` v2, `serviceTier`
/// in a v1 variant object — the documented
/// provider-option spelling for a tier
/// variant). The v1 caller rewrites the
/// warning prefix to `options.`.
fn parse_variant_service_tier(
    obj: &serde_json::Map<String, Value>,
    v1: bool,
    source: &str,
    provider: &str,
    model: &str,
    variant: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    let (tier, problems) = crate::provider::parse_settings_service_tier(obj);
    for problem in problems {
        let problem = if v1 {
            problem.replacen("settings.", "options.", 1)
        } else {
            problem
        };
        warn(
            warnings,
            source,
            provider,
            model,
            format!("variant {variant:?}: {problem}"),
        );
    }
    tier
}

/// Round 313: parse a variant `headers` object with
/// the provider/model header bounds (at most 32,
/// reserved names refused, warnings name the variant
/// and header only, values never echoed).
fn parse_variant_headers(
    value: Option<&Value>,
    source: &str,
    provider: &str,
    model: &str,
    variant: &str,
    warnings: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(value) = value else { return out };
    let Some(map) = value.as_object() else {
        warn(
            warnings,
            source,
            provider,
            model,
            format!("variant {variant:?} headers is not an object and was ignored"),
        );
        return out;
    };
    for (name, value) in map {
        if out.len() >= 32 {
            warn(
                warnings,
                source,
                provider,
                model,
                format!("variant {variant:?} has more than 32 headers; the rest were ignored"),
            );
            break;
        }
        let Some(value) = value.as_str() else {
            if crate::config::valid_header_name(name) {
                warn(
                    warnings,
                    source,
                    provider,
                    model,
                    format!("variant {variant:?} header {name} is not a string and was ignored"),
                );
            } else {
                warn(
                    warnings,
                    source,
                    provider,
                    model,
                    format!(
                        "variant {variant:?} has a header with an unusable name; it was ignored"
                    ),
                );
            }
            continue;
        };
        if let Some(problem) = crate::config::header_problem(name, value) {
            warn(
                warnings,
                source,
                provider,
                model,
                format!("variant {variant:?}: {problem}; the header was ignored"),
            );
            continue;
        }
        out.insert(name.clone(), value.to_string());
    }
    out
}

/// Round 313: parse a variant `body` object. Fields
/// naming a sampling control keep the existing
/// variant-overlay route (allowlisted options, under
/// explicit/agent fields, over standing config) and
/// are not also stored raw; every other field is a
/// provider-specific request field, sanitized with
/// the round-311 bounds (reserved/oversized refused
/// by name, values never echoed) and merged after
/// provider/model body under the turn's own fields.
fn parse_variant_body(
    options: &mut AgentModelOptions,
    value: Option<&Value>,
    source: &str,
    provider: &str,
    model: &str,
    variant: &str,
    warnings: &mut Vec<String>,
) -> BTreeMap<String, Value> {
    let Some(value) = value else {
        return BTreeMap::new();
    };
    let Some(map) = value.as_object() else {
        warn(
            warnings,
            source,
            provider,
            model,
            format!("variant {variant:?} body is not an object and was ignored"),
        );
        return BTreeMap::new();
    };
    let mut raw = BTreeMap::new();
    for (key, value) in map {
        if agent_option_key(key).is_some() {
            let mut local = Vec::new();
            set_agent_option_json(options, key, value, &mut local);
            for w in local {
                warn(
                    warnings,
                    source,
                    provider,
                    model,
                    format!("variant {variant:?}: {w}"),
                );
            }
        } else {
            raw.insert(key.clone(), value.clone());
        }
    }
    let (kept, refused, unusable) = crate::provider::sanitize_provider_body(&raw);
    for key in refused {
        warn(
            warnings,
            source,
            provider,
            model,
            format!("variant {variant:?} body.{key} is reserved or oversized and was ignored"),
        );
    }
    if unusable > 0 {
        warn(
            warnings,
            source,
            provider,
            model,
            format!(
                "variant {variant:?} body has {unusable} field name(s) that are not usable and were ignored"
            ),
        );
    }
    kept
}

fn upsert(variants: &mut Vec<ModelVariant>, variant: ModelVariant) {
    match variants.iter_mut().find(|v| v.name == variant.name) {
        Some(existing) => *existing = variant,
        None => variants.push(variant),
    }
}

/// Parse one model definition's declared variants:
/// `variants` (v1 object / v2 array) plus
/// `capabilities.reasoning.effort` levels (each level
/// becomes a same-named variant carrying that
/// `reasoning_effort`; explicit `variants` entries
/// replace them, per OpenCode). `toggle`/`budget`
/// reasoning controls warn as not applied — this
/// client has no reasoning-off/budget wire field, and
/// guessing one could bill differently. Warnings name
/// provider/model/variant/field only.
pub fn parse_model_variants(
    definition: &Value,
    source: &str,
    provider: &str,
    model: &str,
    warnings: &mut Vec<String>,
) -> Vec<ModelVariant> {
    let mut variants: Vec<ModelVariant> = Vec::new();
    let Some(obj) = definition.as_object() else {
        return variants;
    };
    // capabilities.reasoning (models.dev v2 shape).
    if let Some(reasoning) = obj
        .get("capabilities")
        .and_then(|c| c.get("reasoning"))
        .and_then(Value::as_object)
    {
        let supported = reasoning.get("supported").and_then(Value::as_bool);
        if supported != Some(false) {
            if let Some(effort) = reasoning.get("effort") {
                match effort.as_array() {
                    Some(levels) => {
                        for level in levels.iter().take(MAX_VARIANTS_PER_MODEL) {
                            let Some(level) = level.as_str().map(|s| s.trim().to_ascii_lowercase())
                            else {
                                warn(warnings, source, provider, model,
                                     "capabilities.reasoning.effort has a non-string level; it was ignored".into());
                                continue;
                            };
                            if level == "default" {
                                continue;
                            }
                            if crate::provider::parse_reasoning_effort(&level).is_err()
                                || !valid_variant_name(&level)
                            {
                                warn(warnings, source, provider, model,
                                     format!("capabilities.reasoning.effort level {level:?} is not a reasoning level this build sends; it was ignored"));
                                continue;
                            }
                            let options = AgentModelOptions {
                                reasoning_effort: Some(level.clone()),
                                ..Default::default()
                            };
                            upsert(
                                &mut variants,
                                ModelVariant {
                                    name: level,
                                    disabled: false,
                                    options,
                                    ..Default::default()
                                },
                            );
                        }
                    }
                    None => warn(
                        warnings,
                        source,
                        provider,
                        model,
                        "capabilities.reasoning.effort is not an array and was ignored".into(),
                    ),
                }
            }
            for key in ["toggle", "budget"] {
                if reasoning.contains_key(key) {
                    warn(warnings, source, provider, model,
                         format!("capabilities.reasoning.{key} is not applied (no reasoning-off/budget wire field here); ignored"));
                }
            }
        }
    }
    match obj.get("variants") {
        None => {}
        // v1: { "<name>": { <provider options>, "disabled": bool } }
        Some(Value::Object(map)) => {
            for (name, value) in map {
                if variants.len() >= MAX_VARIANTS_PER_MODEL
                    && !variants.iter().any(|v| &v.name == name)
                {
                    warn(warnings, source, provider, model,
                         format!("declares more than {MAX_VARIANTS_PER_MODEL} variants; the rest were ignored"));
                    break;
                }
                let name = name.trim().to_ascii_lowercase();
                if !valid_variant_name(&name) {
                    warn(
                        warnings,
                        source,
                        provider,
                        model,
                        "has a variant with an unusable name; it was ignored".into(),
                    );
                    continue;
                }
                let Some(entry) = value.as_object() else {
                    warn(
                        warnings,
                        source,
                        provider,
                        model,
                        format!("variant {name:?} is not an object and was ignored"),
                    );
                    continue;
                };
                let mut options = AgentModelOptions::default();
                // Round 313: `headers`/`body`
                // sub-objects are request overrides,
                // not provider options.
                let option_entry: serde_json::Map<String, Value> = entry
                    .iter()
                    .filter(|(key, _)| {
                        !matches!(key.as_str(), "headers" | "body" | "cache" | "serviceTier")
                    })
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                apply_options_object(
                    &mut options,
                    &option_entry,
                    source,
                    provider,
                    model,
                    &name,
                    warnings,
                );
                let headers = parse_variant_headers(
                    entry.get("headers"),
                    source,
                    provider,
                    model,
                    &name,
                    warnings,
                );
                let body = parse_variant_body(
                    &mut options,
                    entry.get("body"),
                    source,
                    provider,
                    model,
                    &name,
                    warnings,
                );
                let cache_ttl =
                    parse_variant_cache_ttl(entry, source, provider, model, &name, warnings);
                let service_tier = parse_variant_service_tier(
                    entry, true, source, provider, model, &name, warnings,
                );
                upsert(
                    &mut variants,
                    ModelVariant {
                        disabled: entry.get("disabled").and_then(Value::as_bool) == Some(true),
                        name,
                        options,
                        headers,
                        body,
                        cache_ttl,
                        encoding: None,
                        service_tier,
                    },
                );
            }
        }
        // v2: [{ "id": "<name>", "settings": {...},
        //        "headers": {...}, "body": {...} }]
        Some(Value::Array(entries)) => {
            for entry in entries {
                if variants.len() >= MAX_VARIANTS_PER_MODEL {
                    warn(warnings, source, provider, model,
                         format!("declares more than {MAX_VARIANTS_PER_MODEL} variants; the rest were ignored"));
                    break;
                }
                let Some(entry) = entry.as_object() else {
                    warn(
                        warnings,
                        source,
                        provider,
                        model,
                        "has a variants[] entry that is not an object; it was ignored".into(),
                    );
                    continue;
                };
                let Some(name) = entry
                    .get("id")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|n| valid_variant_name(n))
                else {
                    warn(
                        warnings,
                        source,
                        provider,
                        model,
                        "has a variants[] entry with no usable id; it was ignored".into(),
                    );
                    continue;
                };
                let mut options = AgentModelOptions::default();
                let mut cache_ttl = None;
                let mut encoding = None;
                let mut service_tier = None;
                match entry.get("settings") {
                    None => {}
                    Some(Value::Object(map)) => {
                        cache_ttl =
                            parse_variant_cache_ttl(map, source, provider, model, &name, warnings);
                        encoding =
                            parse_variant_encoding(map, source, provider, model, &name, warnings);
                        service_tier = parse_variant_service_tier(
                            map, false, source, provider, model, &name, warnings,
                        );
                        let option_map: serde_json::Map<String, Value> = map
                            .iter()
                            .filter(|(key, _)| {
                                !matches!(key.as_str(), "cache" | "encoding" | "serviceTier")
                            })
                            .map(|(key, value)| (key.clone(), value.clone()))
                            .collect();
                        apply_options_object(
                            &mut options,
                            &option_map,
                            source,
                            provider,
                            model,
                            &name,
                            warnings,
                        )
                    }
                    Some(_) => warn(
                        warnings,
                        source,
                        provider,
                        model,
                        format!("variant {name:?} settings is not an object and was ignored"),
                    ),
                }
                // Round 313: variant `body`/`headers`
                // apply after provider/model values.
                let body = parse_variant_body(
                    &mut options,
                    entry.get("body"),
                    source,
                    provider,
                    model,
                    &name,
                    warnings,
                );
                let headers = parse_variant_headers(
                    entry.get("headers"),
                    source,
                    provider,
                    model,
                    &name,
                    warnings,
                );
                for key in entry.keys() {
                    if !matches!(
                        key.as_str(),
                        "id" | "settings" | "body" | "headers" | "disabled"
                    ) {
                        let label = if key.chars().count() <= 40
                            && key
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                        {
                            format!("variant {name:?} field {key:?} is not applied; ignored")
                        } else {
                            format!("variant {name:?} has a field with an unusable name; it was ignored")
                        };
                        warn(warnings, source, provider, model, label);
                    }
                }
                upsert(
                    &mut variants,
                    ModelVariant {
                        disabled: entry.get("disabled").and_then(Value::as_bool) == Some(true),
                        name,
                        options,
                        headers,
                        body,
                        cache_ttl,
                        encoding,
                        service_tier,
                    },
                );
            }
        }
        Some(_) => warn(
            warnings,
            source,
            provider,
            model,
            "variants is not an object or array and was ignored".into(),
        ),
    }
    variants.sort_by(|a, b| a.name.cmp(&b.name));
    variants
}

/// Resolve one agent's `variant:` against the
/// provider/model it will actually run on, from
/// trusted/user config only. `None` = no variant
/// named, or none declared for that exact
/// provider/model — never another model's variant.
pub fn resolve_declared_variant(
    config: &crate::config::AppConfig,
    agent: &crate::agents::CustomAgent,
    provider_id: &str,
    model_id: &str,
) -> Option<ModelVariant> {
    let name = agent.variant.as_deref()?;
    config.model_variant(provider_id, model_id, name).cloned()
}

/// Round 297: resolve a named variant (a command's
/// `model#variant` / V1 `variant`) against the
/// provider/model the turn will actually run on,
/// trusted/user config only — the name-based twin
/// of [`resolve_declared_variant`].
pub fn resolve_declared_variant_named(
    config: &crate::config::AppConfig,
    name: &str,
    provider_id: &str,
    model_id: &str,
) -> Option<ModelVariant> {
    config.model_variant(provider_id, model_id, name).cloned()
}

/// Round 368: normalize an explicit
/// `boc chat --variant <name>` value (OpenCode
/// `run --variant`) exactly as agent/command
/// variant names normalize — trimmed and
/// lowercased, then the shared variant-name
/// charset — refusing anything else without
/// echoing the value (a pasted secret must not
/// bounce into scrollback).
pub fn parse_variant_flag(value: &str) -> Result<String, String> {
    let normalized = value.trim().to_ascii_lowercase();
    if valid_variant_name(&normalized) {
        Ok(normalized)
    } else {
        Err(
            "--variant needs a variant name (lowercase letters/digits,              '-' or '_', starting with a letter or digit, at most 40              characters; the value is not echoed)"
                .to_string(),
        )
    }
}

/// Round 297: apply a slash command's variant to a
/// turn's resolved sampling. Precedence, field by
/// field: explicit flag / Reasoning picker > command
/// variant > agent fields/variant > standing config
/// (the command's model selection already outranks
/// the agent's, so its variant does too). A declared
/// variant (trusted/user config) applies its
/// allowlisted overlay and replaces the
/// reasoning-level reading of its own name; a
/// declared-disabled variant applies nothing, level
/// included. With no declaration, a reasoning-level
/// name applies as `reasoning_effort` and any other
/// name applies nothing — the caller reports that,
/// never inventing a definition. Returns the field
/// names that applied (names only, never values);
/// applied fields report source `command`, so the
/// Experiential guard can name the command as the
/// fix site and strips `parallel_tool_calls` as for
/// every source.
pub fn apply_command_variant(
    sampling: &mut ResolvedSampling,
    explicit: &SamplingParams,
    name: &str,
    declared: Option<&ModelVariant>,
) -> Vec<String> {
    apply_variant(sampling, explicit, name, declared, SamplingSource::Command)
}

/// Round 368: the shared variant application behind
/// a command's variant (source `command`) and an
/// explicit `boc chat --variant <name>` selection
/// (OpenCode `run --variant`, source `variant`).
/// Same precedence and honesty as
/// [`apply_command_variant`]: explicit sampling
/// flags win field-by-field, a declared variant
/// applies its allowlisted overlay, a
/// declared-disabled variant applies nothing, and
/// with no declaration only a reasoning-level name
/// applies (as `reasoning_effort`). The caller
/// decides what an undeclared/disabled name means
/// for its surface (a command reports it not
/// applied; the explicit flag refuses before
/// anything is stored or contacted).
pub fn apply_variant(
    sampling: &mut ResolvedSampling,
    explicit: &SamplingParams,
    name: &str,
    declared: Option<&ModelVariant>,
    source: SamplingSource,
) -> Vec<String> {
    let mut applied: Vec<String> = Vec::new();
    let declared = declared.filter(|v| v.name == name);
    if let Some(variant) = declared {
        if variant.disabled {
            return applied;
        }
        let vo = &variant.options;
        macro_rules! apply {
            ($field:ident, $source:ident, $label:literal) => {
                if explicit.$field.is_none() {
                    if let Some(value) = vo.$field.clone() {
                        sampling.params.$field = Some(value);
                        sampling.$source = source;
                        applied.push($label.to_string());
                    }
                }
            };
        }
        apply!(temperature, temperature_source, "temperature");
        apply!(top_p, top_p_source, "top_p");
        apply!(top_k, top_k_source, "top_k");
        apply!(min_p, min_p_source, "min_p");
        apply!(
            frequency_penalty,
            frequency_penalty_source,
            "frequency_penalty"
        );
        apply!(
            presence_penalty,
            presence_penalty_source,
            "presence_penalty"
        );
        apply!(
            max_output_tokens,
            max_output_tokens_source,
            "max_output_tokens"
        );
        apply!(seed, seed_source, "seed");
        apply!(
            parallel_tool_calls,
            parallel_tool_calls_source,
            "parallel_tool_calls"
        );
        if explicit.stop_sequences.is_none() {
            // Round 304: validated, so a hand-edited
            // persisted variant cannot send an
            // unusable stop list to the wire (the
            // config inspection names it as invalid).
            if let Some(sequences) = vo.validated_stop_sequences() {
                sampling.params.stop_sequences = Some(sequences);
                sampling.stop_sequences_source = source;
                applied.push("stop".to_string());
            }
        }
        if explicit.response_format.is_none() {
            if let Some(format) = vo
                .response_format
                .as_deref()
                .and_then(|text| parse_response_format(text).ok())
            {
                sampling.params.response_format = Some(format);
                sampling.response_format_source = source;
                applied.push("response_format".to_string());
            }
        }
        if explicit.tool_choice.is_none() {
            if let Some(choice) = vo
                .tool_choice
                .as_deref()
                .and_then(|text| parse_tool_choice(text).ok())
            {
                sampling.params.tool_choice = Some(choice);
                sampling.tool_choice_source = source;
                applied.push("tool_choice".to_string());
            }
        }
        if explicit.verbosity.is_none() {
            if let Some(verbosity) = vo
                .verbosity
                .as_deref()
                .and_then(|text| parse_verbosity(text).ok())
            {
                sampling.params.verbosity = Some(verbosity);
                sampling.verbosity_source = source;
                applied.push("verbosity".to_string());
            }
        }
        if explicit.reasoning_effort.is_none() {
            if let Some(effort) = vo
                .reasoning_effort
                .as_deref()
                .and_then(|text| parse_reasoning_effort(text).ok())
            {
                sampling.params.reasoning_effort = Some(effort);
                sampling.reasoning_effort_source = source;
                applied.push("reasoning_effort".to_string());
            }
        }
        return applied;
    }
    // No declaration: a reasoning-level name is the
    // variant (OpenCode's catalog levels, as for an
    // agent); anything else is reported not applied
    // by the caller.
    if explicit.reasoning_effort.is_none() {
        if let Ok(effort) = parse_reasoning_effort(name) {
            sampling.params.reasoning_effort = Some(effort);
            sampling.reasoning_effort_source = source;
            applied.push("reasoning_effort".to_string());
        }
    }
    applied
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(def: Value) -> (Vec<ModelVariant>, Vec<String>) {
        let mut warnings = Vec::new();
        let out = parse_model_variants(&def, "user", "acme", "acme-1", &mut warnings);
        (out, warnings)
    }

    #[test]
    fn v1_and_v2_declared_variants_parse_allowlisted() {
        let (v1, warnings) = parse(json!({"variants": {
            "fast": {"reasoningEffort": "low", "temperature": 0.2},
            "deep": {"reasoningEffort": "high", "maxTokens": 8192,
                     "messages": "SECRET", "headers": {"X": "SECRET"}},
            "off": {"disabled": true}
        }}));
        assert_eq!(v1.len(), 3);
        let fast = v1.iter().find(|v| v.name == "fast").unwrap();
        assert_eq!(fast.options.reasoning_effort.as_deref(), Some("low"));
        assert_eq!(fast.options.temperature, Some(0.2));
        let deep = v1.iter().find(|v| v.name == "deep").unwrap();
        assert_eq!(deep.options.max_output_tokens, Some(8192));
        assert!(v1.iter().find(|v| v.name == "off").unwrap().disabled);
        let joined = warnings.join("\n");
        assert!(joined.contains("messages"), "{joined}");
        assert!(!joined.contains("SECRET"), "{joined}");

        // Round 313: v1 `headers` sub-object applies
        // as a request override (names only in Debug).
        assert_eq!(deep.headers.len(), 1);
        assert!(!format!("{deep:?}").contains("SECRET"));

        let (v2, warnings) = parse(json!({"variants": [
            {"id": "fast", "settings": {"reasoningEffort": "low"},
             "body": {"temperature": 0.1, "store": false,
                      "metadata": {"team": "SECRET"}, "model": "SECRET"},
             "headers": {"X-Team": "SECRET", "Authorization": "SECRET"}}
        ]}));
        assert_eq!(v2.len(), 1);
        // Sampling-named body fields keep the overlay
        // route; other body fields store raw.
        assert_eq!(v2[0].options.temperature, Some(0.1));
        assert!(!v2[0].body.contains_key("temperature"));
        assert_eq!(v2[0].body["store"], json!(false));
        assert!(v2[0].body.contains_key("metadata"));
        assert!(!v2[0].body.contains_key("model"), "reserved refused");
        assert_eq!(v2[0].headers.len(), 1);
        assert!(v2[0].headers.contains_key("X-Team"));
        assert_eq!(
            v2[0].request_label().as_deref(),
            Some("body metadata, store; headers X-Team")
        );
        let joined = warnings.join("\n");
        assert!(joined.contains("body.model is reserved"), "{joined}");
        assert!(joined.contains("Authorization is reserved"), "{joined}");
        assert!(!joined.contains("SECRET"), "{joined}");
        assert!(!format!("{:?}", v2[0]).contains("SECRET"));
        // Persistence round-trips headers/body.
        let text = serde_json::to_string(&v2[0]).unwrap();
        let back: ModelVariant = serde_json::from_str(&text).unwrap();
        assert_eq!(back, v2[0]);
    }

    #[test]
    fn variant_encoding_parses_v2_settings() {
        // Round 323: v2 settings.encoding parses,
        // labels and persists; junk warns
        // un-echoed; a v1 encoding key is not a
        // documented option and warns instead.
        let (v2, warnings) = parse(json!({"variants": [
            {"id": "deep", "settings": {"reasoningEffort": "high",
                                        "encoding": "none"}}
        ]}));
        assert_eq!(v2[0].encoding.as_deref(), Some("none"));
        assert!(v2[0].has_request_overrides());
        assert_eq!(v2[0].request_applied_names(), ["encoding"]);
        assert_eq!(v2[0].request_label().as_deref(), Some("encoding none"));
        assert!(warnings.is_empty(), "{warnings:?}");
        let text = serde_json::to_string(&v2[0]).unwrap();
        assert!(text.contains("\"encoding\":\"none\""), "{text}");
        let back: ModelVariant = serde_json::from_str(&text).unwrap();
        assert_eq!(back, v2[0]);
        let (junk, warnings) = parse(json!({"variants": [
            {"id": "deep", "settings": {"encoding": "sekrit"}}
        ]}));
        assert!(junk[0].encoding.is_none());
        let joined = warnings.join("\n");
        assert!(joined.contains("settings.encoding"), "{joined}");
        assert!(!joined.contains("sekrit"), "{joined}");
    }

    #[test]
    fn variant_service_tier_parses_both_spellings() {
        // Round 329: v2 settings.serviceTier and
        // v1 serviceTier parse, label and
        // persist; junk warns un-echoed.
        let (v2, warnings) = parse(json!({"variants": [
            {"id": "deep", "settings": {"reasoningEffort": "high",
                                        "serviceTier": "fast"}}
        ]}));
        assert_eq!(v2[0].service_tier.as_deref(), Some("fast"));
        assert!(v2[0].has_request_overrides());
        assert_eq!(v2[0].request_applied_names(), ["serviceTier"]);
        assert_eq!(v2[0].request_label().as_deref(), Some("serviceTier fast"));
        assert!(warnings.is_empty(), "{warnings:?}");
        let text = serde_json::to_string(&v2[0]).unwrap();
        assert!(text.contains("\"service_tier\":\"fast\""), "{text}");
        let back: ModelVariant = serde_json::from_str(&text).unwrap();
        assert_eq!(back, v2[0]);
        let (v1, warnings) = parse(json!({"variants": {
            "deep": {"reasoningEffort": "high", "serviceTier": "priority"}
        }}));
        assert_eq!(v1[0].service_tier.as_deref(), Some("priority"));
        assert!(warnings.is_empty(), "{warnings:?}");
        let (junk, warnings) = parse(json!({"variants": [
            {"id": "deep", "settings": {"serviceTier": "sekrit"}}
        ]}));
        assert!(junk[0].service_tier.is_none());
        let joined = warnings.join("\n");
        assert!(joined.contains("settings.serviceTier"), "{joined}");
        assert!(!joined.contains("sekrit"), "{joined}");
    }

    #[test]
    fn variant_compaction_warns_not_applied() {
        // Round 325: compaction type is a
        // provider/model policy in OpenCode, not
        // a variant key — a variant spelling
        // warns by name and applies nothing.
        let (variants, warnings) = parse(json!({"variants": [
            {"id": "deep", "settings": {"compaction": {"type": "native"}}}
        ]}));
        assert!(!variants[0].has_request_overrides());
        let joined = warnings.join("\n");
        assert!(joined.contains("compaction"), "{joined}");
        assert!(joined.contains("not applied"), "{joined}");
    }

    #[test]
    fn variant_warming_warns_not_applied() {
        // Round 326: warming is top-level /
        // provider / model in OpenCode, not a
        // variant key \u{2014} a variant spelling
        // warns by name and applies nothing.
        let (variants, warnings) = parse(json!({"variants": [
            {"id": "deep", "settings": {"cache": {"warming": true}}}
        ]}));
        assert!(!variants[0].has_request_overrides());
        let joined = warnings.join("\n");
        assert!(
            joined.contains("settings.cache.warming is not applied"),
            "{joined}"
        );
    }

    #[test]
    fn variant_cache_ttl_parses_both_spellings() {
        // Round 319: v2 settings.cache.ttl and v1
        // cache.ttl parse, label and persist;
        // junk warns un-echoed.
        let (v2, warnings) = parse(json!({"variants": [
            {"id": "deep", "settings": {"reasoningEffort": "high",
                                         "cache": {"ttl": "24h"}}}
        ]}));
        assert_eq!(v2[0].cache_ttl.as_deref(), Some("24h"));
        assert_eq!(v2[0].options.reasoning_effort.as_deref(), Some("high"));
        assert!(v2[0].has_request_overrides());
        assert_eq!(v2[0].request_applied_names(), ["cache ttl"]);
        assert_eq!(v2[0].request_label().as_deref(), Some("cache ttl 24h"));
        assert!(warnings.is_empty(), "{warnings:?}");
        let text = serde_json::to_string(&v2[0]).unwrap();
        assert!(text.contains("\"cache_ttl\":\"24h\""), "{text}");
        let (v1, warnings) = parse(json!({"variants": {
            "deep": {"cache": {"ttl": "sekrit"}}
        }}));
        assert!(v1[0].cache_ttl.is_none());
        let joined = warnings.join("\n");
        assert!(
            joined.contains("settings.cache.ttl is not a usable"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
    }

    #[test]
    fn capabilities_effort_builds_variants_explicit_wins() {
        let (variants, warnings) = parse(json!({
            "capabilities": {"reasoning": {
                "supported": true, "effort": ["low", "default", "high", "turbo"],
                "toggle": true, "budget": {"min": 1024}}},
            "variants": {"high": {"reasoningEffort": "max", "temperature": 0.3}}
        }));
        let names: Vec<&str> = variants.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["high", "low"]);
        let high = &variants[0];
        assert_eq!(high.options.reasoning_effort.as_deref(), Some("max"));
        assert_eq!(high.options.temperature, Some(0.3));
        let joined = warnings.join("\n");
        assert!(joined.contains("turbo"), "{joined}");
        assert!(joined.contains("toggle is not applied"), "{joined}");
        assert!(joined.contains("budget is not applied"), "{joined}");
    }

    #[test]
    fn junk_variants_warn_by_name_never_value() {
        let (variants, warnings) = parse(json!({"variants": {
            "a b; rm": {"temperature": 0.2},
            "fast": "SECRET",
            "slow": {"temperature": 99}
        }}));
        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].name, "slow");
        assert!(variants[0].options.is_empty());
        let joined = warnings.join("\n");
        assert!(!joined.contains("SECRET"), "{joined}");
        assert!(!joined.contains("rm"), "{joined}");
    }

    #[test]
    fn variant_stop_persists_but_options_listing_omits_it() {
        // Round 304: the persistence serialization
        // (config file only) carries `stop`; the
        // options' own serialization (agent listings)
        // still omits the sequences.
        let (variants, warnings) = parse(json!({"variants": {
            "deep": {"reasoningEffort": "high", "stop": ["ENDMARK", "STOPMARK"]},
            "only-stop": {"stop": "ENDMARK"},
            "off": {"disabled": true},
            "plain": {"temperature": 0.2}
        }}));
        assert!(warnings.is_empty(), "{warnings:?}");
        for variant in &variants {
            let text = serde_json::to_string(variant).unwrap();
            let back: ModelVariant = serde_json::from_str(&text).unwrap();
            assert_eq!(&back, variant, "{text}");
        }
        let deep = variants.iter().find(|v| v.name == "deep").unwrap();
        let text = serde_json::to_string(deep).unwrap();
        assert!(
            text.contains(r#""stop_sequences":["ENDMARK","STOPMARK"]"#),
            "{text}"
        );
        // Listing serialization of the same options:
        // field name only, sequences never shown.
        let listing = serde_json::to_string(&deep.options).unwrap();
        assert!(!listing.contains("ENDMARK"), "{listing}");
        assert_eq!(deep.field_names(), ["reasoning_effort", "stop"]);
        // Omission shape preserved: disabled only
        // when true, options only when non-empty.
        let off = variants.iter().find(|v| v.name == "off").unwrap();
        assert_eq!(
            serde_json::to_string(off).unwrap(),
            r#"{"name":"off","disabled":true}"#
        );
        let plain = variants.iter().find(|v| v.name == "plain").unwrap();
        let text = serde_json::to_string(plain).unwrap();
        assert!(!text.contains("disabled"), "{text}");
        assert!(!text.contains("stop"), "{text}");
    }

    #[test]
    fn command_variant_applies_over_agent_under_explicit() {
        // Round 297: explicit > command variant >
        // agent/config. Declared overlay, disabled,
        // reasoning-level and unknown names.
        use crate::provider::{ReasoningEffort, SamplingSource};
        let resolved = |params: SamplingParams| {
            SamplingParams::resolve(SamplingParams::default(), params).unwrap()
        };
        // Reasoning-level name, no declaration: beats
        // the standing/agent value already resolved.
        let mut sampling = resolved(SamplingParams {
            reasoning_effort: Some(ReasoningEffort::Low),
            ..Default::default()
        });
        sampling.reasoning_effort_source = SamplingSource::Agent;
        let applied =
            apply_command_variant(&mut sampling, &SamplingParams::default(), "high", None);
        assert_eq!(applied, ["reasoning_effort"]);
        assert_eq!(
            sampling.params.reasoning_effort,
            Some(ReasoningEffort::High)
        );
        assert_eq!(sampling.reasoning_effort_source, SamplingSource::Command);
        // Explicit flag/picker wins: nothing applies.
        let explicit = SamplingParams {
            reasoning_effort: Some(ReasoningEffort::Low),
            ..Default::default()
        };
        let mut sampling = resolved(SamplingParams {
            reasoning_effort: Some(ReasoningEffort::Low),
            ..Default::default()
        });
        assert!(apply_command_variant(&mut sampling, &explicit, "high", None).is_empty());
        assert_eq!(sampling.params.reasoning_effort, Some(ReasoningEffort::Low));
        // Unknown non-level name: nothing invented.
        let mut sampling = resolved(SamplingParams::default());
        assert!(
            apply_command_variant(&mut sampling, &SamplingParams::default(), "thinking", None)
                .is_empty()
        );
        assert_eq!(sampling.params.reasoning_effort, None);
        // Declared overlay applies field by field and
        // replaces the level reading of its name.
        let (declared, _) = parse(json!({"variants": {
            "deep": {"reasoningEffort": "max", "temperature": 0.2,
                     "parallelToolCalls": true}
        }}));
        let mut sampling = resolved(SamplingParams {
            temperature: Some(0.9),
            ..Default::default()
        });
        let applied = apply_command_variant(
            &mut sampling,
            &SamplingParams::default(),
            "deep",
            declared.first(),
        );
        assert_eq!(
            applied,
            ["temperature", "parallel_tool_calls", "reasoning_effort"]
        );
        assert_eq!(sampling.params.temperature, Some(0.2));
        assert_eq!(sampling.temperature_source, SamplingSource::Command);
        assert_eq!(sampling.params.reasoning_effort, Some(ReasoningEffort::Max));
        // Declared-disabled applies nothing, level
        // included; a mismatched declaration neither.
        let (off, _) = parse(json!({"variants": {"high": {"disabled": true}}}));
        let mut sampling = resolved(SamplingParams::default());
        assert!(apply_command_variant(
            &mut sampling,
            &SamplingParams::default(),
            "high",
            off.first()
        )
        .is_empty());
        assert_eq!(sampling.params.reasoning_effort, None);
        let mut sampling = resolved(SamplingParams::default());
        assert!(apply_command_variant(
            &mut sampling,
            &SamplingParams::default(),
            "thinking",
            declared.first()
        )
        .is_empty());
    }

    #[test]
    fn flag_variant_parses_and_applies_with_variant_source() {
        // Round 368: `boc chat --variant <name>`
        // (OpenCode `run --variant`). Names normalize
        // like agent/command variants; junk refuses
        // un-echoed. Application is the shared
        // overlay with source `variant`: beats the
        // agent/command value already resolved,
        // loses field-by-field to explicit flags.
        use crate::provider::{ReasoningEffort, SamplingSource};
        assert_eq!(parse_variant_flag(" Fast ").unwrap(), "fast");
        assert_eq!(parse_variant_flag("high").unwrap(), "high");
        for junk in ["", "a b", "-fast", "fast!", "x".repeat(41).as_str()] {
            let err = parse_variant_flag(junk).unwrap_err();
            assert!(err.contains("--variant needs a variant name"), "{err}");
            if junk.len() > 3 {
                assert!(!err.contains(junk), "{err}");
            }
        }
        let resolved = |params: SamplingParams| {
            SamplingParams::resolve(SamplingParams::default(), params).unwrap()
        };
        let (declared, _) = parse(json!({"variants": {
            "fast": {"reasoningEffort": "low", "temperature": 0.2}
        }}));
        // Beats a command-variant value already set.
        let mut sampling = resolved(SamplingParams {
            temperature: Some(0.9),
            reasoning_effort: Some(ReasoningEffort::Max),
            ..Default::default()
        });
        sampling.temperature_source = SamplingSource::Command;
        sampling.reasoning_effort_source = SamplingSource::Command;
        let applied = apply_variant(
            &mut sampling,
            &SamplingParams::default(),
            "fast",
            declared.first(),
            SamplingSource::Variant,
        );
        assert_eq!(applied, ["temperature", "reasoning_effort"]);
        assert_eq!(sampling.params.temperature, Some(0.2));
        assert_eq!(sampling.temperature_source, SamplingSource::Variant);
        assert_eq!(sampling.temperature_source.as_str(), "variant");
        assert_eq!(sampling.params.reasoning_effort, Some(ReasoningEffort::Low));
        // Explicit sampling flag wins its field only.
        let explicit = SamplingParams {
            temperature: Some(0.7),
            ..Default::default()
        };
        let mut sampling = resolved(SamplingParams {
            temperature: Some(0.7),
            ..Default::default()
        });
        let applied = apply_variant(
            &mut sampling,
            &explicit,
            "fast",
            declared.first(),
            SamplingSource::Variant,
        );
        assert_eq!(applied, ["reasoning_effort"]);
        assert_eq!(sampling.params.temperature, Some(0.7));
        // Reasoning level with no declaration.
        let mut sampling = resolved(SamplingParams::default());
        let applied = apply_variant(
            &mut sampling,
            &SamplingParams::default(),
            "high",
            None,
            SamplingSource::Variant,
        );
        assert_eq!(applied, ["reasoning_effort"]);
        assert_eq!(
            sampling.params.reasoning_effort,
            Some(ReasoningEffort::High)
        );
        assert_eq!(sampling.reasoning_effort_source, SamplingSource::Variant);
    }
}
