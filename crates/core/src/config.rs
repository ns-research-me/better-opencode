//! App configuration: providers, default model, MCP servers.
//!
//! Stored as `config.json` in the app config dir. Also imports an
//! existing OpenCode `opencode.json` loosely — unknown fields are
//! ignored and odd shapes are best-effort, never fatal (only invalid
//! JSON errors). [`inspect_config`] is the read-only, redacted
//! view behind `boc config`: unknown (typo'd) keys named with a
//! did-you-mean, secrets by presence only. [`get_config_value`]
//! (round 122) reads one key's effective value with its source, for
//! scripts. [`edit_config`] is the
//! narrow write side (`boc config set|unset`): twenty-five keys
//! (twenty-four scalar, plus `stop_sequences` as a JSON array),
//! raw-JSON edit so unknown keys are preserved.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One model provider (OpenAI-compatible endpoint, Anthropic, …).
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// Stable id, e.g. `"openai"`, `"inferway"`. Models are referenced
    /// as `"<provider>/<model>"`.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Literal API key, if the user stored one. Prefer `api_key_env`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// Name of an environment variable holding the API key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    /// Round 299: ordered fallback credential
    /// variable names after `api_key_env`
    /// (OpenCode `env` array entries after the
    /// first, carried through live merge and
    /// import). First set non-empty wins at use
    /// time; names only on listing surfaces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub api_key_env_fallbacks: Vec<String>,
    /// Model ids this provider offers (may be empty = discover).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    /// Extra request headers (round 226, OpenCode
    /// `options.headers`). Values may carry
    /// `{env:NAME}` references, resolved at request
    /// time and never printed; names only ever reach
    /// inspection/listing surfaces.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// Round 278: config-declared model variants,
    /// model id → variants (OpenCode
    /// `models.<id>.variants` /
    /// `capabilities.reasoning.effort`, allowlisted
    /// sampling overlays only — see
    /// `crate::variants`). Trusted/user layers only;
    /// project provider keys never reach here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_variants: BTreeMap<String, Vec<crate::variants::ModelVariant>>,
    /// Round 295: model ids removed from selection by
    /// OpenCode `models.<id>.disabled: true` (or the v1
    /// `status: "deprecated"` spelling). A disable in
    /// any trusted layer sticks (union on merge, like
    /// MCP/provider disables); resolution filters these
    /// out of built-in and config-only model lists alike.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_models: Vec<String>,
    /// Round 309: provider-wide request timeouts
    /// (OpenCode `options.timeout` /
    /// `headerTimeout` / `chunkTimeout`, V2
    /// `settings.*`), carried through live merge
    /// and import. Trusted/user layers only —
    /// project provider keys never reach here, so
    /// a checkout cannot stall or starve requests.
    #[serde(
        default,
        skip_serializing_if = "crate::provider::ProviderTimeouts::is_empty"
    )]
    pub timeouts: crate::provider::ProviderTimeouts,
    /// Round 310: OpenCode `options.setCacheKey` /
    /// V2 `settings.setCacheKey`, carried through
    /// live merge and import. Trusted/user layers
    /// only — a checkout cannot make requests carry
    /// a cache key (or strip one the user set).
    /// Native spelling `set_cache_key`; `true`
    /// sends a stable `prompt_cache_key`,
    /// `false`/absent send nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_cache_key: Option<bool>,
    /// Round 311: OpenCode provider `body` — JSON
    /// fields merged into every chat/stream request
    /// body, carried through live merge and import.
    /// Trusted/user layers only (project provider
    /// keys never reach here, so a checkout cannot
    /// add fields to requests); reserved keys are
    /// refused at parse/send and named by
    /// inspection, values never printed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub body: BTreeMap<String, Value>,
    /// Round 312: per-model `headers`/`body`
    /// overrides (OpenCode `models.<id>.*`),
    /// carried through live merge and import.
    /// Trusted/user layers only, like `body`;
    /// native spelling `model_request`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_request: BTreeMap<String, crate::provider::ModelRequestConfig>,
    /// Round 314: selectable model id -> wire
    /// model id (OpenCode `models.<id>.modelID`),
    /// carried through live merge and import.
    /// Trusted/user layers only — a project
    /// provider entry is ignored whole, so a
    /// checkout cannot redirect a model reference
    /// to a different (possibly billed) model.
    /// Native spelling `model_wire_ids`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_wire_ids: BTreeMap<String, String>,
    /// Round 315: configured model metadata
    /// (OpenCode `models.<id>.name` / `.limit` /
    /// `.cost` / `.capabilities`), carried through
    /// live merge and import. Trusted/user layers
    /// only — a project provider entry is ignored
    /// whole, so a checkout cannot rename a model,
    /// shrink its window, invent a price or strip
    /// its tools. Native spelling
    /// `model_metadata`; never applied for
    /// Experiential Labs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_metadata: BTreeMap<String, crate::provider::ModelMetadata>,
    /// Round 317: provider-level `compatibility`
    /// (`reasoningField` / `maxTokensField`),
    /// carried through live merge and import.
    /// Trusted/user layers only — a project
    /// provider entry is ignored whole, so a
    /// checkout cannot reshape requests. Native
    /// spelling `compatibility`; never applied
    /// for Experiential Labs.
    #[serde(
        default,
        skip_serializing_if = "crate::provider::ProviderCompatibility::is_empty"
    )]
    pub compatibility: crate::provider::ProviderCompatibility,
    /// Round 319: provider `settings.cache.ttl`,
    /// carried through live merge and import.
    /// Trusted/user layers only; native spelling
    /// `cache_ttl`; never applied for
    /// Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_ttl: Option<String>,
    /// Round 320: provider
    /// `settings.reasoningEffort`, carried
    /// through live merge and import. Trusted/
    /// user layers only; native spelling
    /// `reasoning_effort`; never applied for
    /// Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// Round 321: provider
    /// `settings.textVerbosity`, carried
    /// through live merge and import. Trusted/
    /// user layers only; native spelling
    /// `text_verbosity`; never applied for
    /// Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_verbosity: Option<String>,
    /// Round 329: provider
    /// `settings.serviceTier`, carried through
    /// live merge and import. Trusted/user
    /// layers only — a tier can change turn
    /// cost, so a project checkout never sets
    /// one; native spelling `service_tier`;
    /// never applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<String>,
    /// Round 330: provider
    /// `settings.parallelToolCalls`, carried
    /// through live merge and import. Trusted/
    /// user layers only; native spelling
    /// `parallel_tool_calls`; never applied for
    /// Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
    /// Round 331: provider
    /// `settings.temperature`, carried through
    /// live merge and import. Trusted/user
    /// layers only; native spelling
    /// `temperature`; never applied for
    /// Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Round 332: provider `settings.topP`,
    /// carried through live merge and
    /// import. Trusted/user layers only;
    /// native spelling `top_p`; never
    /// applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    /// Round 333: provider
    /// `settings.frequencyPenalty`, carried
    /// through live merge and import.
    /// Trusted/user layers only; native
    /// spelling `frequency_penalty`; never
    /// applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f32>,
    /// Round 333: provider
    /// `settings.presencePenalty`, carried
    /// through live merge and import.
    /// Trusted/user layers only; native
    /// spelling `presence_penalty`; never
    /// applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
    /// Round 334: provider `settings.topK`,
    /// carried through live merge and
    /// import. Trusted/user layers only;
    /// native spelling `top_k`; never
    /// applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    /// Round 334: provider `settings.minP`,
    /// carried through live merge and
    /// import. Trusted/user layers only;
    /// native spelling `min_p`; never
    /// applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f32>,
    /// Round 335: provider `settings.seed`,
    /// carried through live merge and
    /// import. Trusted/user layers only;
    /// native spelling `seed`; never
    /// applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// Round 336: provider
    /// `settings.maxTokens`, carried
    /// through live merge and import.
    /// Trusted/user layers only; native
    /// spelling `max_tokens`; never
    /// applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// Round 337: provider
    /// `settings.stopSequences`, carried
    /// through live merge and import.
    /// Trusted/user layers only; native
    /// spelling `stop_sequences`; never
    /// applied for Experiential Labs.
    /// Listings name the count only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_sequences: Option<Vec<String>>,
    /// Round 338: provider
    /// `settings.responseFormat`, carried
    /// through live merge and import.
    /// Trusted/user layers only; native
    /// spelling `response_format`; never
    /// applied for Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
    /// Round 339: validated wire
    /// `json_schema` object paired with
    /// `response_format: "json_schema"`,
    /// carried through live merge and
    /// import. Native spelling
    /// `response_schema`; listings name
    /// the format only, never the schema.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_schema: Option<Value>,
    /// Round 338: provider
    /// `settings.toolChoice`, carried
    /// through live merge and import.
    /// Trusted/user layers only; native
    /// spelling `tool_choice`; never
    /// applied for Experiential Labs. The
    /// specific-tool form stores `tool`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<String>,
    /// Round 340: validated name paired
    /// with `tool_choice: "tool"`, carried
    /// through live merge and import.
    /// Native spelling `tool_choice_name`;
    /// listings name the label only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice_name: Option<String>,
    /// Round 323: provider `settings.encoding`,
    /// carried through live merge and import.
    /// Trusted/user layers only; native spelling
    /// `encoding`; never applied for
    /// Experiential Labs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// Round 324: provider `settings.transport`,
    /// carried through live merge and import.
    /// Trusted/user layers only; native spelling
    /// `transport`; never applied for
    /// Experiential Labs. `http` applies
    /// exactly; `websocket` falls back to HTTP
    /// with a warning (no WebSocket channel).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport: Option<String>,
    /// Round 325: provider
    /// `settings.compaction.type`, carried
    /// through live merge and import. Trusted/
    /// user layers only; native spelling
    /// `compaction_type`; never applied for
    /// Experiential Labs. `summary` applies
    /// exactly (local summary compaction);
    /// `native` falls back to the local summary
    /// with a warning (no Responses compaction
    /// endpoint here, no billed request sent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction_type: Option<String>,
    /// Round 326: provider
    /// `settings.cache.warming`, carried
    /// through live merge and import. Trusted/
    /// user layers only; native spelling
    /// `cache_warming`; never applied for
    /// Experiential Labs. `false` applies
    /// exactly; enabled is carried and warned
    /// as not applied (billed warming requests
    /// are parked, none is sent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_warming: Option<crate::provider::CacheWarming>,
}

/// Round 311: `Debug` shows presence and field
/// names only — a literal key, header values and
/// `body` values can all be secrets.
impl std::fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderConfig")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("base_url", &self.base_url)
            .field("has_api_key", &self.api_key.is_some())
            .field("api_key_env", &self.api_key_env)
            .field("api_key_env_fallbacks", &self.api_key_env_fallbacks)
            .field("models", &self.models)
            .field("header_names", &self.headers.keys().collect::<Vec<_>>())
            .field("model_variants", &self.model_variants)
            .field("disabled_models", &self.disabled_models)
            .field("timeouts", &self.timeouts)
            .field("set_cache_key", &self.set_cache_key)
            .field("body_keys", &self.body.keys().collect::<Vec<_>>())
            .field(
                "model_request",
                &crate::provider::model_request_labels(&self.model_request),
            )
            .field("model_wire_ids", &self.model_wire_labels())
            .field("model_metadata", &self.model_metadata_labels())
            .field("compatibility", &self.compatibility_label())
            .field("cache_ttl", &self.cache_ttl_label())
            .field("reasoning_effort", &self.reasoning_effort_label())
            .field("text_verbosity", &self.text_verbosity_label())
            .field("service_tier", &self.service_tier_label())
            .field("parallel_tool_calls", &self.parallel_tool_calls_label())
            .field("temperature", &self.temperature_label())
            .field("top_p", &self.top_p_label())
            .field("frequency_penalty", &self.frequency_penalty_label())
            .field("presence_penalty", &self.presence_penalty_label())
            .field("top_k", &self.top_k_label())
            .field("min_p", &self.min_p_label())
            .field("seed", &self.seed_label())
            .field("max_tokens", &self.max_tokens_label())
            .field("stop_sequence_count", &self.stop_sequence_count_label())
            .field("response_format", &self.response_format_label())
            .field("tool_choice", &self.tool_choice_label())
            .field("encoding", &self.encoding_label())
            .field("transport", &self.transport_label())
            .field("compaction_type", &self.compaction_type_label())
            .field("cache_warming", &self.cache_warming_label())
            .finish()
    }
}

impl ProviderConfig {
    /// Round 313: per-variant request override
    /// labels (`model#variant body …; headers …`,
    /// names only), disabled variant/model dropped.
    pub fn variant_request_labels(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (model, variants) in &self.model_variants {
            if self.disabled_models.iter().any(|d| d.trim() == model) {
                continue;
            }
            for variant in variants {
                if variant.disabled {
                    continue;
                }
                if let Some(label) = variant.request_label() {
                    out.push(format!("{model}#{} {label}", variant.name));
                }
            }
        }
        out
    }

    /// Round 314: alias labels (`alias -> wire`)
    /// that may actually be sent — usable pairs,
    /// disabled alias dropped, and never for
    /// Experiential Labs (exact free identity).
    pub fn model_wire_labels(&self) -> Vec<String> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return Vec::new();
        }
        let kept: BTreeMap<String, String> = self
            .model_wire_ids
            .iter()
            .filter(|(alias, _)| !self.disabled_models.iter().any(|d| d.trim() == *alias))
            .map(|(alias, wire)| (alias.clone(), wire.clone()))
            .collect();
        crate::provider::model_wire_labels(&kept)
    }

    /// Round 315: metadata labels that may
    /// actually apply — sanitized entries,
    /// disabled model dropped, and never for
    /// Experiential Labs (standing identity).
    pub fn model_metadata_labels(&self) -> Vec<String> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return Vec::new();
        }
        let kept: BTreeMap<String, crate::provider::ModelMetadata> = self
            .model_metadata
            .iter()
            .filter(|(model, _)| !self.disabled_models.iter().any(|d| d.trim() == *model))
            .map(|(model, metadata)| (model.clone(), metadata.clone()))
            .collect();
        crate::provider::model_metadata_labels(&kept)
    }

    /// Round 317: provider compatibility label
    /// that may actually apply — sanitized, and
    /// never for Experiential Labs.
    pub fn compatibility_label(&self) -> String {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return String::new();
        }
        self.compatibility.label()
    }

    /// Round 319: provider cache ttl that may
    /// actually apply — usable only, and never
    /// for Experiential Labs.
    pub fn cache_ttl_label(&self) -> String {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return String::new();
        }
        self.cache_ttl
            .as_deref()
            .map(str::trim)
            .filter(|v| crate::provider::usable_cache_ttl(v))
            .unwrap_or_default()
            .to_string()
    }

    /// Round 320: provider reasoning effort
    /// that may actually apply — usable only,
    /// and never for Experiential Labs.
    pub fn reasoning_effort_label(&self) -> String {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return String::new();
        }
        self.reasoning_effort
            .as_deref()
            .filter(|v| crate::provider::usable_reasoning_effort(v))
            .unwrap_or_default()
            .to_string()
    }

    /// Round 321: provider text verbosity
    /// that may actually apply — usable only,
    /// and never for Experiential Labs.
    pub fn text_verbosity_label(&self) -> String {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return String::new();
        }
        self.text_verbosity
            .as_deref()
            .filter(|v| crate::provider::usable_text_verbosity(v))
            .unwrap_or_default()
            .to_string()
    }

    /// Round 329: provider service tier that
    /// may actually apply — usable only, and
    /// never for Experiential Labs.
    pub fn service_tier_label(&self) -> String {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return String::new();
        }
        self.service_tier
            .as_deref()
            .filter(|v| crate::provider::usable_service_tier(v))
            .unwrap_or_default()
            .to_string()
    }

    /// Round 330: provider parallel-tool-calls
    /// default that may actually apply — never
    /// for Experiential Labs.
    pub fn parallel_tool_calls_label(&self) -> Option<bool> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.parallel_tool_calls
    }

    /// Round 331: provider temperature
    /// default that may actually apply \u{2014}
    /// usable only, and never for
    /// Experiential Labs.
    pub fn temperature_label(&self) -> Option<f32> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.temperature
            .filter(|v| crate::provider::usable_temperature(*v))
    }

    /// Round 332: provider top-p default
    /// that may actually apply \u{2014}
    /// usable only, and never for
    /// Experiential Labs.
    pub fn top_p_label(&self) -> Option<f32> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.top_p.filter(|v| crate::provider::usable_top_p(*v))
    }

    /// Round 333: provider
    /// frequency-penalty default that may
    /// actually apply \u{2014} usable only,
    /// and never for Experiential Labs.
    pub fn frequency_penalty_label(&self) -> Option<f32> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.frequency_penalty
            .filter(|v| crate::provider::usable_frequency_penalty(*v))
    }

    /// Round 333: provider
    /// presence-penalty default that may
    /// actually apply \u{2014} usable only,
    /// and never for Experiential Labs.
    pub fn presence_penalty_label(&self) -> Option<f32> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.presence_penalty
            .filter(|v| crate::provider::usable_presence_penalty(*v))
    }

    /// Round 334: provider top-k default
    /// that may actually apply \u{2014}
    /// usable only, and never for
    /// Experiential Labs.
    pub fn top_k_label(&self) -> Option<u32> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.top_k.filter(|v| crate::provider::usable_top_k(*v))
    }

    /// Round 334: provider min-p default
    /// that may actually apply \u{2014}
    /// usable only, and never for
    /// Experiential Labs.
    pub fn min_p_label(&self) -> Option<f32> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.min_p.filter(|v| crate::provider::usable_min_p(*v))
    }

    /// Round 335: provider seed default
    /// that may actually apply \u{2014}
    /// usable only, and never for
    /// Experiential Labs.
    pub fn seed_label(&self) -> Option<i64> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.seed.filter(|v| crate::provider::usable_seed(*v))
    }

    /// Round 336: provider max-tokens
    /// default that may actually apply
    /// \u{2014} usable only, and never
    /// for Experiential Labs.
    pub fn max_tokens_label(&self) -> Option<u32> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.max_tokens
            .filter(|v| crate::provider::usable_max_tokens(*v))
    }

    /// Round 337: provider stop-sequences
    /// count that may actually apply —
    /// usable only, count only (sequences
    /// are user text), and never for
    /// Experiential Labs.
    pub fn stop_sequence_count_label(&self) -> Option<usize> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        self.stop_sequences
            .as_ref()
            .filter(|v| crate::provider::usable_stop_sequences(v))
            .map(Vec::len)
    }

    /// Round 338: provider response-format
    /// default that may actually apply —
    /// usable only, and never for
    /// Experiential Labs.
    pub fn response_format_label(&self) -> Option<String> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        crate::provider::usable_response_format_default(
            self.response_format.as_deref(),
            self.response_schema.as_ref(),
        )
        .then(|| self.response_format.clone())
        .flatten()
    }

    /// Round 338: provider tool-choice
    /// default that may actually apply —
    /// usable only, and never for
    /// Experiential Labs.
    pub fn tool_choice_label(&self) -> Option<String> {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return None;
        }
        crate::provider::usable_tool_choice_default(
            self.tool_choice.as_deref(),
            self.tool_choice_name.as_deref(),
        )
        .then(|| self.tool_choice.clone())
        .flatten()
    }

    /// Round 323: provider encoding that may
    /// actually apply — usable only, and never
    /// for Experiential Labs.
    pub fn encoding_label(&self) -> String {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return String::new();
        }
        self.encoding
            .as_deref()
            .filter(|v| crate::provider::usable_encoding(v))
            .unwrap_or_default()
            .to_string()
    }

    /// Round 324: provider transport label
    /// that may actually apply — `http`, or
    /// `websocket (falls back to HTTP)` so a
    /// listing never claims a WebSocket this
    /// build does not open; empty when
    /// unset/unusable/Experiential.
    pub fn transport_label(&self) -> String {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return String::new();
        }
        match self.transport.as_deref() {
            Some("http") => "http".to_string(),
            Some("websocket") => "websocket (falls back to HTTP)".to_string(),
            _ => String::new(),
        }
    }

    /// Round 325: provider compaction type
    /// label that may actually apply —
    /// `summary`, or `native (falls back to
    /// summary)` so a listing never claims a
    /// provider compaction endpoint this build
    /// does not call; empty when
    /// unset/unusable/Experiential.
    pub fn compaction_type_label(&self) -> String {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return String::new();
        }
        crate::provider::compaction_type_label(self.compaction_type.as_deref())
    }

    /// Round 326: provider cache warming
    /// label that may actually apply \u{2014}
    /// `disabled`, or `enabled (not applied
    /// \u{2014} no warming requests sent)` so a
    /// listing never claims billed warming
    /// this build does not send; empty when
    /// unset/unusable/Experiential.
    pub fn cache_warming_label(&self) -> String {
        if self.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            return String::new();
        }
        self.cache_warming
            .as_ref()
            .map(|w| w.label())
            .unwrap_or_default()
    }

    /// Round 299: ordered credential-variable
    /// chain (valid names only, de-duplicated).
    pub fn api_key_env_chain(&self) -> Vec<&str> {
        crate::provider::api_key_env_chain(self.api_key_env.as_deref(), &self.api_key_env_fallbacks)
    }
}

/// OAuth client registration state for one MCP server.
///
/// Identifiers live here: the dynamically-registered (or
/// user-supplied) `client_id`, the authorization server `issuer`
/// discovered for the resource, and granted `scopes`, plus
/// round 262's OpenCode v2 sign-in fields (`callback_port`,
/// `redirect_uri`, `auth_server_metadata_url`). Tokens and any
/// server-issued client secret belong in the OS keyring
/// ([`crate::keyring_store`]).
///
/// Round 262 `client_secret` (OpenCode's confidential-client
/// field) is the one secret-shaped exception, and it is
/// deliberately **never serialized**: a value read from a
/// trusted OpenCode layer, `mcp.json`, or a hand-edited
/// `config.json` is carried in memory only, redacted in
/// `Debug`, presence-only on every listing, and dropped by
/// any config save/import — this app never writes it to a
/// file. The durable spellings are `client_secret_env`
/// (name of an environment variable, safe to store) or
/// `client_secret: "{env:NAME}"` in the layer that declares
/// it. A literal secret in an imported file is not copied.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpOAuthConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Authorization server issuer identifier (discovery result).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    /// RFC 8707 resource indicator, if it differs from the server URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    /// Round 262: OpenCode `oauth.callback_port`
    /// (1–65535) — the loopback port the sign-in
    /// listener binds instead of an ephemeral one,
    /// for a pre-registered client whose redirect
    /// URI names that port. A taken/privileged port
    /// fails sign-in by name; there is no silent
    /// ephemeral fallback (that would break the
    /// registered redirect).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callback_port: Option<u16>,
    /// Round 262: OpenCode `oauth.redirect_uri` —
    /// a pre-registered **loopback** URI whose
    /// host/path (and port, or `callback_port`)
    /// the listener serves. Non-loopback, https,
    /// credential/query/fragment forms refuse
    /// (see `crate::oauth::oauth_callback_problem`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_uri: Option<String>,
    /// Round 262: OpenCode
    /// `oauth.auth_server_metadata_url` — fetch
    /// this authorization-server metadata document
    /// directly instead of protected-resource
    /// discovery, for servers that publish no
    /// protected-resource metadata. https (http
    /// only on loopback), no credentials/query.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_server_metadata_url: Option<String>,
    /// Round 262: name of an environment variable
    /// holding the confidential client's secret.
    /// The name is safe to store; the value is
    /// read at sign-in/refresh time only and sent
    /// only in the token request body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret_env: Option<String>,
    /// Round 262: in-memory-only client secret
    /// (see the struct note). Deserialized so a
    /// declared `client_secret` can be honoured,
    /// **never serialized** back to any file.
    #[serde(default, skip_serializing)]
    pub client_secret: Option<String>,
}

impl std::fmt::Debug for McpOAuthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpOAuthConfig")
            .field("client_id", &self.client_id)
            .field("issuer", &self.issuer)
            .field("resource", &self.resource)
            .field("scopes", &self.scopes)
            .field("callback_port", &self.callback_port)
            .field("redirect_uri", &self.redirect_uri)
            .field("auth_server_metadata_url", &self.auth_server_metadata_url)
            .field("client_secret_env", &self.client_secret_env)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl McpOAuthConfig {
    /// Round 262: a client secret is configured in
    /// some spelling (presence only — listings use
    /// this, never the value).
    pub fn has_client_secret(&self) -> bool {
        self.client_secret_env
            .as_deref()
            .is_some_and(|name| !name.trim().is_empty())
            || self
                .client_secret
                .as_deref()
                .is_some_and(|secret| !secret.trim().is_empty())
    }

    /// Round 262: resolve the configured client
    /// secret for one sign-in/refresh, or `None`
    /// when none is configured. `client_secret_env`
    /// wins; a `client_secret` that is exactly
    /// `{env:NAME}` resolves from `env`; any other
    /// `client_secret` is the in-memory literal a
    /// trusted/user layer declared. A configured
    /// env reference whose variable is unset/empty
    /// is an error naming the variable — never a
    /// silent fall back to a public client, which
    /// would fail (or worse, succeed as the wrong
    /// client type) at the token endpoint.
    pub fn resolved_client_secret(
        &self,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Option<String>, String> {
        if let Some(name) = self
            .client_secret_env
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            if !crate::provider::valid_api_key_env_name(name) {
                return Err(
                    "oauth client_secret_env does not name a usable environment variable"
                        .to_string(),
                );
            }
            return match env(name).filter(|value| !value.trim().is_empty()) {
                Some(value) => Ok(Some(value)),
                None => Err(format!(
                    "oauth client_secret_env names environment variable {name}, which is not set"
                )),
            };
        }
        match self
            .client_secret
            .as_deref()
            .map(str::trim)
            .filter(|secret| !secret.is_empty())
        {
            None => Ok(None),
            Some(secret) => match parse_env_ref(secret) {
                Some(name) => match env(&name).filter(|value| !value.trim().is_empty()) {
                    Some(value) => Ok(Some(value)),
                    None => Err(format!(
                        "oauth client_secret references environment variable {name}, which is not set"
                    )),
                },
                None => Ok(Some(secret.to_string())),
            },
        }
    }

    /// Round 262: why the round-262 sign-in fields
    /// are unusable, if they are — values never
    /// echoed. Shared by config inspection, the
    /// installed-server problem check, and desktop
    /// sign-in, so every surface refuses the same
    /// shapes before anything is contacted.
    pub fn signin_problem(&self) -> Option<String> {
        if let Some(problem) =
            crate::oauth::oauth_callback_problem(self.callback_port, self.redirect_uri.as_deref())
        {
            return Some(problem);
        }
        if let Some(url) = self.auth_server_metadata_url.as_deref() {
            if let Some(problem) = crate::oauth::auth_server_metadata_url_problem(url) {
                return Some(problem);
            }
        }
        if self.has_client_secret()
            && self
                .client_id
                .as_deref()
                .is_none_or(|id| id.trim().is_empty())
        {
            return Some(
                "oauth client_secret is set without a client_id — a confidential                  client needs its pre-registered client_id; remove the secret                  for a public (PKCE-only) client"
                    .to_string(),
            );
        }
        if let Some(name) = self.client_secret_env.as_deref() {
            if !name.trim().is_empty() && !crate::provider::valid_api_key_env_name(name.trim()) {
                return Some(
                    "oauth client_secret_env does not name a usable environment variable"
                        .to_string(),
                );
            }
        }
        if let Some(secret) = self.client_secret.as_deref() {
            let secret = secret.trim();
            if !secret.is_empty()
                && parse_env_ref(secret).is_none()
                && (secret.chars().count() > 4096 || secret.chars().any(|c| c.is_control()))
            {
                return Some(
                    "oauth client_secret is not usable (at most 4096 characters,                      no control characters)"
                        .to_string(),
                );
            }
        }
        None
    }
}

/// One configured MCP server (mirrors the `mcp.json` entry shape).
///
/// Round 261: Serialize/Deserialize are manual
/// so OpenCode v2 spellings load instead of
/// failing or vanishing: `disabled: true`
/// (either disable spelling sticks),
/// `oauth: false` (header/API-key servers —
/// it used to fail the whole config load),
/// local `cwd`, `environment` (alias `env`),
/// `protocol` / `codemode` / `pool`, and a
/// `command` array. Wrong-typed values still
/// fail the load by field name, never echoing
/// the value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct McpServerConfig {
    /// `"streamable-http"`, `"sse"` or `"stdio"`.
    pub transport: Option<String>,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    /// `"oauth"` for browser sign-in servers. Never a token.
    pub auth: Option<String>,
    /// OAuth registration identifiers (no secrets; see
    /// [`McpOAuthConfig`]). Present once discovery/registration ran.
    pub oauth: Option<McpOAuthConfig>,
    pub enabled: bool,
    /// Extra HTTP headers for a remote server (round
    /// 227, OpenCode `headers`). Values may be
    /// secrets: sent to that server only, names only
    /// on every listing surface. `Authorization:
    /// Bearer …` is honoured as the bearer token;
    /// reserved transport headers are refused at
    /// connect (see `crate::mcp`).
    pub headers: BTreeMap<String, String>,
    /// Per-request timeout in milliseconds (round
    /// 227, our `timeout_ms` spelling). Absent
    /// keeps the caller's default (120s in
    /// chat/check, so a first `npx`/`uvx`
    /// download is not failed by OpenCode's 5s
    /// default); a configured value must be
    /// 100–600000 or the entry refuses to connect
    /// by name.
    pub timeout_ms: Option<u64>,
    /// OpenCode `timeout` (round 260): kept raw
    /// because it is either a scalar (ms, wins
    /// every purpose) or a per-purpose object
    /// (`{startup, catalog, execution}`) — an
    /// object here used to fail the whole config
    /// load through the old `timeout` alias on
    /// `timeout_ms`. Resolved by
    /// [`Self::scalar_timeout_ms`] /
    /// [`Self::timeout_overrides`] /
    /// [`Self::timeout_problem`].
    pub timeout: Option<Value>,
    /// Round 261: OpenCode `disabled` as
    /// written; either disable spelling sticks
    /// ([`Self::effective_enabled`]).
    pub disabled: Option<bool>,
    /// Round 261: OpenCode `oauth: false`.
    /// Serialized back as `"oauth": false`.
    pub oauth_disabled: bool,
    /// Round 261: local-server `cwd` as written.
    pub cwd: Option<String>,
    /// Round 261: local-server environment
    /// (`env` / OpenCode `environment`; values
    /// may be secrets, names only on listings).
    pub env: BTreeMap<String, String>,
    /// Round 261: OpenCode `protocol` /
    /// `codemode` / `pool` as written (see
    /// `crate::mcp::InstalledMcpServer::notes`).
    pub protocol: Option<String>,
    pub codemode: Option<bool>,
    pub pool: Option<bool>,
}

impl McpServerConfig {
    /// Round 261: `enabled: false` or
    /// `disabled: true` — either disable sticks.
    pub fn effective_enabled(&self) -> bool {
        self.enabled && self.disabled != Some(true)
    }
    /// Round 261: every field problem that
    /// should list-but-never-connect, joined
    /// (timeout shape, unusable protocol/cwd,
    /// `oauth: false` beside an OAuth
    /// declaration). Values never echoed.
    pub fn field_problem(&self) -> Option<String> {
        let mut problems: Vec<String> = Vec::new();
        if let Some(problem) = self.timeout_problem() {
            problems.push(problem);
        }
        if let Some(protocol) = &self.protocol {
            if !matches!(protocol.as_str(), "auto" | "legacy" | "2026-07-28") {
                problems.push("protocol is not auto, legacy or 2026-07-28".to_string());
            }
        }
        if self.oauth_disabled && self.auth.as_deref() == Some("oauth") {
            problems.push(
                "oauth is false but auth declares OAuth sign-in — remove \
                 one of them where the server is defined"
                    .to_string(),
            );
        }
        if let Some(cwd) = &self.cwd {
            if cwd.trim().is_empty()
                || cwd.chars().count() > 4096
                || cwd.chars().any(|c| c.is_control())
            {
                problems.push(
                    "cwd is not a usable directory path (non-empty, no \
                     control characters)"
                        .to_string(),
                );
            }
        }
        // Round 262: unusable OAuth sign-in fields
        // (callback_port/redirect_uri/metadata URL/
        // secret-without-client) list but never
        // sign in half-configured. Only when this
        // entry actually declares OAuth — a header
        // server with stray fields is not blocked.
        if self.auth.as_deref() == Some("oauth") && !self.oauth_disabled {
            if let Some(problem) = self.oauth.as_ref().and_then(|oauth| oauth.signin_problem()) {
                problems.push(problem);
            }
        }
        (!problems.is_empty()).then(|| problems.join("; "))
    }
    /// Scalar timeout: `timeout_ms`, else a
    /// scalar `timeout`. Range is checked by
    /// [`Self::timeout_problem`] / connect.
    pub fn scalar_timeout_ms(&self) -> Option<u64> {
        self.timeout_ms
            .or_else(|| self.timeout.as_ref().and_then(Value::as_u64))
    }
    /// Per-purpose overrides from a `timeout`
    /// object (usable fields only).
    pub fn timeout_overrides(&self) -> crate::mcp::McpTimeoutOverrides {
        match &self.timeout {
            Some(value @ Value::Object(_)) => {
                let mut warnings = Vec::new();
                crate::mcp::parse_mcp_timeout_object(value, "timeout", &mut warnings)
            }
            _ => crate::mcp::McpTimeoutOverrides::default(),
        }
    }
    /// Why the configured timeout is unusable, if
    /// it is (listed, never connected
    /// half-configured; values never echoed
    /// beyond the round-227 range message).
    pub fn timeout_problem(&self) -> Option<String> {
        match &self.timeout {
            None | Some(Value::Null) => None,
            Some(value @ Value::Object(_)) => {
                let mut warnings = Vec::new();
                crate::mcp::parse_mcp_timeout_object(value, "timeout", &mut warnings);
                (!warnings.is_empty()).then(|| warnings.join("; "))
            }
            Some(value) => match value.as_u64() {
                Some(_) => None,
                None => Some(
                    "timeout is not a whole number of milliseconds or a timeout object".to_string(),
                ),
            },
        }
    }
}

impl Serialize for McpServerConfig {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        if let Some(transport) = &self.transport {
            map.serialize_entry("type", transport)?;
        }
        if let Some(url) = &self.url {
            map.serialize_entry("url", url)?;
        }
        if let Some(command) = &self.command {
            map.serialize_entry("command", command)?;
        }
        if !self.args.is_empty() {
            map.serialize_entry("args", &self.args)?;
        }
        if let Some(auth) = &self.auth {
            map.serialize_entry("auth", auth)?;
        }
        if self.oauth_disabled {
            map.serialize_entry("oauth", &false)?;
        } else if let Some(oauth) = &self.oauth {
            map.serialize_entry("oauth", oauth)?;
        }
        map.serialize_entry("enabled", &self.enabled)?;
        if let Some(disabled) = self.disabled {
            map.serialize_entry("disabled", &disabled)?;
        }
        if let Some(cwd) = &self.cwd {
            map.serialize_entry("cwd", cwd)?;
        }
        if !self.env.is_empty() {
            map.serialize_entry("env", &self.env)?;
        }
        if !self.headers.is_empty() {
            map.serialize_entry("headers", &self.headers)?;
        }
        if let Some(timeout_ms) = self.timeout_ms {
            map.serialize_entry("timeout_ms", &timeout_ms)?;
        }
        if let Some(timeout) = &self.timeout {
            map.serialize_entry("timeout", timeout)?;
        }
        if let Some(protocol) = &self.protocol {
            map.serialize_entry("protocol", protocol)?;
        }
        if let Some(codemode) = self.codemode {
            map.serialize_entry("codemode", &codemode)?;
        }
        if let Some(pool) = self.pool {
            map.serialize_entry("pool", &pool)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for McpServerConfig {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default, rename = "type")]
            transport: Option<String>,
            #[serde(default)]
            url: Option<String>,
            #[serde(default)]
            command: Option<Value>,
            #[serde(default)]
            args: Vec<String>,
            #[serde(default)]
            auth: Option<String>,
            #[serde(default)]
            oauth: Option<Value>,
            #[serde(default = "default_true")]
            enabled: bool,
            #[serde(default)]
            disabled: Option<bool>,
            #[serde(default)]
            cwd: Option<String>,
            #[serde(default)]
            env: BTreeMap<String, String>,
            #[serde(default)]
            environment: BTreeMap<String, String>,
            #[serde(default)]
            headers: BTreeMap<String, String>,
            #[serde(default)]
            timeout_ms: Option<u64>,
            #[serde(default)]
            timeout: Option<Value>,
            #[serde(default)]
            protocol: Option<String>,
            #[serde(default)]
            codemode: Option<bool>,
            #[serde(default)]
            pool: Option<bool>,
        }
        let raw = Raw::deserialize(deserializer)?;
        let (command, mut args) = match raw.command {
            None | Some(Value::Null) => (None, raw.args),
            Some(Value::String(command)) => (Some(command), raw.args),
            Some(Value::Array(parts)) => {
                let mut strings = Vec::new();
                for part in parts {
                    match part.as_str() {
                        Some(part) => strings.push(part.to_string()),
                        None => {
                            return Err(serde::de::Error::custom(
                                "command array contains a non-string",
                            ))
                        }
                    }
                }
                match strings.split_first() {
                    Some((first, rest)) => {
                        let mut merged = rest.to_vec();
                        merged.extend(raw.args);
                        (Some(first.clone()), merged)
                    }
                    None => (None, raw.args),
                }
            }
            Some(_) => {
                return Err(serde::de::Error::custom(
                    "command is not a string or string array",
                ))
            }
        };
        let _ = &mut args;
        let (oauth, oauth_disabled) = match raw.oauth {
            None | Some(Value::Null) => (None, false),
            Some(Value::Bool(false)) => (None, true),
            Some(value @ Value::Object(_)) => (
                Some(
                    serde_json::from_value::<McpOAuthConfig>(value)
                        .map_err(serde::de::Error::custom)?,
                ),
                false,
            ),
            Some(_) => return Err(serde::de::Error::custom("oauth is not an object or false")),
        };
        let mut env = raw.environment;
        env.extend(raw.env);
        Ok(McpServerConfig {
            transport: raw.transport,
            url: raw.url,
            command,
            args,
            auth: raw.auth,
            oauth,
            enabled: raw.enabled,
            headers: raw.headers,
            timeout_ms: raw.timeout_ms,
            timeout: raw.timeout,
            disabled: raw.disabled,
            oauth_disabled,
            cwd: raw.cwd,
            env,
            protocol: raw.protocol,
            codemode: raw.codemode,
            pool: raw.pool,
        })
    }
}

fn default_true() -> bool {
    true
}

/// Whole-app configuration.
/// Round 341: native `default_model` /
/// `small_model` accept the expanded selector
/// object `{providerID, model, variant}` beside
/// the string form (a hand-copied OpenCode root
/// value must not make the whole config
/// unloadable); the stored form stays the plain
/// reference and a variant is not retained, as
/// at the OpenCode root. An unusable object is
/// a deserialize error naming the field shape
/// only, so `boc config validate` still fails.
fn deserialize_model_selector<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let (selector, _problems) = crate::small_model::parse_model_selector(&value);
            match selector {
                Some(selector) => Ok(Some(selector.reference)),
                None => Err(serde::de::Error::custom(
                    "model value is not a \"<provider>/<model>\" string or a {providerID, model} object",
                )),
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<ProviderConfig>,
    /// `"<provider>/<model>"`, e.g. `"openai/gpt-5"`
    /// (round 341: the expanded selector object
    /// also deserializes, stored as the plain
    /// reference).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_model_selector"
    )]
    pub default_model: Option<String>,
    /// Small model (round 224, OpenCode parity):
    /// `"<provider>/<model>"` for lightweight jobs —
    /// session title generation and compaction
    /// summaries — instead of the turn model. Absent
    /// (the default) keeps titles derived locally and
    /// summaries on the turn model. Also read live
    /// from trusted OpenCode config layers; a project
    /// `opencode.json` cannot set it (see
    /// `crate::small_model`; round 341 the
    /// expanded selector object deserializes
    /// the same way as `default_model`).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_model_selector"
    )]
    pub small_model: Option<String>,
    /// Default primary agent (round 229, OpenCode
    /// `default_agent`): the agent a turn starts
    /// with when none is picked (`--agent` / the
    /// desktop picker / explicit Plan mode win).
    /// Also read live from trusted OpenCode layers;
    /// a project `default_agent` applies only when
    /// no trusted/user layer sets one and only to a
    /// project/built-in agent (see
    /// `crate::merged_config` and
    /// `crate::agents::resolve_default_agent`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_agent: Option<String>,
    /// MCP servers by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mcp: BTreeMap<String, McpServerConfig>,
    /// Optional update-manifest URL for the check-only updater
    /// (`crate::update`). Absent (the default) means no endpoint is
    /// configured and checks report exactly that — there is no
    /// built-in release channel yet. `BOC_UPDATE_URL` overrides it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_url: Option<String>,
    /// Explicit opt-in for project hooks (`<root>/.boc/hooks.json`).
    /// Default false: a cloned repository's hooks are shell code
    /// and must not run until the user enables them (Settings →
    /// Project context). `BOC_ENABLE_PROJECT_HOOKS` overrides.
    /// User hooks (`<config_dir>/hooks.json`) are always enabled.
    #[serde(default, skip_serializing_if = "is_false")]
    pub enable_project_hooks: bool,
    /// Explicit opt-in for project custom tools
    /// (`.boc/tools/*.json`, `.opencode/tools/*.json`,
    /// round 371). Default false: a cloned repository's
    /// tool manifests name code to run and must not execute
    /// until the user enables them (Settings → Project
    /// context). `BOC_ENABLE_PROJECT_TOOLS` overrides.
    /// User/global tools are always enabled (still
    /// permission-gated per call).
    #[serde(default, skip_serializing_if = "is_false")]
    pub enable_project_tools: bool,
    /// Opt-in: closing the desktop window hides it to the system
    /// tray instead of quitting (Settings → Desktop). Default
    /// false — close quits, as users expect, until they ask for
    /// tray behaviour. The shell only honours this when a tray
    /// icon actually exists, so the window can never be hidden
    /// with no way back.
    #[serde(default, skip_serializing_if = "is_false")]
    pub close_to_tray: bool,
    /// User pricing overrides for cost estimation, USD per
    /// million tokens, keyed `"<preset>::<model>"`,
    /// `"<preset>/<model>"`, or a bare model id. Wins over
    /// provider-reported pricing and the free flag (see
    /// `crate::usage`); absent models keep unknown cost rather
    /// than a guessed figure.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_pricing: BTreeMap<String, crate::usage::ModelPricing>,
    /// Default sampling temperature for chat turns (round 63),
    /// 0–2. Absent (the default) sends no `temperature` field at
    /// all — some models reject it, so it is opt-in only. A
    /// `boc chat --temperature` flag wins over this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Default nucleus-sampling cutoff for chat turns
    /// (round 75), 0–1, sent as `top_p`. Absent (the
    /// default) sends no `top_p` field at all — some models
    /// reject it, and providers generally advise adjusting
    /// temperature or top-p rather than both, so it is
    /// opt-in only. A `boc chat --top-p` flag wins over
    /// this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    /// Default candidate-pool size for chat turns (round
    /// 81), 1–1000, sent as `top_k` on every provider
    /// call. Absent (the default) sends no `top_k` field
    /// at all — it is not in the OpenAI spec, so strict
    /// endpoints may reject it and it is opt-in only;
    /// zero is invalid (endpoints disagree on whether it
    /// disables the pool). A `boc chat --top-k` flag wins
    /// over this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    /// Default relative-probability floor for chat turns
    /// (round 82), above 0 and at most 1, sent as `min_p`
    /// on every provider call. Absent (the default) sends
    /// no `min_p` field at all — it is not in the OpenAI
    /// spec, so strict endpoints may reject it and it is
    /// opt-in only; zero is invalid (it would disable the
    /// floor, which unset already spells). A
    /// `boc chat --min-p` flag wins over this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f32>,
    /// Default frequency penalty for chat turns (round 76),
    /// -2 to 2, sent as `frequency_penalty`: positive values
    /// penalise tokens by how often they already appeared.
    /// Absent (the default) sends no field at all — some
    /// models reject it, so it is opt-in only. A
    /// `boc chat --frequency-penalty` flag wins per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f32>,
    /// Default presence penalty for chat turns (round 76),
    /// -2 to 2, sent as `presence_penalty`: positive values
    /// penalise tokens that appeared at all, however often.
    /// Absent sends no field; a `boc chat
    /// --presence-penalty` flag wins per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
    /// Default per-call output-token cap for chat turns
    /// (round 63), sent as `max_tokens`. Absent (the default)
    /// sends no cap. A `boc chat --max-output-tokens` flag wins
    /// over this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u32>,
    /// Default sampling seed for chat turns (round 65),
    /// 0–2147483647, sent as `seed` on every provider call.
    /// Absent (the default) sends no `seed` field at all — a
    /// seed asks the provider for reproducible sampling, it
    /// does not guarantee it, and some endpoints reject the
    /// field, so it is opt-in only. A `boc chat --seed` flag
    /// wins over this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// Default reasoning effort for chat turns (round 66):
    /// `minimal`/`low`/`medium`/`high`/`max`, sent as
    /// `reasoning_effort` on every provider call. Stored as a
    /// raw string so a hand-edited bad value is a named error
    /// (inspection + chat refusal), not a config parse
    /// failure. Absent (the default) sends no field at all —
    /// a non-reasoning model may ignore or reject it, so it
    /// is opt-in only. A `boc chat --reasoning-effort` flag
    /// wins over this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// Default parallel-tool-calls ask for chat turns (round
    /// 77), sent as `parallel_tool_calls` only when tools are
    /// offered: `false` asks the model for one tool call per
    /// completion (some models mishandle parallel calls),
    /// `true` explicitly allows several. Absent (the default)
    /// sends no field at all — some endpoints reject it, so it
    /// is opt-in only, and `false` is a real stored value,
    /// distinct from absent. A `boc chat
    /// --parallel-tool-calls` flag wins over this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
    /// Default stop sequences for chat turns (round 78):
    /// 1–4 delimiters sent as the `stop` array on every
    /// provider call, asking the provider to halt generation
    /// when one appears. Absent (the default) sends no field
    /// at all — some endpoints reject it, so it is opt-in
    /// only, and an empty list is invalid (unset instead).
    /// A `boc chat --stop` flag list replaces this whole,
    /// never merges with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_sequences: Option<Vec<String>>,
    /// Default response format for chat turns (round 79):
    /// `text`/`json`, sent as `response_format`
    /// (`{"type":"text"}` / `{"type":"json_object"}`) on
    /// agent steps and subagent children — never on
    /// compaction summaries, which stay prose. Stored as a
    /// raw string so a hand-edited bad value is a named
    /// error (inspection + chat refusal), not a config
    /// parse failure. Absent (the default) sends no field
    /// at all — some endpoints reject it, so it is opt-in
    /// only, and `text` is a real stored value, distinct
    /// from absent. A `boc chat --response-format` flag
    /// wins over this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
    /// Default tool choice for chat turns (round 80):
    /// `auto`/`none`/`required`, sent as `tool_choice`
    /// only when tools are offered. Stored as a raw string
    /// so a hand-edited bad value is a named error
    /// (inspection + chat refusal), not a config parse
    /// failure. Absent (the default) keeps the
    /// pre-round-80 `tool_choice: "auto"` beside offered
    /// tools; `auto` is a real stored value, distinct
    /// from absent, because a `--tool-choice auto` flag
    /// must be able to beat a standing `none`/`required`.
    /// A request, not enforcement: `required` applies to
    /// every completion, so a standing `required` can end
    /// turns at the step cap. A `boc chat --tool-choice`
    /// flag wins over this per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<String>,
    /// JSON-config custom agents (round 221, OpenCode
    /// parity): the `"agent": { "<name>": {...} }` map,
    /// kept raw so saving config never erases an agent
    /// definition; `crate::agents` parses/validates it
    /// at discovery time. Prompt bodies and permission
    /// patterns in here are never shown by config
    /// inspection (names only).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agent: BTreeMap<String, Value>,
    /// Same, under the `"agents"` spelling; when both
    /// maps name one agent, a valid `"agents"` entry
    /// wins (round 296, see `crate::agents`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agents: BTreeMap<String, Value>,
    /// Deprecated `"mode"` agent map (round 296):
    /// entries load as primary agents at discovery
    /// (`crate::agents`); kept raw like `agent` so
    /// saving/importing never erases a definition.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mode: BTreeMap<String, Value>,
    /// JSON-config custom commands (round 231,
    /// OpenCode parity): the `"command":
    /// { "<name>": {...} }` map, kept raw so saving
    /// config never erases a command definition;
    /// `crate::commands` parses/validates it at
    /// discovery time. Templates in here are never
    /// shown by config inspection (names only).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub command: BTreeMap<String, Value>,
    /// Same, under the `"commands"` spelling; when
    /// both maps name one command, a valid
    /// `"commands"` entry wins (round 296, see
    /// `crate::commands`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub commands: BTreeMap<String, Value>,
    /// Formatter settings (round 222, OpenCode
    /// parity): the `"formatter"` value kept raw
    /// (`true`/`false`/named-entry object) so saving
    /// config never erases it; `crate::formatters`
    /// parses/validates it at discovery time.
    /// Commands and environment values in here are
    /// never shown by config inspection (names
    /// only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formatter: Option<Value>,
    /// Providers never loaded/used (round 227,
    /// OpenCode `disabled_providers`): preset,
    /// config-only and trusted-layer ids alike.
    /// Wins over `enabled_providers`. The merged
    /// view unions every layer's list (a disable
    /// sticks; see `crate::merged_config`), and a
    /// project config may only add to it
    /// (tighten-only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_providers: Vec<String>,
    /// Allowlist (round 227, OpenCode
    /// `enabled_providers`): when set non-empty,
    /// only these provider ids may be used; every
    /// other provider is ignored/refused. Absent
    /// or empty means no allowlist (an empty list
    /// must not brick every provider — a deviation
    /// from a literal reading, warned about in
    /// merged discovery). The merged view
    /// intersects every layer's list, so no layer
    /// can widen another's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled_providers: Option<Vec<String>>,
    /// Top-level permission rules (round 228,
    /// OpenCode `permission`): a decision string
    /// for every tool, or a map of tool to a
    /// decision / nested pattern map, kept raw so
    /// saving config never erases it;
    /// `crate::merged_config` parses/validates it
    /// at discovery time as a per-turn overlay
    /// (user layer may loosen; project config
    /// tightens only; never persisted into the
    /// permission rule file). Patterns in here
    /// are never shown by config inspection
    /// (tool names only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<Value>,
    /// Native V2 permission rules (round 294,
    /// OpenCode `permissions`): the ordered
    /// `{action, resource, effect}` array, kept
    /// raw so saving config never erases it;
    /// `crate::merged_config` parses/validates it
    /// at discovery as a per-turn overlay after
    /// the V1 `permission` map. Resources are
    /// never shown by config inspection (action
    /// names/effects only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<Value>,
    /// Extra instruction files (round 232,
    /// OpenCode `instructions`): an array of
    /// relative paths/globs (resolved against the
    /// project) and, from this trusted layer,
    /// `~/…`/absolute paths, kept raw so saving
    /// config never erases it;
    /// `crate::merged_config` validates it at
    /// discovery and `crate::instructions` loads
    /// the files after the `AGENTS.md` chain.
    /// URL entries are not fetched (dropped with
    /// a warning at discovery).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<Value>,
    /// Extra skill directories (round 265,
    /// OpenCode `skills`): the v2 array of local
    /// directories / HTTP catalog URLs, or the v1
    /// `{paths, urls}` object, kept raw so saving
    /// config never erases it;
    /// `crate::merged_config` validates it at
    /// discovery and `crate::skills` loads the
    /// local directories at the highest
    /// precedence. HTTP catalog entries are not
    /// fetched (dropped with a warning at
    /// discovery).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<Value>,
    /// Context-compaction settings (round 233,
    /// OpenCode `compaction`): the
    /// `{auto, prune, reserved}` object kept raw
    /// so saving config never erases it;
    /// `crate::merged_config` validates it at
    /// discovery and `crate::compaction` resolves
    /// it per turn. Trusted layers only — a
    /// project `compaction` is ignored with a
    /// warning (a checkout must not decide when
    /// history is summarized or pruned).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction: Option<Value>,
    /// Undo-snapshot capture (round 234,
    /// OpenCode `snapshots`, current spelling):
    /// kept raw so saving config never erases
    /// it; `crate::merged_config` validates it
    /// at discovery. Trusted layers only — a
    /// project value is ignored with a warning
    /// (a checkout must not switch off the undo
    /// safety net).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshots: Option<Value>,
    /// Legacy v1 spelling of `snapshots`
    /// (round 234); when both are usable
    /// booleans in one layer, this one wins,
    /// matching OpenCode's translation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<Value>,
    /// Tool-result truncation (round 235,
    /// OpenCode `tool_output`): the
    /// `{max_lines, max_bytes}` object kept raw
    /// so saving config never erases it;
    /// `crate::merged_config` validates it at
    /// discovery and `crate::tools` applies it
    /// per turn. Trusted/user layers set it;
    /// project config may only lower the limits
    /// (tighten-only), never raise them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_output: Option<Value>,
    /// Shell for agent/`!shell` calls and
    /// terminal tabs (round 236, OpenCode
    /// `shell`): kept raw so saving config never
    /// erases it; `crate::merged_config`
    /// validates it at discovery. Trusted layers
    /// only — a project value is ignored with a
    /// warning (a shell value is a command to
    /// spawn, and a checkout must not choose it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<Value>,
    /// Global tool enable/disable (round 237,
    /// OpenCode top-level `tools`): the
    /// `{tool: true|false}` map kept raw so saving
    /// config never erases it;
    /// `crate::merged_config` validates it at
    /// discovery. Trusted/user layers may enable
    /// or disable; project config may only
    /// disable (a checkout must not re-enable a
    /// tool the user switched off).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Value>,
    /// File-discovery ignore globs (round 238,
    /// OpenCode `watcher`): the
    /// `{ignore: [glob, ...]}` object kept raw so
    /// saving config never erases it;
    /// `crate::merged_config` validates it at
    /// discovery and `crate::tools` prunes the
    /// search/`@` walks with it. Entries union
    /// across layers incl. project (ignoring more
    /// is tighten-only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watcher: Option<Value>,
    /// Update-check mode (round 239, OpenCode
    /// `update`): `"disable"` / `"notify"` /
    /// `"auto"` kept raw so saving config never
    /// erases it; `crate::merged_config`
    /// validates it at discovery. Trusted layers
    /// only — a project value is ignored with a
    /// warning (OpenCode ignores project-level
    /// `update` too). `auto` checks + notifies
    /// only here; installation is not implemented.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<Value>,
    /// Legacy v1 spelling of `update` (round
    /// 239): `true` / `false` / `"notify"`. A
    /// usable `update` in the same layer wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autoupdate: Option<Value>,
    /// OpenCode `share` mode (round 370):
    /// `"manual"` (default) / `"auto"` (recognised,
    /// not applied — no hosted sync) / `"disabled"`
    /// (share creation refused; a project
    /// `disabled` sticks over this). Carried raw
    /// like `update`; `crate::merged_config`
    /// validates and merges it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<Value>,
    /// Policy statements (round 240, OpenCode
    /// `policies`): the ordered
    /// `{action, resource, effect}` array kept
    /// raw so saving config never erases it;
    /// `crate::merged_config` validates it at
    /// discovery and `crate::policies` enforces
    /// it (binary, tighten-only, broader layers
    /// override narrower). Resource patterns are
    /// never shown by config inspection (counts
    /// only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policies: Option<Value>,
    /// Global MCP timeout defaults (round 260,
    /// our user-config spelling of OpenCode's
    /// `mcp.timeout`): a `{startup, catalog,
    /// execution}` object or a scalar ms integer
    /// (catalog + execution, the v1
    /// `experimental.mcp_timeout` meaning), kept
    /// raw; `crate::merged_config` validates it
    /// at discovery. Trusted/user layers only —
    /// a project value is ignored with a warning
    /// (a checkout must not stall or starve the
    /// user's MCP servers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_timeout: Option<Value>,
    /// Language-server config (round 279,
    /// OpenCode `lsp`): `true` / `false` / a
    /// per-server object (`disabled`, `command`,
    /// `env`, `initialization`) kept raw so saving
    /// config never erases it;
    /// `crate::merged_config` validates it at
    /// discovery and `crate::lsp` applies it.
    /// Trusted/user layers may enable and define
    /// commands; project config may only disable
    /// (a server command is code execution).
    /// Omitting it does not disable the on-demand
    /// gated tool here (see `crate::lsp`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lsp: Option<Value>,
    /// Worktree parent directory (round 289,
    /// OpenCode `worktree`): the
    /// `{directory: "..."}` object kept raw so
    /// saving config never erases it;
    /// `crate::merged_config` validates it at
    /// discovery and `crate::worktrees` resolves
    /// it per repo. Trusted layers only — a
    /// project value is ignored with a warning
    /// (a checkout must not choose where on disk
    /// another checkout is written).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<Value>,
    /// Subagent nesting depth (round 290,
    /// OpenCode `subagent_depth`): a whole
    /// number kept raw so a wrong-typed value
    /// warns at discovery instead of failing
    /// the whole config load; `0` prevents
    /// all subagent launches, `1` is the
    /// default, above 1 caps at 1 with a
    /// warning (nested children not built).
    /// Trusted/user layers set it; project
    /// config may only lower it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent_depth: Option<Value>,
    /// Image attachment limits (round 291,
    /// OpenCode `attachment`): the
    /// `{image: {auto_resize, max_width,
    /// max_height, max_base64_bytes}}` object
    /// kept raw; `crate::merged_config` validates
    /// it at discovery. Trusted/user layers set
    /// it; project config may only tighten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<Value>,
    /// Image limits, native V2 spelling (round
    /// 292, OpenCode `media`): same raw
    /// `{image: {...}}` object as `attachment`;
    /// a valid `media` field wins over
    /// `attachment` within a layer. Trusted/user
    /// layers set it; project may only tighten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<Value>,
    /// Cache warming (round 326, OpenCode
    /// top-level `warming`): `true`/`false`/an
    /// object with `prompt`/`interval`/
    /// `duration`, kept raw so saving config
    /// never erases it; `crate::merged_config`
    /// validates it at discovery. Trusted/user
    /// layers may enable it (carried and
    /// warned as not applied \u{2014} billed
    /// warming requests are parked, none is
    /// sent); a project value may only disable
    /// it. The prompt text is never displayed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warming: Option<Value>,
    /// Web search (round 342, OpenCode top-level
    /// `websearch`): `false` / `true` / an object
    /// with `provider` (`random` / `exa` /
    /// `tavily`), kept raw so saving config never
    /// erases it; `crate::merged_config` validates
    /// it at discovery. Trusted/user layers may
    /// select a provider (keys from the user's
    /// environment only, never stored here); a
    /// project value may only disable it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub websearch: Option<Value>,
    /// Experimental settings (round 240): kept
    /// raw; `experimental.policies` (240) and
    /// `experimental.mcp_timeout` (260) are read
    /// here, other keys are preserved untouched
    /// and named (never valued) by inspection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experimental: Option<Value>,
    /// Round 240: effective merged policies in
    /// evaluation order, installed by
    /// `crate::merged_config` on its in-memory
    /// view. Never serialized — saving user
    /// config cannot bake another layer's
    /// policies into it. When empty,
    /// [`Self::provider_disabled_reason`] falls
    /// back to this file's own raw
    /// `policies`/`experimental.policies`.
    #[serde(skip)]
    pub effective_policies: crate::policies::PolicySettings,
    /// Round 260: effective merged global MCP
    /// timeout defaults, installed by
    /// `crate::merged_config` on its in-memory
    /// view. Never serialized. When empty,
    /// [`Self::mcp_timeouts_in_force`] falls back
    /// to this file's own raw `mcp_timeout` /
    /// `experimental.mcp_timeout`.
    #[serde(skip)]
    pub effective_mcp_timeouts: crate::mcp::McpTimeoutSettings,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// `<config_dir>/better-opencode` for the current OS, if determinable.
pub fn default_config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("better-opencode"))
}

impl AppConfig {
    /// Load `<config_dir>/config.json`; a missing file yields defaults.
    pub fn load(config_dir: impl AsRef<Path>) -> Result<Self> {
        Self::load_from(config_dir.as_ref().join("config.json"))
    }

    /// Load from an explicit file; a missing file yields defaults.
    pub fn load_from(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config {}", path.display()))?;
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        serde_json::from_str(&text).with_context(|| format!("parsing config {}", path.display()))
    }

    /// Save to `<config_dir>/config.json` (dirs created). Returns path.
    pub fn save(&self, config_dir: impl AsRef<Path>) -> Result<PathBuf> {
        let path = config_dir.as_ref().join("config.json");
        self.save_to(&path)?;
        Ok(path)
    }

    /// Save to an explicit file (parent dirs created).
    pub fn save_to(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(path, format!("{text}\n"))
            .with_context(|| format!("writing config {}", path.display()))?;
        Ok(())
    }

    pub fn provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == id)
    }

    /// Why provider `id` must not be contacted under
    /// this config's enable/disable lists (round
    /// 227), or `None` when it may. `disabled_providers`
    /// wins over the `enabled_providers` allowlist,
    /// as in OpenCode. Listing surfaces still show a
    /// disabled provider (marked); every surface
    /// that would contact one refuses with this
    /// reason instead — nothing silently falls back
    /// to another provider, because that would send
    /// conversation content somewhere unchosen.
    /// Round 240: policies in force for this
    /// config — the merged effective set when
    /// discovery installed one, else this file's
    /// own raw statements (parsed without
    /// warnings; discovery/inspection name the
    /// problems).
    pub fn policies_in_force(&self) -> crate::policies::PolicySettings {
        if !self.effective_policies.is_empty() {
            return self.effective_policies.clone();
        }
        let mut root = serde_json::Map::new();
        if let Some(value) = &self.policies {
            root.insert("policies".to_string(), value.clone());
        }
        if let Some(value) = &self.experimental {
            root.insert("experimental".to_string(), value.clone());
        }
        if root.is_empty() {
            return crate::policies::PolicySettings::default();
        }
        let mut warnings = Vec::new();
        crate::policies::PolicySettings {
            statements: crate::policies::parse_policies_root(&root, "user", &mut warnings),
        }
    }

    /// Round 260: global MCP timeout defaults in
    /// force for this config — the merged
    /// effective set when discovery installed
    /// one, else this file's own raw
    /// `mcp_timeout` / `experimental.mcp_timeout`
    /// (parsed without warnings; discovery and
    /// inspection name the problems).
    pub fn mcp_timeouts_in_force(&self) -> crate::mcp::McpTimeoutSettings {
        if !self.effective_mcp_timeouts.is_empty() {
            return self.effective_mcp_timeouts.clone();
        }
        let mut root = serde_json::Map::new();
        if let Some(value) = &self.mcp_timeout {
            root.insert("mcp_timeout".to_string(), value.clone());
        }
        if let Some(value) = &self.experimental {
            root.insert("experimental".to_string(), value.clone());
        }
        if root.is_empty() {
            return crate::mcp::McpTimeoutSettings::default();
        }
        let mut warnings = Vec::new();
        crate::mcp::parse_mcp_timeouts_root(&root, "user", &mut warnings)
    }

    pub fn provider_disabled_reason(&self, id: &str) -> Option<String> {
        // Round 240: a `provider.use` policy deny
        // refuses like the lists below (broader
        // layers already overrode narrower ones
        // in the merged evaluation order).
        if self.policies_in_force().provider_denied(id) {
            return Some(format!(
                "provider {id:?} is denied by a provider.use policy in config — \
                 remove or lift that policy statement to use it"
            ));
        }
        if self.disabled_providers.iter().any(|p| p == id) {
            return Some(format!(
                "provider {id:?} is disabled by disabled_providers in config — \
                 remove it from that list to use it"
            ));
        }
        if let Some(enabled) = &self.enabled_providers {
            // An empty allowlist here is the merged
            // intersection of non-empty lists that
            // share nothing: no provider may run.
            // (A single layer writing `[]` is
            // normalised away with a warning in
            // merged discovery / import, so a copied
            // template cannot brick everything.)
            if !enabled.iter().any(|p| p == id) {
                return Some(format!(
                    "provider {id:?} is not in the enabled_providers allowlist \
                     in config — add it there (or remove the allowlist) to use it"
                ));
            }
        }
        None
    }

    pub fn provider_enabled(&self, id: &str) -> bool {
        self.provider_disabled_reason(id).is_none()
    }

    /// OAuth registration state recorded for an MCP server, if any.
    pub fn mcp_oauth(&self, server_id: &str) -> Option<&McpOAuthConfig> {
        self.mcp.get(server_id).and_then(|s| s.oauth.as_ref())
    }

    /// Record OAuth registration state for an MCP server (creating a
    /// minimal remote entry if the server is not configured yet).
    /// Identifiers only — tokens/client secrets go to the OS keyring.
    pub fn set_mcp_oauth(&mut self, server_id: &str, oauth: McpOAuthConfig) {
        let server = self
            .mcp
            .entry(server_id.to_string())
            .or_insert_with(|| McpServerConfig {
                transport: Some("streamable-http".into()),
                enabled: true,
                ..Default::default()
            });
        server.auth = Some("oauth".into());
        server.oauth = Some(oauth);
        // Round 261: recording a registration is
        // an explicit sign-in act; it clears a
        // previous `oauth: false`.
        server.oauth_disabled = false;
    }

    /// Insert or replace a provider by id.
    /// Round 278: the variant declared for
    /// `provider/model#name` in trusted/user config,
    /// if any. Exact provider/model/name match only —
    /// never guessed from another model.
    pub fn model_variant(
        &self,
        provider_id: &str,
        model_id: &str,
        name: &str,
    ) -> Option<&crate::variants::ModelVariant> {
        self.providers
            .iter()
            .find(|p| p.id == provider_id)?
            .model_variants
            .get(model_id)?
            .iter()
            .find(|v| v.name == name)
    }

    /// Round 278: declared variant labels for one
    /// provider (`model#variant`, disabled marked),
    /// names only for listings. Round 313: a
    /// variant's request overrides ride the label
    /// by name (`acme-1#deep body metadata;
    /// headers X-Team`), values never shown.
    pub fn declared_variant_labels(&self, provider_id: &str) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(provider) = self.providers.iter().find(|p| p.id == provider_id) {
            for (model, variants) in &provider.model_variants {
                for variant in variants {
                    let request = if variant.disabled {
                        None
                    } else {
                        variant.request_label()
                    };
                    out.push(format!(
                        "{model}#{}{}{}",
                        variant.name,
                        request.map(|label| format!(" {label}")).unwrap_or_default(),
                        if variant.disabled { " (disabled)" } else { "" }
                    ));
                }
            }
        }
        out
    }

    pub fn upsert_provider(&mut self, provider: ProviderConfig) {
        match self.providers.iter_mut().find(|p| p.id == provider.id) {
            Some(existing) => *existing = provider,
            None => self.providers.push(provider),
        }
    }
}

// ---------------------------------------------------------------------
// Config inspection (round 49): `boc config [show|validate|path]`.
//
// Serde ignores unknown fields, so a typo'd key (`defualt_model`,
// `enable_project_hook`, a provider's `baseUrl`) used to do nothing
// at all, silently — the setting simply never took effect and
// nothing said why. Inspection walks the raw JSON beside the parsed
// config and names every key the app does not read, with a
// did-you-mean for close spellings. It also reports the effective
// config with secrets redacted (literal API keys by presence only,
// MCP args by count only, URL credentials/query/fragment stripped),
// so the output is safe to paste into a bug report. Read-only: a
// missing file is defaults, and nothing is created.
// ---------------------------------------------------------------------

/// Keys [`AppConfig`] reads at the top level of `config.json`.
pub const KNOWN_TOP_LEVEL_KEYS: &[&str] = &[
    "providers",
    "default_model",
    "small_model",
    "default_agent",
    "mcp",
    "update_url",
    "enable_project_hooks",
    "enable_project_tools",
    "close_to_tray",
    "model_pricing",
    "temperature",
    "top_p",
    "top_k",
    "min_p",
    "frequency_penalty",
    "presence_penalty",
    "max_output_tokens",
    "seed",
    "reasoning_effort",
    "parallel_tool_calls",
    "stop_sequences",
    "response_format",
    "tool_choice",
    "agent",
    "agents",
    "mode",
    "command",
    "commands",
    "formatter",
    "disabled_providers",
    "enabled_providers",
    "permission",
    "permissions",
    "instructions",
    "skills",
    "compaction",
    "snapshots",
    "snapshot",
    "tool_output",
    "shell",
    "tools",
    "watcher",
    "update",
    "autoupdate",
    "share",
    "policies",
    "experimental",
    "mcp_timeout",
    "lsp",
    "worktree",
    "subagent_depth",
    "attachment",
    "media",
    "warming",
    "websearch",
];
const KNOWN_PROVIDER_KEYS: &[&str] = &[
    "id",
    "name",
    "base_url",
    "api_key",
    "api_key_env",
    "api_key_env_fallbacks",
    "models",
    "headers",
    "model_variants",
    "disabled_models",
    "timeouts",
    "set_cache_key",
    "body",
    "model_request",
    "model_wire_ids",
    "model_metadata",
    "compatibility",
    "cache_ttl",
    "reasoning_effort",
    "text_verbosity",
    "service_tier",
    "parallel_tool_calls",
    "temperature",
    "top_p",
    "frequency_penalty",
    "presence_penalty",
    "top_k",
    "min_p",
    "seed",
    "max_tokens",
    "stop_sequences",
    "response_format",
    "tool_choice",
    "encoding",
    "transport",
    "compaction_type",
    "cache_warming",
];
const KNOWN_MCP_KEYS: &[&str] = &[
    "type",
    "url",
    "command",
    "args",
    "auth",
    "oauth",
    "enabled",
    "disabled",
    "cwd",
    "env",
    "environment",
    "headers",
    "timeout",
    "timeout_ms",
    "protocol",
    "codemode",
    "pool",
];
const KNOWN_OAUTH_KEYS: &[&str] = &[
    "client_id",
    "issuer",
    "resource",
    "scopes",
    // Round 262: OpenCode v2 sign-in fields.
    // `client_secret` is read in memory only and
    // never written back (see McpOAuthConfig);
    // inspection warns on a literal one.
    "callback_port",
    "redirect_uri",
    "auth_server_metadata_url",
    "client_secret_env",
    "client_secret",
];
const KNOWN_PRICING_KEYS: &[&str] = &[
    "input_per_million",
    "output_per_million",
    // Round 315/316: cache rates and context
    // bands in a native pricing override.
    "cache_read_per_million",
    "cache_write_per_million",
    "cost_tiers",
];

/// One key present in the file that the app never reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnknownConfigKey {
    /// Where it sits, e.g. `providers[0]`, `mcp.github.oauth`, or
    /// `(top level)`.
    pub path: String,
    pub key: String,
    /// The known key it most likely meant, when one is close.
    pub suggestion: Option<String>,
}

/// One configured provider, secret-free.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProviderSummary {
    pub id: String,
    pub name: Option<String>,
    /// Credentials/query/fragment stripped (see [`redact_url`]).
    pub base_url: Option<String>,
    /// Presence only — the value never enters the report.
    pub has_literal_api_key: bool,
    pub api_key_env: Option<String>,
    /// Round 299: fallback credential variable
    /// names after `api_key_env`, valid names
    /// only (an unusable entry is never echoed).
    pub api_key_env_fallbacks: Vec<String>,
    /// Whether any variable in the chain is set
    /// (non-empty); `null` when no usable
    /// `api_key_env`/fallback is configured.
    pub api_key_env_set: Option<bool>,
    pub models: Vec<String>,
    /// Round 226: configured header names only —
    /// values (which may be secrets or `{env:…}`
    /// references) never enter the report.
    pub headers: Vec<String>,
    /// Round 278: declared variant labels
    /// (`model#variant`), names only.
    pub model_variants: Vec<String>,
    /// Round 295: model ids disabled in config
    /// (`models.<id>.disabled`), names only.
    pub disabled_models: Vec<String>,
    /// Round 309: configured provider timeouts
    /// (millisecond counts / `false` — safe to
    /// report; absent fields keep standing limits).
    pub timeouts: crate::provider::ProviderTimeouts,
    /// Round 310: configured `setCacheKey`
    /// (`true`/`false`/absent — safe to report;
    /// the derived key value never is).
    pub set_cache_key: Option<bool>,
    /// Round 311: configured `body` field names
    /// that may be sent (sanitized; values never
    /// enter the report).
    pub body_keys: Vec<String>,
    /// Round 312: per-model override labels
    /// (model + body/header names only).
    pub model_request: Vec<String>,
    /// Round 314: model alias labels
    /// (`alias -> wire`) that may be sent.
    pub model_wire_ids: Vec<String>,
    /// Round 315: model metadata labels (name,
    /// limits, prices, capabilities) that may
    /// apply.
    pub model_metadata: Vec<String>,
    /// Round 317: provider compatibility label
    /// (`reasoningField …`, field names only).
    pub compatibility: String,
    /// Round 319: provider cache ttl that may
    /// apply (empty when unset/unusable).
    pub cache_ttl: String,
    /// Round 320: provider reasoning effort
    /// that may apply (empty when unset/unusable).
    pub reasoning_effort: String,
    /// Round 321: provider text verbosity
    /// that may apply (empty when unset/unusable).
    pub text_verbosity: String,
    /// Round 329: provider service tier label
    /// (empty when unset/unusable/Experiential).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub service_tier: String,
    /// Round 330: provider parallel-tool-calls
    /// default (absent when unset/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
    /// Round 331: provider temperature
    /// default (absent when
    /// unset/unusable/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Round 332: provider top-p default
    /// (absent when
    /// unset/unusable/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    /// Round 333: provider
    /// frequency-penalty default (absent
    /// when unset/unusable/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f32>,
    /// Round 333: provider
    /// presence-penalty default (absent
    /// when unset/unusable/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
    /// Round 334: provider top-k default
    /// (absent when
    /// unset/unusable/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    /// Round 334: provider min-p default
    /// (absent when
    /// unset/unusable/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f32>,
    /// Round 335: provider seed default
    /// (absent when unset/unusable/
    /// Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// Round 336: provider max-tokens
    /// default (absent when unset/
    /// unusable/Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// Round 337: provider stop-sequences
    /// count (absent when unset/unusable/
    /// Experiential; sequences themselves
    /// are user text and never listed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_sequence_count: Option<usize>,
    /// Round 338: provider response-format
    /// default (absent when unset/unusable/
    /// Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
    /// Round 338: provider tool-choice
    /// default (absent when unset/unusable/
    /// Experiential).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<String>,
    /// Round 323: provider encoding label
    /// (empty when unset/unusable/Experiential).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub encoding: String,
    /// Round 324: provider transport label
    /// (`http` / `websocket (falls back to
    /// HTTP)`; empty when unset/unusable/
    /// Experiential).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub transport: String,
    /// Round 325: provider compaction type
    /// label (`summary` / `native (falls back
    /// to summary)`; empty when
    /// unset/unusable/Experiential).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub compaction_type: String,
    /// Round 326: provider cache warming
    /// label (`disabled` / `enabled (not
    /// applied \u{2014} no warming requests
    /// sent)`; empty when unset/unusable/
    /// Experiential).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cache_warming: String,
}

/// OAuth registration identifiers for one MCP server (no secrets;
/// tokens live in the OS keyring by design).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct McpOAuthSummary {
    pub client_id: Option<String>,
    pub issuer: Option<String>,
    pub resource: Option<String>,
    pub scopes: Vec<String>,
    /// Round 262: configured callback port (a
    /// number the user configured, safe to show).
    pub callback_port: Option<u16>,
    /// Round 262: presence only — the loopback
    /// path is the user's config, but listings
    /// keep the presence-only rule for OAuth
    /// fields beyond the port.
    pub has_redirect_uri: bool,
    /// Round 262: presence only.
    pub has_auth_server_metadata_url: bool,
    /// Round 262: a client secret is configured
    /// (either spelling) — presence only, the
    /// value never enters the report.
    pub has_client_secret: bool,
    /// Round 262: env var name holding the
    /// secret, when that spelling is used (a
    /// name, safe to show).
    pub client_secret_env: Option<String>,
}

/// One configured MCP server, secret-free: `args` are counted, not
/// shown, because an arg can be a token (`--api-key …`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct McpSummary {
    pub id: String,
    pub transport: Option<String>,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args_count: usize,
    pub auth: Option<String>,
    pub enabled: bool,
    pub oauth: Option<McpOAuthSummary>,
    /// Round 227: configured header names only.
    pub headers: Vec<String>,
    /// Round 227: configured per-request timeout.
    pub timeout_ms: Option<u64>,
    /// Round 260: per-purpose timeout overrides.
    pub timeouts: crate::mcp::McpTimeoutOverrides,
    /// Round 261: `oauth: false`, local `cwd`
    /// (a path the user configured), env names
    /// only, and `protocol`/`codemode`/`pool`
    /// as written.
    pub oauth_disabled: bool,
    pub cwd: Option<String>,
    pub env: Vec<String>,
    pub protocol: Option<String>,
    pub codemode: Option<bool>,
    pub pool: Option<bool>,
}

/// The parsed config as it takes effect, redacted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EffectiveConfig {
    pub default_model: Option<String>,
    /// Round 224: as stored in this file. The
    /// effective small model may also come from a
    /// trusted OpenCode layer (see
    /// `crate::small_model`); Settings and
    /// `boc chat --dry-run` report the merged value.
    pub small_model: Option<String>,
    /// Round 229: as stored in this file. The
    /// effective default agent may also come from
    /// a trusted OpenCode layer (or, tighten-only,
    /// a project layer); `boc agents` and Settings
    /// report the merged value.
    pub default_agent: Option<String>,
    pub providers: Vec<ProviderSummary>,
    pub mcp: Vec<McpSummary>,
    /// The config-file value, redacted; the environment can
    /// override it (see [`ConfigEnvironment`]).
    pub update_url: Option<String>,
    pub enable_project_hooks: bool,
    pub enable_project_tools: bool,
    pub close_to_tray: bool,
    pub model_pricing: BTreeMap<String, crate::usage::ModelPricing>,
    /// Sampling defaults (round 63); `null` = not sent, the
    /// provider's own default applies.
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub top_k: Option<u32>,
    pub min_p: Option<f32>,
    pub frequency_penalty: Option<f32>,
    pub presence_penalty: Option<f32>,
    pub max_output_tokens: Option<u32>,
    pub seed: Option<i64>,
    pub reasoning_effort: Option<String>,
    pub parallel_tool_calls: Option<bool>,
    pub stop_sequences: Option<Vec<String>>,
    pub response_format: Option<String>,
    pub tool_choice: Option<String>,
    /// JSON-config agent names (round 221) per map,
    /// names only — prompts/permission patterns never
    /// enter the inspection report.
    pub agent: Vec<String>,
    pub agents: Vec<String>,
    /// Deprecated `"mode"` map names (round 296).
    pub mode: Vec<String>,
    /// JSON-config command names (round 231) per
    /// map, names only — templates never enter the
    /// inspection report.
    pub command: Vec<String>,
    pub commands: Vec<String>,
    /// Formatter setting (round 222), redacted:
    /// `true`/`false` as stored, an object as its
    /// entry names only (commands/environment
    /// values never enter the report), any other
    /// shape as `"invalid"`, absent as `null`.
    pub formatter: Option<Value>,
    /// Round 227: as stored in this file (the
    /// effective lists may be tightened further by
    /// trusted/project layers; see merged config).
    pub disabled_providers: Vec<String>,
    pub enabled_providers: Option<Vec<String>>,
    /// Permission setting (round 228), redacted:
    /// a decision string as stored, an object as
    /// its normalized tool names only (patterns
    /// never enter the report), any other shape
    /// as `"invalid"`, absent as `null`.
    pub permission: Option<Value>,
    /// Permissions setting (round 294), redacted:
    /// an array as its usable rules' action names
    /// and effects (resources never enter the
    /// report), any other shape as `"invalid"`,
    /// absent as `null`.
    pub permissions: Option<Value>,
    /// Instructions setting (round 232), redacted:
    /// an array as its entries with URL entries
    /// redacted (credentials/query/fragment
    /// stripped; they are not fetched), any other
    /// shape as `"invalid"`, absent as `null`.
    pub instructions: Option<Value>,
    /// Skills setting (round 265), redacted: an
    /// array as its entries with URL entries
    /// redacted (they are not fetched), a v1
    /// object as its `paths`/`urls` the same way
    /// plus other key names, any other shape as
    /// `"invalid"`, absent as `null`.
    pub skills: Option<Value>,
    /// Compaction setting (round 233), redacted:
    /// an object as its usable `auto`/`prune`/
    /// `reserved` fields plus the names of any
    /// other keys (values of unknown keys never
    /// enter the report), any other shape as
    /// `"invalid"`, absent as `null`.
    pub compaction: Option<Value>,
    /// Snapshots setting (round 234), redacted:
    /// a boolean as stored, any other shape as
    /// `"invalid"`, absent as `null` (the value
    /// itself is never echoed when unusable).
    pub snapshots: Option<Value>,
    /// Legacy `snapshot` spelling, same shape.
    pub snapshot: Option<Value>,
    /// Tool-output setting (round 235), redacted:
    /// an object as its usable `max_lines`/
    /// `max_bytes` fields plus the names of any
    /// other keys, any other shape as
    /// `"invalid"`, absent as `null`.
    pub tool_output: Option<Value>,
    /// Shell setting (round 236), redacted: a
    /// usable shell name/path as stored, any
    /// other shape as `"invalid"`, absent as
    /// `null` (an unusable value is never
    /// echoed).
    pub shell: Option<Value>,
    /// Tools setting (round 237), redacted: an
    /// object as its usable normalized
    /// tool→boolean entries, any other shape as
    /// `"invalid"`, absent as `null`.
    pub tools: Option<Value>,
    /// Watcher setting (round 238), redacted: an
    /// object as its usable `ignore` patterns
    /// plus the names of any other keys, any
    /// other shape as `"invalid"`, absent as
    /// `null`.
    pub watcher: Option<Value>,
    /// Update mode (round 239), redacted: a
    /// usable `"disable"`/`"notify"`/`"auto"` as
    /// stored, any other shape as `"invalid"`,
    /// absent as `null`.
    pub update: Option<Value>,
    /// Legacy `autoupdate` (round 239), redacted:
    /// `true`/`false`/`"notify"` as stored, any
    /// other shape as `"invalid"`, absent `null`.
    pub autoupdate: Option<Value>,
    /// Share mode (round 370), redacted: a usable
    /// `"manual"`/`"auto"`/`"disabled"` as stored,
    /// any other shape as `"invalid"`, absent
    /// `null`.
    pub share: Option<Value>,
    /// Policies (round 240), redacted: statement
    /// count + counts by action/effect (resource
    /// patterns never enter the report), any
    /// other shape as `"invalid"`, absent `null`.
    pub policies: Option<Value>,
    /// Experimental (round 240), redacted: the
    /// legacy `experimental.policies` counts plus
    /// other key names, any other shape as
    /// `"invalid"`, absent `null`.
    pub experimental: Option<Value>,
    /// Global MCP timeout defaults (round 260),
    /// redacted: usable purpose fields (counts),
    /// any other shape as `"invalid"`, absent
    /// `null`.
    pub mcp_timeout: Option<Value>,
    /// Language-server config (round 279),
    /// redacted: a boolean as stored, an object as
    /// its per-server summary (disabled flags,
    /// command/env/initialization presence, env
    /// names only), any other shape as
    /// `"invalid"`, absent `null`.
    pub lsp: Option<Value>,
    /// Worktree setting (round 289), redacted:
    /// an object as its usable `directory` plus
    /// the names of any other keys, any other
    /// shape as `"invalid"`, absent as `null`
    /// (an unusable directory is never echoed).
    pub worktree: Option<Value>,
    /// Subagent depth (round 290), redacted:
    /// a usable whole number as stored, any
    /// other shape as `"invalid"`, absent as
    /// `null` (an unusable value is never
    /// echoed).
    pub subagent_depth: Option<Value>,
    /// Attachment limits (round 291), redacted:
    /// usable `image` fields (a boolean and
    /// counts) plus other key names, any other
    /// shape as `"invalid"`, absent as `null`.
    pub attachment: Option<Value>,
    /// Media limits (round 292), redacted like
    /// `attachment`; absent as `null`.
    pub media: Option<Value>,
    /// Warming (round 326), redacted: the
    /// label (`disabled` / `enabled (not
    /// applied \u{2014} no warming requests
    /// sent)` plus usable timing; the prompt
    /// never enters the report), any other
    /// shape as `"invalid"`, absent as `null`.
    pub warming: Option<Value>,
    /// Websearch (round 342), redacted: the label
    /// (`disabled` / `provider exa` / …; keys are
    /// environment-only and never enter the
    /// report), any other shape as `"invalid"`,
    /// absent as `null`.
    pub websearch: Option<Value>,
}

/// Environment overrides that change what the file alone says.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigEnvironment {
    /// `BOC_ENABLE_PROJECT_HOOKS`: parsed override, whether a set
    /// value was unrecognized (and so ignored), and the result.
    pub project_hooks_env_var: String,
    pub project_hooks_env_override: Option<bool>,
    pub project_hooks_env_unrecognized: bool,
    pub project_hooks_effective: Option<bool>,
    /// `BOC_ENABLE_PROJECT_TOOLS`: same contract.
    pub project_tools_env_var: String,
    pub project_tools_env_override: Option<bool>,
    pub project_tools_env_unrecognized: bool,
    pub project_tools_effective: Option<bool>,
    /// `BOC_UPDATE_URL` wins over `update_url` when set non-empty
    /// (placeholder values count as unconfigured, as in
    /// [`crate::update::resolve_endpoint`]).
    pub update_env_var: String,
    pub update_env_set: bool,
    pub update_effective_url: Option<String>,
    /// `"env"`, `"config"`, or `"none"`.
    pub update_source: String,
}

/// Full read-only inspection of `<config_dir>/config.json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigInspection {
    pub config_dir: String,
    pub config_path: String,
    pub exists: bool,
    pub bytes: Option<u64>,
    /// File exists but is empty/whitespace: defaults apply, as in
    /// [`AppConfig::load_from`].
    pub empty: bool,
    /// Parsed, no errors, and no unknown keys. Warnings (e.g. a
    /// literal API key) do not clear this — they are advice, and
    /// `boc doctor` already treats them that way.
    pub ok: bool,
    pub parse_ok: bool,
    pub unknown_keys: Vec<UnknownConfigKey>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// `null` when the file does not parse — there is no effective
    /// config to report, and guessing defaults would lie.
    pub config: Option<EffectiveConfig>,
    pub environment: ConfigEnvironment,
}

/// Strip credentials, query and fragment from a URL for display.
/// An unparseable value is never echoed raw (it could be a key
/// pasted into the wrong field).
pub fn redact_url(raw: &str) -> String {
    match url::Url::parse(raw.trim()) {
        Ok(mut parsed) => {
            let had_query = parsed.query().is_some();
            let had_fragment = parsed.fragment().is_some();
            let _ = parsed.set_username("");
            let _ = parsed.set_password(None);
            parsed.set_query(None);
            parsed.set_fragment(None);
            let mut out = parsed.to_string();
            if had_query {
                out.push_str("?[redacted]");
            }
            if had_fragment {
                out.push_str("#[redacted]");
            }
            out
        }
        Err(_) => "[unparseable URL — value not shown]".to_string(),
    }
}

/// Why a provider endpoint URL is unusable, if it is. R10-02: delegate to
/// the runtime provider validation (single source of truth) so config
/// validation/`boc doctor` and the request path agree on `*.localhost`,
/// credentials, query/fragment and whitespace. The raw URL is never echoed.
pub(crate) fn endpoint_problem(base_url: &str) -> Option<String> {
    crate::provider::endpoint_problem(base_url)
}

fn endpoint_problem_label(raw_url: &str, label: &str) -> Option<String> {
    let parsed = match url::Url::parse(raw_url) {
        Ok(parsed) => parsed,
        Err(_) => return Some(format!("{label} is not a valid URL")),
    };
    match parsed.scheme() {
        "https" => None,
        "http" => {
            let loopback = match parsed.host() {
                Some(url::Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                None => false,
            };
            if loopback {
                None
            } else {
                Some(format!("{label} is cleartext http to a remote host"))
            }
        }
        scheme => Some(format!(
            "{label} uses scheme {scheme:?}; expected https (http only for loopback)"
        )),
    }
}

fn normalize_key(key: &str) -> String {
    key.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb))
                .min(row[j] + 1)
                .min(next + 1);
            prev = next;
        }
    }
    row[b.len()]
}

/// The known key an unknown one most likely meant: an exact match
/// ignoring case/`_`/`-` (`baseUrl` → `base_url`) wins, otherwise
/// the closest spelling within edit distance 2.
fn suggest_key(key: &str, known: &[&str]) -> Option<String> {
    let normalized = normalize_key(key);
    if let Some(exact) = known.iter().find(|k| normalize_key(k) == normalized) {
        return Some((*exact).to_string());
    }
    known
        .iter()
        .map(|k| (edit_distance(key, k), *k))
        .filter(|(distance, _)| *distance <= 2)
        .min()
        .map(|(_, k)| k.to_string())
}

fn collect_unknown(
    path: &str,
    object: &serde_json::Map<String, Value>,
    known: &[&str],
    out: &mut Vec<UnknownConfigKey>,
) {
    for key in object.keys() {
        if !known.contains(&key.as_str()) {
            out.push(UnknownConfigKey {
                path: path.to_string(),
                key: key.clone(),
                suggestion: suggest_key(key, known),
            });
        }
    }
}

/// Every key in the raw config JSON that the app does not read.
/// Only the shapes the app itself writes are walked (top level,
/// `providers[]`, `mcp.<id>` + its `oauth`, `model_pricing.<id>`);
/// a wrong-typed section is the parse error's job, not this walk's.
pub fn unknown_config_keys(root: &Value) -> Vec<UnknownConfigKey> {
    let mut out = Vec::new();
    let Some(obj) = root.as_object() else {
        return out;
    };
    collect_unknown("(top level)", obj, KNOWN_TOP_LEVEL_KEYS, &mut out);
    if let Some(providers) = obj.get("providers").and_then(Value::as_array) {
        for (index, provider) in providers.iter().enumerate() {
            if let Some(provider) = provider.as_object() {
                collect_unknown(
                    &format!("providers[{index}]"),
                    provider,
                    KNOWN_PROVIDER_KEYS,
                    &mut out,
                );
            }
        }
    }
    if let Some(mcp) = obj.get("mcp").and_then(Value::as_object) {
        for (id, server) in mcp {
            if let Some(server) = server.as_object() {
                collect_unknown(&format!("mcp.{id}"), server, KNOWN_MCP_KEYS, &mut out);
                if let Some(oauth) = server.get("oauth").and_then(Value::as_object) {
                    collect_unknown(
                        &format!("mcp.{id}.oauth"),
                        oauth,
                        KNOWN_OAUTH_KEYS,
                        &mut out,
                    );
                }
            }
        }
    }
    if let Some(pricing) = obj.get("model_pricing").and_then(Value::as_object) {
        for (id, entry) in pricing {
            if let Some(entry) = entry.as_object() {
                collect_unknown(
                    &format!("model_pricing.{id}"),
                    entry,
                    KNOWN_PRICING_KEYS,
                    &mut out,
                );
            }
        }
    }
    out
}

/// Redacted display form of a raw `permission`
/// value (round 228): tool names / a decision
/// word only, never a pattern. Parser warnings
/// (tool/key names only) go to `warnings`.
pub fn permission_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    match value {
        Value::String(text) => match crate::permissions::Decision::parse(text) {
            Some(decision) => Value::String(decision.as_str().to_string()),
            None => {
                warnings
                    .push("permission value is not allow, ask or deny and is ignored".to_string());
                Value::String("invalid".to_string())
            }
        },
        Value::Object(_) => {
            let rules = crate::agents::parse_permission_json(value, warnings);
            let mut tools: Vec<String> = Vec::new();
            for rule in rules {
                if !tools.contains(&rule.tool) {
                    tools.push(rule.tool);
                }
            }
            Value::Array(tools.into_iter().map(Value::String).collect())
        }
        _ => {
            warnings.push("permission value is not a map or decision and is ignored".to_string());
            Value::String("invalid".to_string())
        }
    }
}

/// Redacted display form of a raw native V2
/// `permissions` value (round 294): usable rules
/// as `"<action>:<effect>"` in order (the action
/// as written for MCP rules, gate name otherwise;
/// resources never enter the report), any other
/// shape as `"invalid"`. Parser warnings
/// (action names only) go to `warnings`.
pub fn permissions_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    if !value.is_array() {
        warnings.push(
            "permissions value is not an array of {action, resource, effect} rules and is ignored"
                .to_string(),
        );
        return Value::String("invalid".to_string());
    }
    let rules = crate::agents::parse_permissions_array_json(value, warnings);
    Value::Array(
        rules
            .into_iter()
            .map(|rule| {
                let tool = rule.tool.strip_prefix("mcp-v2:").unwrap_or(&rule.tool);
                Value::String(format!("{tool}:{}", rule.decision.as_str()))
            })
            .collect(),
    )
}

/// Redacted display form of the `instructions`
/// setting (round 232) for inspection/`config
/// get`: entries as written, except URL entries
/// (credentials/query/fragment stripped — they
/// are not fetched) and unusable entries
/// (`"<invalid>"`, value never echoed). A
/// non-array shape displays as `"invalid"`.
pub fn instructions_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    match value {
        Value::Array(entries) => {
            let mut out = Vec::new();
            let mut invalid = false;
            let mut urls = false;
            for entry in entries {
                match entry.as_str().map(str::trim) {
                    Some(text)
                        if !text.is_empty()
                            && text.len() <= 512
                            && !text.chars().any(char::is_control) =>
                    {
                        if text.starts_with("http://") || text.starts_with("https://") {
                            urls = true;
                            out.push(Value::String(redact_url(text)));
                        } else {
                            out.push(Value::String(text.to_string()));
                        }
                    }
                    _ => {
                        invalid = true;
                        out.push(Value::String("<invalid>".to_string()));
                    }
                }
            }
            if invalid {
                warnings
                    .push("an instructions entry is not a usable path and is ignored".to_string());
            }
            if urls {
                warnings
                    .push("URL instructions entries are not fetched and are ignored".to_string());
            }
            Value::Array(out)
        }
        _ => {
            warnings.push("instructions value is not an array and is ignored".to_string());
            Value::String("invalid".to_string())
        }
    }
}

/// Redacted display form of the `skills`
/// setting (round 265) for inspection/`config
/// get`: the v2 array as its entries with URL
/// entries redacted (credentials/query/fragment
/// stripped — HTTP catalogs are not fetched) and
/// unusable entries as `"<invalid>"` (value never
/// echoed); the v1 `{paths, urls}` object the
/// same way per list, other keys by name only. A
/// non-array/non-object shape displays as
/// `"invalid"`.
pub fn skills_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    fn entries(list: &[Value], warnings: &mut Vec<String>) -> Vec<Value> {
        let mut out = Vec::new();
        let mut invalid = false;
        let mut urls = false;
        for entry in list {
            match entry.as_str().map(str::trim) {
                Some(text)
                    if !text.is_empty()
                        && text.len() <= 512
                        && !text.chars().any(char::is_control) =>
                {
                    if text.starts_with("http://") || text.starts_with("https://") {
                        urls = true;
                        out.push(Value::String(redact_url(text)));
                    } else {
                        out.push(Value::String(text.to_string()));
                    }
                }
                _ => {
                    invalid = true;
                    out.push(Value::String("<invalid>".to_string()));
                }
            }
        }
        if invalid {
            warnings.push("a skills entry is not a usable path and is ignored".to_string());
        }
        if urls {
            warnings.push(
                "URL skills entries (HTTP catalogs) are not fetched and are ignored".to_string(),
            );
        }
        out
    }
    match value {
        Value::Array(list) => Value::Array(entries(list, warnings)),
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            let mut other: Vec<String> = Vec::new();
            for (key, field) in map {
                match key.as_str() {
                    "paths" | "urls" => match field.as_array() {
                        Some(list) => {
                            out.insert(key.clone(), Value::Array(entries(list, warnings)));
                        }
                        None => {
                            warnings.push(format!("skills.{key} is not an array and is ignored"))
                        }
                    },
                    _ if key.len() <= 64
                        && key
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') =>
                    {
                        other.push(key.clone());
                    }
                    _ => other.push("<unusable key>".to_string()),
                }
            }
            if !other.is_empty() {
                other.sort();
                other.dedup();
                warnings.push(format!(
                    "skills keys {} are not applied here",
                    other.join(", ")
                ));
                out.insert(
                    "other_keys".to_string(),
                    Value::Array(other.into_iter().map(Value::String).collect()),
                );
            }
            Value::Object(out)
        }
        _ => {
            warnings.push(
                "skills value is not an array or a {paths, urls} object and is ignored".to_string(),
            );
            Value::String("invalid".to_string())
        }
    }
}

/// Redacted display form of the `compaction`
/// setting (round 233; `keep` / `buffer` /
/// `preserve_recent_tokens` round 263) for
/// inspection/`config get`: usable fields as
/// stored, other keys by name only (their
/// values could be anything pasted into the
/// wrong field), wrong-typed known fields
/// named in warnings and dropped. Both
/// spellings of one setting display as
/// stored, with the precedence named. A
/// non-object shape displays as `"invalid"`.
pub fn compaction_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    let Some(map) = value.as_object() else {
        warnings.push("compaction value is not an object and is ignored".to_string());
        return Value::String("invalid".to_string());
    };
    let mut out = serde_json::Map::new();
    let mut other: Vec<String> = Vec::new();
    let usable_key = |key: &str| {
        key.len() <= 64
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    for (key, field) in map {
        match key.as_str() {
            "auto" | "prune" => match field.as_bool() {
                Some(flag) => {
                    out.insert(key.clone(), Value::Bool(flag));
                }
                None => warnings.push(format!("compaction.{key} is not a boolean and is ignored")),
            },
            // Round 264: v1 tail-turn cap, shown
            // as stored when usable.
            "tail_turns" => match field.as_u64() {
                Some(value) if value <= 10_000 => {
                    out.insert(key.clone(), Value::from(value));
                }
                _ => warnings.push(
                    "compaction.tail_turns is not an integer from 0 to 10000 and is ignored"
                        .to_string(),
                ),
            },
            "reserved" | "preserve_recent_tokens" => match field.as_u64() {
                Some(value) if value <= 2_000_000 => {
                    out.insert(key.clone(), Value::from(value));
                }
                _ => warnings.push(format!(
                    "compaction.{key} is not an integer from 0 to 2000000 and is ignored"
                )),
            },
            "buffer" => match crate::compaction::parse_compaction_buffer(field) {
                Some(buffer) => {
                    out.insert(
                        key.clone(),
                        serde_json::to_value(buffer).unwrap_or(Value::Null),
                    );
                }
                None => warnings.push(
                    "compaction.buffer is not a percentage from 1% to 99% or an integer token count from 0 to 2000000 and is ignored"
                        .to_string(),
                ),
            },
            "keep" => match field.as_object() {
                Some(keep) => {
                    let mut shown = serde_json::Map::new();
                    for (sub_key, sub_field) in keep {
                        match sub_key.as_str() {
                            "tokens" => match sub_field.as_u64() {
                                Some(value) if value <= 2_000_000 => {
                                    shown.insert(sub_key.clone(), Value::from(value));
                                }
                                _ => warnings.push(
                                    "compaction.keep.tokens is not an integer from 0 to 2000000 and is ignored"
                                        .to_string(),
                                ),
                            },
                            _ if usable_key(sub_key) => {
                                other.push(format!("keep.{sub_key}"));
                            }
                            _ => other.push("keep.<unusable key>".to_string()),
                        }
                    }
                    if !keep.contains_key("tokens") {
                        warnings.push("compaction.keep has no tokens and is ignored".to_string());
                    }
                    if !shown.is_empty() {
                        out.insert(key.clone(), Value::Object(shown));
                    }
                }
                None => {
                    warnings.push("compaction.keep is not an object and is ignored".to_string())
                }
            },
            _ => {
                if usable_key(key) {
                    other.push(key.clone());
                } else {
                    other.push("<unusable key>".to_string());
                }
            }
        }
    }
    if out.contains_key("keep") && out.contains_key("preserve_recent_tokens") {
        warnings.push(
            "both compaction.keep.tokens and compaction.preserve_recent_tokens are set; keep.tokens wins"
                .to_string(),
        );
    }
    if out.contains_key("buffer") && out.contains_key("reserved") {
        warnings.push(
            "both compaction.buffer and compaction.reserved are set; buffer wins".to_string(),
        );
    }
    if !other.is_empty() {
        other.sort();
        other.dedup();
        warnings.push(format!(
            "compaction keys {} are not applied here",
            other.join(", ")
        ));
        out.insert(
            "other_keys".to_string(),
            Value::Array(other.into_iter().map(Value::String).collect()),
        );
    }
    Value::Object(out)
}

/// Redacted display form of a `snapshots` /
/// `snapshot` value (round 234): a boolean as
/// stored; anything else warns by key only
/// (the value could be a secret pasted into
/// the wrong field) and displays `"invalid"`.
pub fn snapshots_display_value(key: &str, value: &Value, warnings: &mut Vec<String>) -> Value {
    match value.as_bool() {
        Some(flag) => Value::Bool(flag),
        None => {
            warnings.push(format!("{key} is not a boolean and is ignored"));
            Value::String("invalid".to_string())
        }
    }
}

/// Redacted display form of the `tool_output`
/// setting (round 235), same shape as
/// [`compaction_display_value`]: usable
/// `max_lines`/`max_bytes` as stored, other
/// keys by name only, wrong-typed or
/// out-of-range known fields named in warnings
/// and dropped, non-object as `"invalid"`.
pub fn tool_output_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    let Some(map) = value.as_object() else {
        warnings.push("tool_output value is not an object and is ignored".to_string());
        return Value::String("invalid".to_string());
    };
    let mut out = serde_json::Map::new();
    let mut other: Vec<String> = Vec::new();
    for (key, field) in map {
        let cap = match key.as_str() {
            "max_lines" => Some(crate::tools::MAX_TOOL_OUTPUT_MAX_LINES as u64),
            "max_bytes" => Some(crate::tools::MAX_TOOL_OUTPUT_MAX_BYTES as u64),
            _ => None,
        };
        match cap {
            Some(cap) => match field.as_u64() {
                Some(n) if (1..=cap).contains(&n) => {
                    out.insert(key.clone(), Value::from(n));
                }
                _ => warnings.push(format!(
                    "tool_output.{key} is not an integer from 1 to {cap} and is ignored"
                )),
            },
            None => {
                if key.len() <= 64
                    && key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    other.push(key.clone());
                } else {
                    other.push("<unusable key>".to_string());
                }
            }
        }
    }
    if !other.is_empty() {
        other.sort();
        other.dedup();
        warnings.push(format!(
            "tool_output keys {} are not applied here",
            other.join(", ")
        ));
        out.insert(
            "other_keys".to_string(),
            Value::Array(other.into_iter().map(Value::String).collect()),
        );
    }
    Value::Object(out)
}

/// Redacted display form of the `shell` setting
/// (round 236): a usable shell name/path as
/// stored; anything else warns by key only (the
/// value could be a secret pasted into the wrong
/// field) and displays `"invalid"`.
pub fn shell_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    match value.as_str().map(crate::shell_escape::validate_shell) {
        Some(Ok(shell)) => Value::String(shell),
        Some(Err(problem)) => {
            warnings.push(format!("{problem} and is ignored"));
            Value::String("invalid".to_string())
        }
        None => {
            warnings.push("shell is not a string and is ignored".to_string());
            Value::String("invalid".to_string())
        }
    }
}

/// Redacted display form of the `tools` setting
/// (round 237): usable entries normalized to
/// registry names/globs with their booleans;
/// unusable entries warn by name and drop, a
/// non-object displays `"invalid"`.
pub fn tools_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    if !value.is_object() {
        warnings.push(
            "tools value is not an object and is ignored (expected a map of tool: true|false)"
                .to_string(),
        );
        return Value::String("invalid".to_string());
    }
    let toggles = crate::agents::parse_tools_json(value, warnings);
    Value::Object(
        toggles
            .into_iter()
            .map(|toggle| (toggle.name, Value::Bool(toggle.enabled)))
            .collect(),
    )
}

/// Redacted display form of the `watcher`
/// setting (round 238): usable `ignore`
/// patterns normalized, other key names listed
/// under `other_keys` (values never shown),
/// unusable entries warn by key and drop, a
/// non-object displays `"invalid"`.
pub fn watcher_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    if !value.is_object() {
        warnings.push(
            "watcher value is not an object and is ignored (expected {ignore: [glob, ...]})"
                .to_string(),
        );
        return Value::String("invalid".to_string());
    }
    let entries = crate::tools::parse_watcher_value(value, "user", warnings);
    let mut out = serde_json::Map::new();
    out.insert(
        "ignore".to_string(),
        Value::Array(
            entries
                .into_iter()
                .map(|entry| Value::String(entry.pattern))
                .collect(),
        ),
    );
    let other: Vec<String> = value
        .as_object()
        .map(|map| {
            map.keys()
                .filter(|key| key.as_str() != "ignore")
                .filter(|key| {
                    key.len() <= 64
                        && key
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if !other.is_empty() {
        out.insert(
            "other_keys".to_string(),
            Value::Array(other.into_iter().map(Value::String).collect()),
        );
    }
    Value::Object(out)
}

/// Redacted display form of the `update` /
/// `autoupdate` settings (round 239): a usable
/// value as stored (normalized for `update`);
/// anything else warns by key only and displays
/// `"invalid"` — the value is never echoed.
pub fn update_display_value(key: &str, value: &Value, warnings: &mut Vec<String>) -> Value {
    let mut local = Vec::new();
    let settings = if key == "update" {
        crate::update::parse_update_values(Some(value), None, "user", &mut local)
    } else {
        crate::update::parse_update_values(None, Some(value), "user", &mut local)
    };
    warnings.extend(local);
    match settings.mode {
        Some(mode) if key == "update" => Value::String(mode.as_str().to_string()),
        Some(crate::update::UpdateMode::Auto) => Value::Bool(true),
        Some(crate::update::UpdateMode::Disable) => Value::Bool(false),
        Some(crate::update::UpdateMode::Notify) => Value::String("notify".to_string()),
        None => Value::String("invalid".to_string()),
    }
}

/// Redacted display form of `share` (round
/// 370): a usable mode as stored; anything else
/// warns by key only and displays `"invalid"`.
pub fn share_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    let settings = crate::share::parse_share_value(Some(value), "user", warnings);
    match settings.mode {
        Some(mode) => Value::String(mode.as_str().to_string()),
        None => Value::String("invalid".to_string()),
    }
}

/// Redacted display form of `policies` /
/// `experimental` (round 240): counts by
/// action/effect only — resource patterns can
/// carry paths/command fragments and never
/// enter the report.
pub fn policies_display_value(key: &str, value: &Value, warnings: &mut Vec<String>) -> Value {
    crate::policies::policies_display_value(key, value, warnings)
}

/// Redacted display form of `mcp_timeout`
/// (round 260): usable purpose fields as counts
/// (a scalar shows as catalog + execution, its
/// meaning); anything else warns by key only
/// and displays `"invalid"`.
pub fn mcp_timeout_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    let mut root = serde_json::Map::new();
    root.insert("mcp_timeout".to_string(), value.clone());
    let mut local = Vec::new();
    let settings = crate::mcp::parse_mcp_timeouts_root(&root, "user", &mut local);
    warnings.extend(local);
    if settings.is_empty() {
        return Value::String("invalid".to_string());
    }
    let mut out = serde_json::Map::new();
    for (key, ms) in [
        ("startup", settings.startup_ms),
        ("catalog", settings.catalog_ms),
        ("execution", settings.execution_ms),
    ] {
        if let Some(ms) = ms {
            out.insert(key.to_string(), Value::from(ms));
        }
    }
    Value::Object(out)
}

/// Redacted display form of the `worktree`
/// setting (round 289): a usable `directory` as
/// stored plus other key names under
/// `other_keys` (values never shown); an
/// unusable directory warns by key only and
/// drops, a non-object displays `"invalid"`.
pub fn worktree_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    let Some(map) = value.as_object() else {
        warnings.push(
            "worktree value is not an object and is ignored (expected {directory: \"...\"})"
                .to_string(),
        );
        return Value::String("invalid".to_string());
    };
    let mut root = serde_json::Map::new();
    root.insert("worktree".to_string(), value.clone());
    let mut local = Vec::new();
    // Reuse the merged-config parser through a
    // one-layer root so inspection and discovery
    // agree on what is usable.
    let settings = crate::merged_config::parse_worktree_value(&root, "user", &mut local);
    warnings.extend(local);
    let mut out = serde_json::Map::new();
    if let Some(directory) = settings.directory {
        out.insert("directory".to_string(), Value::String(directory));
    }
    let other: Vec<String> = map
        .keys()
        .filter(|key| key.as_str() != "directory")
        .filter(|key| {
            key.len() <= 64
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .cloned()
        .collect();
    if !other.is_empty() {
        out.insert(
            "other_keys".to_string(),
            Value::Array(other.into_iter().map(Value::String).collect()),
        );
    }
    if out.is_empty() {
        return Value::String("invalid".to_string());
    }
    Value::Object(out)
}

/// Redacted display form of the
/// `subagent_depth` setting (round 290): a
/// usable whole number as stored; anything
/// else warns by key only and displays
/// `"invalid"` (the value is never echoed).
pub fn subagent_depth_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    match crate::subagent::parse_subagent_depth_value(value) {
        Ok(depth) => Value::from(depth),
        Err(problem) => {
            warnings.push(format!("{problem} and is ignored"));
            Value::String("invalid".to_string())
        }
    }
}

/// Redacted display form of the `attachment`
/// setting (round 291): usable `image` fields as
/// stored plus other key names under
/// `other_keys`; unusable fields warn by key
/// only and drop, a non-object (or no usable
/// field) displays `"invalid"`.
/// Round 326: redacted display for top-level
/// `warming` \u{2014} the label only (prompt text
/// never enters the report), `"invalid"` for
/// an unusable shape; warnings name fields.
pub fn warming_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    let (warming, problems) = crate::provider::parse_warming_value(value, "warming", true);
    warnings.extend(problems);
    match warming {
        Some(warming) => Value::String(warming.label()),
        None => Value::String("invalid".to_string()),
    }
}

/// Round 342: redacted display for top-level
/// `websearch` — the label only (a provider name
/// or `disabled`; keys never enter the report),
/// `"invalid"` for an unusable shape; warnings
/// name fields/providers only.
pub fn websearch_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    match crate::web::parse_websearch_value(value, "user", warnings) {
        Some(settings) => Value::String(settings.label()),
        None => Value::String("invalid".to_string()),
    }
}

pub fn attachment_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    image_limits_display_value("attachment", value, warnings)
}

/// Round 292: redacted display for the native V2
/// `media` spelling of the same limits.
pub fn media_display_value(value: &Value, warnings: &mut Vec<String>) -> Value {
    image_limits_display_value("media", value, warnings)
}

fn image_limits_display_value(top: &str, value: &Value, warnings: &mut Vec<String>) -> Value {
    let Some(map) = value.as_object() else {
        warnings.push(format!(
            "{top} value is not an object and is ignored (expected {{image: {{...}}}})"
        ));
        return Value::String("invalid".to_string());
    };
    let mut root = serde_json::Map::new();
    root.insert(top.to_string(), value.clone());
    let mut local = Vec::new();
    let settings = crate::merged_config::parse_attachment_value(&root, "user", &mut local);
    warnings.extend(local);
    let mut image = serde_json::Map::new();
    if let Some(value) = settings.auto_resize {
        image.insert("auto_resize".to_string(), Value::Bool(value));
    }
    if let Some(value) = settings.max_width {
        image.insert("max_width".to_string(), Value::from(value));
    }
    if let Some(value) = settings.max_height {
        image.insert("max_height".to_string(), Value::from(value));
    }
    if let Some(value) = settings.max_base64_bytes {
        image.insert("max_base64_bytes".to_string(), Value::from(value));
    }
    let mut out = serde_json::Map::new();
    if !image.is_empty() {
        out.insert("image".to_string(), Value::Object(image));
    }
    let mut other: Vec<String> = map
        .keys()
        .filter(|key| key.as_str() != "image")
        .filter(|key| {
            key.len() <= 64
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .cloned()
        .collect();
    if let Some(image_map) = map.get("image").and_then(Value::as_object) {
        other.extend(
            image_map
                .keys()
                .filter(|key| {
                    !matches!(
                        key.as_str(),
                        "auto_resize" | "max_width" | "max_height" | "max_base64_bytes"
                    )
                })
                .filter(|key| {
                    key.len() <= 64
                        && key
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                })
                .map(|key| format!("image.{key}")),
        );
    }
    if !other.is_empty() {
        out.insert(
            "other_keys".to_string(),
            Value::Array(other.into_iter().map(Value::String).collect()),
        );
    }
    if out.is_empty() {
        return Value::String("invalid".to_string());
    }
    Value::Object(out)
}

fn summarize(
    config: &AppConfig,
    env: &dyn Fn(&str) -> Option<String>,
) -> (EffectiveConfig, Vec<String>, Vec<String>) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let providers = config
        .providers
        .iter()
        .map(|provider| {
            if provider.id.trim().is_empty() {
                errors.push("a provider has an empty id".to_string());
            } else if !seen.insert(provider.id.clone()) {
                errors.push(format!("duplicate provider id {:?}", provider.id));
            }
            let has_literal_api_key = provider
                .api_key
                .as_deref()
                .is_some_and(|k| !k.trim().is_empty());
            if has_literal_api_key {
                warnings.push(format!(
                    "provider {:?} stores its API key in plain text in config.json \
                     (prefer Settings/OS keyring or api_key_env; rotate it if this \
                     file was ever shared)",
                    provider.id
                ));
            }
            if let Some(base_url) = provider
                .base_url
                .as_deref()
                .map(str::trim)
                .filter(|u| !u.is_empty())
            {
                if let Some(problem) = endpoint_problem(base_url) {
                    errors.push(format!("provider {:?}: {problem}", provider.id));
                }
            }
            for (name, value) in &provider.headers {
                if let Some(problem) = header_problem(name, value) {
                    errors.push(format!("provider {:?}: {problem}", provider.id));
                }
            }
            // Round 299: an unusable fallback entry
            // warns by field name only and is never
            // echoed or looked up.
            if provider
                .api_key_env_fallbacks
                .iter()
                .any(|name| !crate::provider::valid_api_key_env_name(name.trim()))
            {
                warnings.push(format!(
                    "provider {:?} api_key_env_fallbacks has an entry that is not a usable environment variable name; it was ignored",
                    provider.id
                ));
            }
            // Round 304: a hand-edited native config
            // deserializes declared variants directly,
            // bypassing the declaration parser's
            // validation. An unusable variant `stop`
            // list is an inspection error naming
            // provider/model/variant/field only — the
            // sequences are user text and are never
            // echoed, and application validates again
            // so they never reach the wire.
            for (model, variants) in &provider.model_variants {
                for variant in variants {
                    if variant.options.stop_sequences.is_some()
                        && variant.options.validated_stop_sequences().is_none()
                    {
                        errors.push(format!(
                            "provider {:?} model {model:?} variant {:?} stop_sequences is invalid (fix or remove it in config.json)",
                            provider.id, variant.name
                        ));
                    }
                    // Round 313: same inspection for a
                    // hand-edited variant's request
                    // overrides, naming variant + field
                    // only; sending refuses them too.
                    for (name, value) in &variant.headers {
                        if let Some(problem) = header_problem(name, value) {
                            errors.push(format!(
                                "provider {:?} model {model:?} variant {:?}: {problem}",
                                provider.id, variant.name
                            ));
                        }
                    }
                    if let Some(tier) = &variant.service_tier {
                        if !crate::provider::usable_service_tier(tier) {
                            errors.push(format!(
                                "provider {:?} model {model:?} variant {:?} service_tier is not a usable tier and is never applied (fix or remove it in config.json)",
                                provider.id, variant.name
                            ));
                        }
                    }
                    if let Some(encoding) = &variant.encoding {
                        if !crate::provider::usable_encoding(encoding) {
                            errors.push(format!(
                                "provider {:?} model {model:?} variant {:?} encoding is not a usable encoding and is never applied (fix or remove it in config.json)",
                                provider.id, variant.name
                            ));
                        }
                    }
                    if let Some(ttl) = &variant.cache_ttl {
                        if !crate::provider::usable_cache_ttl(ttl) {
                            errors.push(format!(
                                "provider {:?} model {model:?} variant {:?} cache_ttl is not a usable duration and is never applied (fix or remove it in config.json)",
                                provider.id, variant.name
                            ));
                        }
                    }
                    let (_, refused, unusable) =
                        crate::provider::sanitize_provider_body(&variant.body);
                    for key in refused {
                        errors.push(format!(
                            "provider {:?} model {model:?} variant {:?}: body.{key} is reserved or oversized and is never sent (fix or remove it in config.json)",
                            provider.id, variant.name
                        ));
                    }
                    if unusable > 0 {
                        errors.push(format!(
                            "provider {:?} model {model:?} variant {:?}: body has {unusable} field name(s) that are not usable and are never sent",
                            provider.id, variant.name
                        ));
                    }
                }
            }
            // Round 309: an out-of-range hand-edited
            // timeout is an inspection error naming
            // the field only; application ignores
            // that field, so it never reaches the
            // wire as a near-zero or unbounded limit.
            if let Some(problem) = provider.timeouts.problem() {
                errors.push(format!("provider {:?}: {problem}", provider.id));
            }
            // Round 311: a hand-edited reserved or
            // oversized `body` field is an inspection
            // error naming the field only; sending
            // refuses it too, so it never reaches the
            // wire.
            let (_, refused, unusable) =
                crate::provider::sanitize_provider_body(&provider.body);
            for key in refused {
                errors.push(format!(
                    "provider {:?}: body.{key} is reserved or oversized and is never sent (fix or remove it in config.json)",
                    provider.id
                ));
            }
            if unusable > 0 {
                errors.push(format!(
                    "provider {:?}: body has {unusable} field name(s) that are not usable and are never sent",
                    provider.id
                ));
            }
            // Round 312: same inspection for
            // per-model overrides, naming model +
            // field only.
            for (model, request) in &provider.model_request {
                for (name, value) in &request.headers {
                    if let Some(problem) = header_problem(name, value) {
                        errors.push(format!(
                            "provider {:?} model {model:?}: {problem}",
                            provider.id
                        ));
                    }
                }
                if let Some(tier) = &request.service_tier {
                    if !crate::provider::usable_service_tier(tier) {
                        errors.push(format!(
                            "provider {:?} model {model:?}: service_tier is not a usable tier and is never applied (fix or remove it in config.json)",
                            provider.id
                        ));
                    }
                }
                if let Some(encoding) = &request.encoding {
                    if !crate::provider::usable_encoding(encoding) {
                        errors.push(format!(
                            "provider {:?} model {model:?}: encoding is not a usable encoding and is never applied (fix or remove it in config.json)",
                            provider.id
                        ));
                    }
                }
                if let Some(ttl) = &request.cache_ttl {
                    if !crate::provider::usable_cache_ttl(ttl) {
                        errors.push(format!(
                            "provider {:?} model {model:?}: cache_ttl is not a usable duration and is never applied (fix or remove it in config.json)",
                            provider.id
                        ));
                    }
                }
                let (_, refused, unusable) =
                    crate::provider::sanitize_provider_body(&request.body);
                for key in refused {
                    errors.push(format!(
                        "provider {:?} model {model:?}: body.{key} is reserved or oversized and is never sent (fix or remove it in config.json)",
                        provider.id
                    ));
                }
                if unusable > 0 {
                    errors.push(format!(
                        "provider {:?} model {model:?}: body has {unusable} field name(s) that are not usable and are never sent",
                        provider.id
                    ));
                }
            }
            // Round 314: a hand-edited unusable alias
            // pair, or any alias on Experiential Labs
            // (whose exact free model identity config
            // cannot remap), is an inspection error
            // naming the alias only; sending refuses
            // it too, so it never reaches the wire.
            for (alias, wire) in &provider.model_wire_ids {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?} model {alias:?}: modelID aliases are never applied to Experiential Labs and are never sent (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_model_id(alias)
                    || !crate::provider::usable_model_id(wire)
                    || alias == wire
                {
                    errors.push(
                        "provider model_wire_ids has an entry that is not a usable alias -> wire pair and is never sent (fix or remove it in config.json)"
                            .to_string(),
                    );
                    break;
                }
            }
            // Round 315: a hand-edited metadata entry
            // with unusable fields, or any metadata
            // on Experiential Labs (standing free
            // identity), is an inspection error
            // naming the model only; application
            // drops the unusable fields too.
            for (model, metadata) in &provider.model_metadata {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?} model {model:?}: model metadata is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_model_id(model)
                    || metadata.sanitized().as_ref() != Some(metadata)
                {
                    errors.push(format!(
                        "provider {:?} model {model:?}: model_metadata has fields that are not usable and are never applied (fix or remove them in config.json)",
                        provider.id
                    ));
                } else if metadata.compaction_type.as_deref() == Some("native") {
                    // Round 325: a usable model
                    // `native` compaction type is a
                    // warning (the warned local-summary
                    // fallback), not an error.
                    warnings.push(format!(
                        "provider {:?} model {model:?}: compaction type native is not applied here — no provider compaction endpoint for this route; compaction falls back to the local summary",
                        provider.id
                    ));
                }
                // Round 326: a usable enabled model
                // warming is a warning (billed
                // warming requests are parked, none
                // is sent), not an error.
                if provider.id != crate::provider::EXPERIENTIAL_LABS_PRESET_ID
                    && metadata.sanitized().as_ref() == Some(metadata)
                    && metadata
                        .cache_warming
                        .as_ref()
                        .is_some_and(|w| w.enabled)
                {
                    warnings.push(format!(
                        "provider {:?} model {model:?}: settings.cache.warming enabled is not applied here — warming requests are billed and parked, so none is sent",
                        provider.id
                    ));
                }
            }
            // Round 317: a hand-edited unusable
            // compatibility field, or any
            // compatibility on Experiential Labs,
            // is an inspection error naming the
            // provider only; application drops the
            // unusable fields too.
            if !provider.compatibility.is_empty() {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: compatibility is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if provider.compatibility.sanitized() != provider.compatibility {
                    errors.push(format!(
                        "provider {:?}: compatibility has fields that are not usable and are never applied (fix or remove them in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 319: a hand-edited unusable
            // cache ttl, or any cache ttl on
            // Experiential Labs, is an inspection
            // error; application drops it too.
            if let Some(ttl) = &provider.cache_ttl {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: cache_ttl is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_cache_ttl(ttl) {
                    errors.push(format!(
                        "provider {:?}: cache_ttl is not a usable duration and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 320: a hand-edited unusable
            // reasoning effort, or any on
            // Experiential Labs, is an inspection
            // error; application drops it too.
            if let Some(effort) = &provider.reasoning_effort {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: reasoning_effort is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_reasoning_effort(effort) {
                    errors.push(format!(
                        "provider {:?}: reasoning_effort is not a usable level and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 321: same for text verbosity.
            if let Some(verbosity) = &provider.text_verbosity {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: text_verbosity is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_text_verbosity(verbosity) {
                    errors.push(format!(
                        "provider {:?}: text_verbosity is not a usable level and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 329: same for service tier.
            if let Some(tier) = &provider.service_tier {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: service_tier is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_service_tier(tier) {
                    errors.push(format!(
                        "provider {:?}: service_tier is not a usable tier and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 330: a hand-edited provider
            // parallel-tool-calls default on
            // Experiential Labs is an inspection
            // error (a non-boolean native value
            // fails config parsing, like other
            // boolean fields; model metadata on
            // Experiential Labs is covered above).
            if provider.parallel_tool_calls.is_some()
                && provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID
            {
                errors.push(format!(
                    "provider {:?}: parallel_tool_calls is never applied to Experiential Labs (fix or remove it in config.json)",
                    provider.id
                ));
            }
            // Round 331: same for temperature.
            if let Some(temperature) = provider.temperature {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: temperature is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_temperature(temperature) {
                    errors.push(format!(
                        "provider {:?}: temperature is not a usable number from 0 to 2 and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 332: same for top-p.
            if let Some(top_p) = provider.top_p {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: top_p is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_top_p(top_p) {
                    errors.push(format!(
                        "provider {:?}: top_p is not a usable number from 0 to 1 and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 333: same for the penalties.
            if let Some(frequency_penalty) = provider.frequency_penalty {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: frequency_penalty is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_frequency_penalty(frequency_penalty) {
                    errors.push(format!(
                        "provider {:?}: frequency_penalty is not a usable number from -2 to 2 and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            if let Some(presence_penalty) = provider.presence_penalty {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: presence_penalty is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_presence_penalty(presence_penalty) {
                    errors.push(format!(
                        "provider {:?}: presence_penalty is not a usable number from -2 to 2 and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 334: same for top-k / min-p.
            if let Some(top_k) = provider.top_k {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: top_k is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_top_k(top_k) {
                    errors.push(format!(
                        "provider {:?}: top_k is not a usable whole number from 1 to 1000 and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            if let Some(min_p) = provider.min_p {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: min_p is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_min_p(min_p) {
                    errors.push(format!(
                        "provider {:?}: min_p is not a usable number above 0 and at most 1 and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 335: same for seed.
            if let Some(seed) = provider.seed {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: seed is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_seed(seed) {
                    errors.push(format!(
                        "provider {:?}: seed is not a usable whole number from 0 to 2147483647 and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 336: same for max-tokens.
            if let Some(max_tokens) = provider.max_tokens {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: max_tokens is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_max_tokens(max_tokens) {
                    errors.push(format!(
                        "provider {:?}: max_tokens is not a usable whole number from 1 to 1000000 and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 337: same for stop
            // sequences (field named, values
            // never echoed).
            if let Some(stop_sequences) = &provider.stop_sequences {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: stop_sequences is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_stop_sequences(stop_sequences) {
                    errors.push(format!(
                        "provider {:?}: stop_sequences is not a usable list of 1 to 4 stop sequences and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 338/339: same for response
            // format / tool choice. The schema
            // object is named by field only.
            if provider.response_format.is_some() || provider.response_schema.is_some() {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: response_format is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_response_format_default(
                    provider.response_format.as_deref(),
                    provider.response_schema.as_ref(),
                ) {
                    errors.push(format!(
                        "provider {:?}: response_format/response_schema is not a usable response format (text/json/json_schema) and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            if provider.tool_choice.is_some() || provider.tool_choice_name.is_some() {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: tool_choice is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_tool_choice_default(
                    provider.tool_choice.as_deref(),
                    provider.tool_choice_name.as_deref(),
                ) {
                    errors.push(format!(
                        "provider {:?}: tool_choice/tool_choice_name is not a usable tool choice (auto/none/required/tool) and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            // Round 324: same for transport,
            // except a usable `websocket` is a
            // warning (the warned HTTP fallback),
            // not an error.
            if let Some(transport) = &provider.transport {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: transport is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_transport(transport) {
                    errors.push(format!(
                        "provider {:?}: transport is not a usable transport and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if transport == "websocket" {
                    warnings.push(format!(
                        "provider {:?}: transport websocket is not applied here — no WebSocket channel for this route; requests fall back to HTTP",
                        provider.id
                    ));
                }
            }
            // Round 325: same for compaction type,
            // except a usable `native` is a warning
            // (the warned local-summary fallback),
            // not an error.
            if let Some(compaction_type) = &provider.compaction_type {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: compaction_type is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_compaction_type(compaction_type) {
                    errors.push(format!(
                        "provider {:?}: compaction_type is not a usable type and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if compaction_type == "native" {
                    warnings.push(format!(
                        "provider {:?}: compaction type native is not applied here — no provider compaction endpoint for this route; compaction falls back to the local summary",
                        provider.id
                    ));
                }
            }
            // Round 326: same for cache warming,
            // except a usable enabled value is a
            // warning (billed warming parked).
            if let Some(warming) = &provider.cache_warming {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: cache_warming is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if warming.sanitized().as_ref() != Some(warming) {
                    errors.push(format!(
                        "provider {:?}: cache_warming has fields that are not usable and are never applied (fix or remove them in config.json)",
                        provider.id
                    ));
                } else if warming.enabled {
                    warnings.push(format!(
                        "provider {:?}: settings.cache.warming enabled is not applied here — warming requests are billed and parked, so none is sent",
                        provider.id
                    ));
                }
            }
            // Round 323: same for encoding.
            if let Some(encoding) = &provider.encoding {
                if provider.id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    errors.push(format!(
                        "provider {:?}: encoding is never applied to Experiential Labs (fix or remove it in config.json)",
                        provider.id
                    ));
                } else if !crate::provider::usable_encoding(encoding) {
                    errors.push(format!(
                        "provider {:?}: encoding is not a usable encoding and is never applied (fix or remove it in config.json)",
                        provider.id
                    ));
                }
            }
            let chain = provider.api_key_env_chain();
            ProviderSummary {
                id: provider.id.clone(),
                name: provider.name.clone(),
                base_url: provider.base_url.as_deref().map(redact_url),
                has_literal_api_key,
                api_key_env_set: (!chain.is_empty()).then(|| {
                    chain
                        .iter()
                        .any(|name| env(name).is_some_and(|v| !v.trim().is_empty()))
                }),
                api_key_env: provider.api_key_env.clone(),
                api_key_env_fallbacks: chain
                    .iter()
                    .skip(usize::from(
                        provider
                            .api_key_env
                            .as_deref()
                            .is_some_and(|name| {
                                crate::provider::valid_api_key_env_name(name.trim())
                            }),
                    ))
                    .map(|name| name.to_string())
                    .collect(),
                models: provider.models.clone(),
                headers: provider.headers.keys().cloned().collect(),
                model_variants: config.declared_variant_labels(&provider.id),
                disabled_models: provider.disabled_models.clone(),
                timeouts: provider.timeouts,
                set_cache_key: provider.set_cache_key,
                body_keys: crate::provider::sanitize_provider_body(&provider.body)
                    .0
                    .keys()
                    .cloned()
                    .collect(),
                model_request: crate::provider::model_request_labels(
                    &provider.model_request,
                ),
                model_wire_ids: provider.model_wire_labels(),
                model_metadata: provider.model_metadata_labels(),
                compatibility: provider.compatibility_label(),
                cache_ttl: provider.cache_ttl_label(),
                reasoning_effort: provider.reasoning_effort_label(),
                text_verbosity: provider.text_verbosity_label(),
                service_tier: provider.service_tier_label(),
                parallel_tool_calls: provider.parallel_tool_calls_label(),
                temperature: provider.temperature_label(),
                top_p: provider.top_p_label(),
                frequency_penalty: provider.frequency_penalty_label(),
                presence_penalty: provider.presence_penalty_label(),
                top_k: provider.top_k_label(),
                min_p: provider.min_p_label(),
                seed: provider.seed_label(),
                max_tokens: provider.max_tokens_label(),
                stop_sequence_count: provider.stop_sequence_count_label(),
                response_format: provider.response_format_label(),
                tool_choice: provider.tool_choice_label(),
                encoding: provider.encoding_label(),
                transport: provider.transport_label(),
                compaction_type: provider.compaction_type_label(),
                cache_warming: provider.cache_warming_label(),
            }
        })
        .collect();
    if let Some(default_model) = &config.default_model {
        match default_model.split_once('/') {
            Some((provider_id, model)) if !provider_id.is_empty() && !model.is_empty() => {}
            _ => warnings.push(format!(
                "default_model {default_model:?} is not in \"<provider>/<model>\" form"
            )),
        }
    }
    if let Some(small_model) = &config.small_model {
        if !crate::small_model::valid_small_model(small_model) {
            warnings.push(
                "small_model is not in \"<provider>/<model>\" form — \
                 titles and compaction summaries use the turn model"
                    .to_string(),
            );
        }
    }
    if let Some(default_agent) = &config.default_agent {
        if !crate::agents::valid_agent_name(default_agent.trim()) {
            warnings.push(
                "default_agent is not a usable agent name — turns start                  with the built-in agent for the mode"
                    .to_string(),
            );
        }
    }
    // Sampling defaults (round 63): a hand-edited out-of-range
    // value is an error here (validate exits 1) and is refused
    // again at chat time, never silently clamped or sent.
    if let Some(temperature) = config.temperature {
        if let Err(err) = crate::provider::validate_temperature(temperature) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(top_p) = config.top_p {
        if let Err(err) = crate::provider::validate_top_p(top_p) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(top_k) = config.top_k {
        if let Err(err) = crate::provider::validate_top_k(top_k) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(min_p) = config.min_p {
        if let Err(err) = crate::provider::validate_min_p(min_p) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(frequency_penalty) = config.frequency_penalty {
        if let Err(err) = crate::provider::validate_frequency_penalty(frequency_penalty) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(presence_penalty) = config.presence_penalty {
        if let Err(err) = crate::provider::validate_presence_penalty(presence_penalty) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(max_output_tokens) = config.max_output_tokens {
        if let Err(err) = crate::provider::validate_max_output_tokens(max_output_tokens) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(seed) = config.seed {
        if let Err(err) = crate::provider::validate_seed(seed) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(effort) = &config.reasoning_effort {
        if let Err(err) = crate::provider::parse_reasoning_effort(effort) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(stop_sequences) = &config.stop_sequences {
        if let Err(err) = crate::provider::validate_stop_sequences(stop_sequences) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(format) = &config.response_format {
        if let Err(err) = crate::provider::parse_response_format(format) {
            errors.push(format!("config.json {err}"));
        }
    }
    if let Some(choice) = &config.tool_choice {
        if let Err(err) = crate::provider::parse_tool_choice(choice) {
            errors.push(format!("config.json {err}"));
        }
    }
    // Round 227: provider enable/disable lists and
    // MCP headers/timeout validate here (errors,
    // exit 1) and again at use; unusable ids are
    // named by list only, never echoed.
    for (key, list) in [
        ("disabled_providers", Some(&config.disabled_providers)),
        ("enabled_providers", config.enabled_providers.as_ref()),
    ] {
        if let Some(list) = list {
            if list.iter().any(|id| !valid_provider_id(id)) {
                errors.push(format!(
                    "{key} contains an entry that is not a usable provider id"
                ));
            }
            if list.len() > 256 {
                errors.push(format!("{key} has more than 256 entries"));
            }
        }
    }
    if config
        .enabled_providers
        .as_ref()
        .is_some_and(|list| list.is_empty())
    {
        warnings.push(
            "enabled_providers is empty and is treated as no allowlist              (an empty allowlist would disable every provider)"
                .to_string(),
        );
    }
    for (id, server) in &config.mcp {
        if let Some(timeout) = server.scalar_timeout_ms() {
            if let Some(problem) = mcp_timeout_problem(timeout) {
                errors.push(format!("mcp {id:?}: {problem}"));
            }
        }
        // Round 261: field_problem covers the
        // timeout shape plus protocol/cwd/oauth
        // contradictions.
        if let Some(problem) = server.field_problem() {
            errors.push(format!("mcp {id:?}: {problem}"));
        }
        // Round 262: a literal client_secret in
        // this file is honoured in memory but never
        // written back — warn (presence only) so a
        // later save dropping it is not a surprise,
        // and point at the durable spellings.
        if let Some(secret) = server
            .oauth
            .as_ref()
            .and_then(|oauth| oauth.client_secret.as_deref())
            .map(str::trim)
            .filter(|secret| !secret.is_empty())
        {
            if parse_env_ref(secret).is_none() {
                warnings.push(format!(
                    "mcp {id:?}: oauth client_secret is a literal secret in \
                     this file — it is used in memory only and dropped by \
                     any config save; prefer client_secret_env (or \
                     client_secret as {{env:NAME}}) or the OS keyring"
                ));
            }
        }
        for (name, value) in &server.headers {
            if let Some(problem) = mcp_header_problem(name, value) {
                errors.push(format!("mcp {id:?}: {problem}"));
            }
        }
    }
    // Round 228: permission entries validate here
    // (warnings — discovery ignores the bad entry
    // and applies the rest, so this is advice, not
    // a parse failure); patterns never echo.
    let permission = config.permission.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = permission_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("permission: {warning}"));
        }
        display
    });
    // Round 294: native V2 `permissions` rules
    // validate the same way (warnings; resources
    // never echo).
    let permissions = config.permissions.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = permissions_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("permissions: {warning}"));
        }
        display
    });
    // Round 232: instructions entries validate
    // here (warnings — discovery drops the bad
    // entry and applies the rest); URL entries
    // are redacted and never fetched.
    let instructions = config.instructions.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = instructions_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("instructions: {warning}"));
        }
        display
    });
    // Round 265: skills entries validate here
    // (warnings — discovery drops the bad entry
    // and applies the rest); URL entries are
    // redacted and never fetched.
    let skills = config.skills.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = skills_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("skills: {warning}"));
        }
        display
    });
    // Round 233: compaction fields validate here
    // (warnings — discovery drops the bad field
    // and applies the rest).
    let compaction = config.compaction.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = compaction_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("compaction: {warning}"));
        }
        display
    });
    // Round 234: snapshots booleans validate
    // here (warnings — discovery ignores an
    // unusable value and capture stays on).
    let snapshots = config.snapshots.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = snapshots_display_value("snapshots", value, &mut local);
        warnings.extend(local);
        display
    });
    let snapshot = config.snapshot.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = snapshots_display_value("snapshot", value, &mut local);
        warnings.extend(local);
        display
    });
    // Round 235: tool_output fields validate
    // here (warnings — discovery drops the bad
    // field and applies the rest).
    let tool_output = config.tool_output.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = tool_output_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("tool_output: {warning}"));
        }
        display
    });
    // Round 236: shell validates here (warning —
    // discovery ignores an unusable value and
    // the platform default stays in charge).
    let shell = config.shell.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = shell_display_value(value, &mut local);
        warnings.extend(local);
        display
    });
    // Round 237: tools entries validate here
    // (warnings — discovery drops the bad entry
    // and applies the rest).
    let tools = config.tools.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = tools_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("tools: {warning}"));
        }
        display
    });
    // Round 238: watcher patterns validate here
    // (warnings — discovery drops the bad entry
    // and applies the rest).
    let watcher = config.watcher.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = watcher_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("watcher: {warning}"));
        }
        display
    });
    // Round 239: update mode validates here
    // (warning — discovery ignores an unusable
    // value and the default `notify` stays).
    let update = config.update.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = update_display_value("update", value, &mut local);
        warnings.extend(local);
        display
    });
    let autoupdate = config.autoupdate.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = update_display_value("autoupdate", value, &mut local);
        warnings.extend(local);
        display
    });
    let share = config.share.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = share_display_value(value, &mut local);
        warnings.extend(local);
        display
    });
    // Round 240: policy statements validate here
    // (warnings — discovery drops the bad
    // statement and applies the rest; unapplied
    // actions warn by name).
    let policies = config.policies.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = policies_display_value("policies", value, &mut local);
        warnings.extend(local);
        display
    });
    let experimental = config.experimental.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = policies_display_value("experimental", value, &mut local);
        warnings.extend(local);
        display
    });
    // Round 260: global MCP timeout defaults
    // validate here (warnings — discovery drops
    // the bad field and applies the rest).
    let mcp_timeout = config.mcp_timeout.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = mcp_timeout_display_value(value, &mut local);
        warnings.extend(local);
        display
    });
    // Round 279: lsp config validates here
    // (warnings — discovery drops the bad entry
    // and applies the rest; command arguments,
    // env values and initialization options never
    // enter the report).
    let lsp = config.lsp.as_ref().map(|value| {
        let mut local = Vec::new();
        let display =
            crate::lsp::lsp_display_value(value, &|name| std::env::var(name).ok(), &mut local);
        for warning in local {
            warnings.push(format!("lsp: {warning}"));
        }
        display
    });
    // Round 289: worktree directory validates
    // here (warning — discovery ignores an
    // unusable value and the sibling default
    // stays in charge).
    let worktree = config.worktree.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = worktree_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("worktree: {warning}"));
        }
        display
    });
    // Round 290: subagent_depth validates here
    // (warning — discovery ignores an unusable
    // value and the default depth 1 stays).
    let subagent_depth = config.subagent_depth.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = subagent_depth_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("subagent_depth: {warning}"));
        }
        display
    });
    // Round 291: attachment limits validate here
    // (warning — discovery ignores unusable
    // fields and the rest still applies).
    let attachment = config.attachment.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = attachment_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("attachment: {warning}"));
        }
        display
    });
    // Round 292: `media` validates the same way.
    let media = config.media.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = media_display_value(value, &mut local);
        for warning in local {
            warnings.push(format!("media: {warning}"));
        }
        display
    });
    // Round 326: top-level warming validates
    // here (enabled warns as not applied; the
    // prompt never enters the report).
    let warming = config.warming.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = warming_display_value(value, &mut local);
        warnings.extend(local);
        display
    });
    // Round 342: top-level websearch validates
    // here (label only; keys are env-only).
    let websearch = config.websearch.as_ref().map(|value| {
        let mut local = Vec::new();
        let display = websearch_display_value(value, &mut local);
        warnings.extend(local);
        display
    });
    let mcp = config
        .mcp
        .iter()
        .map(|(id, server)| McpSummary {
            id: id.clone(),
            transport: server.transport.clone(),
            url: server.url.as_deref().map(redact_url),
            command: server.command.clone(),
            args_count: server.args.len(),
            auth: server.auth.clone(),
            enabled: server.effective_enabled(),
            headers: server.headers.keys().cloned().collect(),
            timeout_ms: server.scalar_timeout_ms(),
            timeouts: server.timeout_overrides(),
            oauth_disabled: server.oauth_disabled,
            cwd: server.cwd.clone(),
            env: server.env.keys().cloned().collect(),
            protocol: server.protocol.clone(),
            codemode: server.codemode,
            pool: server.pool,
            oauth: server.oauth.as_ref().map(|oauth| McpOAuthSummary {
                client_id: oauth.client_id.clone(),
                issuer: oauth.issuer.as_deref().map(redact_url),
                resource: oauth.resource.as_deref().map(redact_url),
                scopes: oauth.scopes.clone(),
                callback_port: oauth.callback_port,
                has_redirect_uri: oauth.redirect_uri.is_some(),
                has_auth_server_metadata_url: oauth.auth_server_metadata_url.is_some(),
                has_client_secret: oauth.has_client_secret(),
                client_secret_env: oauth.client_secret_env.clone(),
            }),
        })
        .collect();
    (
        EffectiveConfig {
            default_model: config.default_model.clone(),
            small_model: config.small_model.clone(),
            default_agent: config.default_agent.clone(),
            providers,
            mcp,
            update_url: config.update_url.as_deref().map(redact_url),
            enable_project_hooks: config.enable_project_hooks,
            enable_project_tools: config.enable_project_tools,
            close_to_tray: config.close_to_tray,
            model_pricing: config.model_pricing.clone(),
            temperature: config.temperature,
            top_p: config.top_p,
            top_k: config.top_k,
            min_p: config.min_p,
            frequency_penalty: config.frequency_penalty,
            presence_penalty: config.presence_penalty,
            max_output_tokens: config.max_output_tokens,
            seed: config.seed,
            reasoning_effort: config.reasoning_effort.clone(),
            parallel_tool_calls: config.parallel_tool_calls,
            stop_sequences: config.stop_sequences.clone(),
            response_format: config.response_format.clone(),
            tool_choice: config.tool_choice.clone(),
            agent: config.agent.keys().cloned().collect(),
            agents: config.agents.keys().cloned().collect(),
            mode: config.mode.keys().cloned().collect(),
            command: config.command.keys().cloned().collect(),
            commands: config.commands.keys().cloned().collect(),
            formatter: config.formatter.as_ref().map(|value| match value {
                Value::Bool(flag) => Value::Bool(*flag),
                Value::Object(map) => {
                    Value::Array(map.keys().cloned().map(Value::String).collect())
                }
                _ => Value::String("invalid".to_string()),
            }),
            disabled_providers: config.disabled_providers.clone(),
            enabled_providers: config.enabled_providers.clone(),
            permission,
            permissions,
            instructions,
            skills,
            compaction,
            snapshots,
            snapshot,
            tool_output,
            shell,
            tools,
            watcher,
            update,
            autoupdate,
            share,
            policies,
            experimental,
            mcp_timeout,
            lsp,
            worktree,
            subagent_depth,
            attachment,
            media,
            warming,
            websearch,
        },
        errors,
        warnings,
    )
}

fn environment_report(
    config: Option<&AppConfig>,
    env: &dyn Fn(&str) -> Option<String>,
) -> ConfigEnvironment {
    let hooks_raw = env(crate::hooks::ENABLE_PROJECT_HOOKS_ENV);
    let hooks_override = match hooks_raw
        .as_deref()
        .map(|v| v.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("1" | "true" | "yes" | "on") => Some(true),
        Some("0" | "false" | "no" | "off") => Some(false),
        _ => None,
    };
    let tools_raw = env(crate::custom_tools::ENABLE_PROJECT_TOOLS_ENV);
    let tools_override = match tools_raw
        .as_deref()
        .map(|v| v.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("1" | "true" | "yes" | "on") => Some(true),
        Some("0" | "false" | "no" | "off") => Some(false),
        _ => None,
    };
    let update_raw = env(crate::update::UPDATE_URL_ENV);
    let update_env_set = update_raw.as_deref().is_some_and(|v| !v.trim().is_empty());
    let config_url = config.and_then(|c| c.update_url.as_deref());
    let effective = crate::update::resolve_endpoint(update_raw.clone(), config_url);
    let source = if effective.is_none() {
        "none"
    } else if update_env_set && crate::update::resolve_endpoint(update_raw, None).is_some() {
        "env"
    } else {
        "config"
    };
    ConfigEnvironment {
        project_hooks_env_var: crate::hooks::ENABLE_PROJECT_HOOKS_ENV.to_string(),
        project_hooks_env_override: hooks_override,
        project_hooks_env_unrecognized: hooks_raw.as_deref().is_some_and(|v| !v.trim().is_empty())
            && hooks_override.is_none(),
        project_hooks_effective: config.map(|c| {
            crate::hooks::project_hooks_enabled(c.enable_project_hooks, hooks_raw.as_deref())
        }),
        project_tools_env_var: crate::custom_tools::ENABLE_PROJECT_TOOLS_ENV.to_string(),
        project_tools_env_override: tools_override,
        project_tools_env_unrecognized: tools_raw.as_deref().is_some_and(|v| !v.trim().is_empty())
            && tools_override.is_none(),
        project_tools_effective: config.map(|c| {
            crate::custom_tools::project_tools_enabled(c.enable_project_tools, tools_raw.as_deref())
        }),
        update_env_var: crate::update::UPDATE_URL_ENV.to_string(),
        update_env_set,
        update_effective_url: effective.as_deref().map(redact_url),
        update_source: source.to_string(),
    }
}

/// Inspect `<config_dir>/config.json` read-only. A missing or empty
/// file is the defaults, exactly as [`AppConfig::load`] treats it;
/// an unparseable file reports `config: null` plus the error
/// position (the serde message itself is not echoed — it can quote
/// the offending value, which may be a secret in the wrong field).
pub fn inspect_config(config_dir: &Path, env: &dyn Fn(&str) -> Option<String>) -> ConfigInspection {
    let config_path = config_dir.join("config.json");
    let mut inspection = ConfigInspection {
        config_dir: config_dir.display().to_string(),
        config_path: config_path.display().to_string(),
        exists: config_path.exists(),
        bytes: None,
        empty: false,
        ok: false,
        parse_ok: false,
        unknown_keys: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
        config: None,
        environment: environment_report(None, env),
    };
    if !inspection.exists {
        let (effective, errors, warnings) = summarize(&AppConfig::default(), env);
        inspection.parse_ok = true;
        inspection.ok = errors.is_empty();
        inspection.errors = errors;
        inspection.warnings = warnings;
        inspection.config = Some(effective);
        inspection.environment = environment_report(Some(&AppConfig::default()), env);
        return inspection;
    }
    let text = match std::fs::read_to_string(&config_path) {
        Ok(text) => text,
        Err(err) => {
            inspection
                .errors
                .push(format!("config.json cannot be read: {err}"));
            return inspection;
        }
    };
    inspection.bytes = Some(text.len() as u64);
    if text.trim().is_empty() {
        inspection.empty = true;
        let (effective, errors, warnings) = summarize(&AppConfig::default(), env);
        inspection.parse_ok = true;
        inspection.ok = errors.is_empty();
        inspection.errors = errors;
        inspection.warnings = warnings;
        inspection.config = Some(effective);
        inspection.environment = environment_report(Some(&AppConfig::default()), env);
        return inspection;
    }
    let raw: Value = match serde_json::from_str(&text) {
        Ok(raw) => raw,
        Err(err) => {
            inspection.errors.push(format!(
                "config.json is not valid JSON (line {}, column {})",
                err.line(),
                err.column()
            ));
            return inspection;
        }
    };
    if !raw.is_object() {
        inspection
            .errors
            .push("config.json top level must be a JSON object".to_string());
        return inspection;
    }
    inspection.unknown_keys = unknown_config_keys(&raw);
    let config: AppConfig = match serde_json::from_value(raw) {
        Ok(config) => config,
        Err(err) => {
            inspection.errors.push(format!(
                "config.json values do not match the expected types \
                 (line {}, column {}); see `boc help config`",
                err.line(),
                err.column()
            ));
            return inspection;
        }
    };
    inspection.parse_ok = true;
    let (effective, errors, warnings) = summarize(&config, env);
    inspection.ok = errors.is_empty() && inspection.unknown_keys.is_empty();
    inspection.errors = errors;
    inspection.warnings = warnings;
    inspection.config = Some(effective);
    inspection.environment = environment_report(Some(&config), env);
    inspection
}

// ---------------------------------------------------------------------
// Config single-value read (round 122): `boc config get <key>`.
//
// `set`/`unset` could write one key and `show` could dump them all,
// but a script wanting one value had to parse the whole redacted
// report. `get` is the read pair to `set`: one known top-level key,
// its effective value, and where that value came from. The value is
// the same redacted display value `show` reports — a literal API
// key is presence only inside `providers`, MCP args are counted,
// URLs are stripped — so there is no key this surface can leak.
// An unknown key is refused by name (with a did-you-mean): if it is
// sitting in the file the app ignores it, and its value is never
// shown, because a secret in the wrong field is exactly what a
// typo'd key might hold (`boc config validate` names it,
// `boc config unset` removes it). Read-only; a missing file is
// defaults and nothing is created. Range validation is not repeated
// here — a hand-edited out-of-range value is reported as stored,
// and `validate` remains the gate that fails on it.
// ---------------------------------------------------------------------

/// One config key's effective value (`boc config get`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigValue {
    /// Always `"get"`.
    pub action: String,
    pub key: String,
    /// A value is in force from the file or the environment.
    /// `false` with a non-null `value` means the built-in default
    /// applies (the booleans, the structured keys); `false` with a
    /// null `value` means nothing is set at all.
    pub set: bool,
    /// The key literally appears in `config.json` (a stored `null`
    /// counts as present but not set).
    pub present_in_file: bool,
    /// `"config"`, `"env"`, `"default"`, or `"none"`.
    pub source: String,
    /// The effective value, redacted exactly as `show` reports it;
    /// `null` when nothing is set. Structured keys report the same
    /// summaries as `show` (`providers`/`mcp` as arrays,
    /// `model_pricing` as a map).
    pub value: Value,
    /// For the two env-overridable keys, the file's own (redacted)
    /// value when the environment is what is in force; omitted
    /// otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_value: Option<Value>,
    /// Env-override detail a bare value cannot carry (an override
    /// in force, an unrecognized/placeholder env value ignored).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub config_path: String,
    pub exists: bool,
}

/// Read one known top-level key's effective value, redacted.
/// Unknown keys and an unparseable file are errors; nothing is
/// created or changed.
pub fn get_config_value(
    config_dir: &Path,
    key: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<ConfigValue> {
    if !KNOWN_TOP_LEVEL_KEYS.contains(&key) {
        let suggestion = suggest_key(key, KNOWN_TOP_LEVEL_KEYS)
            .map(|s| format!(" — did you mean {s:?}?"))
            .unwrap_or_default();
        anyhow::bail!(
            "unknown config key {key:?}{suggestion} — get reads only the keys \
             the app reads ({}); a key in the file that the app ignores is \
             named by `boc config validate` and removable with \
             `boc config unset`, and its value is never shown",
            KNOWN_TOP_LEVEL_KEYS.join(", ")
        );
    }
    let report = inspect_config(config_dir, env);
    let Some(config) = &report.config else {
        anyhow::bail!(
            "{} — no value to report; `boc config validate` shows the problem",
            report
                .errors
                .first()
                .cloned()
                .unwrap_or_else(|| "config.json does not parse".to_string())
        );
    };
    // Presence is a raw-file fact the redacted report does not
    // carry; the file parsed above, so this re-read cannot fail
    // in a way that changes the answer — worst case it reports
    // absent for a file deleted mid-read.
    let present_in_file = std::fs::read_to_string(config_dir.join("config.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|raw| raw.as_object().map(|obj| obj.contains_key(key)))
        .unwrap_or(false);
    let opt = |value: Option<Value>| value.unwrap_or(Value::Null);
    // Floats go through the f32's shortest display form (the
    // provider wire rule): `json!(0.2f32)` would report the exact
    // f32 value, 0.20000000298023224, not the 0.2 that was set.
    let float = |value: Option<f32>| match value {
        Some(v) => v
            .to_string()
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        None => Value::Null,
    };
    let mut value = match key {
        "providers" => serde_json::json!(config.providers),
        "mcp" => serde_json::json!(config.mcp),
        "model_pricing" => serde_json::json!(config.model_pricing),
        "default_model" => serde_json::json!(config.default_model),
        "small_model" => serde_json::json!(config.small_model),
        "default_agent" => serde_json::json!(config.default_agent),
        "update_url" => serde_json::json!(config.update_url),
        "enable_project_hooks" => serde_json::json!(config.enable_project_hooks),
        "enable_project_tools" => serde_json::json!(config.enable_project_tools),
        "close_to_tray" => serde_json::json!(config.close_to_tray),
        "temperature" => float(config.temperature),
        "top_p" => float(config.top_p),
        "top_k" => serde_json::json!(config.top_k),
        "min_p" => float(config.min_p),
        "frequency_penalty" => float(config.frequency_penalty),
        "presence_penalty" => float(config.presence_penalty),
        "max_output_tokens" => serde_json::json!(config.max_output_tokens),
        "seed" => serde_json::json!(config.seed),
        "reasoning_effort" => serde_json::json!(config.reasoning_effort),
        "parallel_tool_calls" => serde_json::json!(config.parallel_tool_calls),
        "stop_sequences" => serde_json::json!(config.stop_sequences),
        "response_format" => serde_json::json!(config.response_format),
        "tool_choice" => serde_json::json!(config.tool_choice),
        // Round 221: agent names only — prompt bodies
        // and permission patterns are never shown here
        // (`boc agents show` is the explicit surface).
        "agent" => serde_json::json!(config.agent),
        "agents" => serde_json::json!(config.agents),
        "mode" => serde_json::json!(config.mode),
        // Round 231: command names only — templates
        // are never shown here (`boc commands list`
        // is the explicit surface, bodies omitted).
        "command" => serde_json::json!(config.command),
        "commands" => serde_json::json!(config.commands),
        // Round 222: formatter names only, as in
        // `show` — commands/environment values stay
        // in the file (`boc formatters` is the
        // explicit surface, and it redacts too).
        "formatter" => opt(config.formatter.clone()),
        // Round 227: provider ids are names, safe
        // to report as stored.
        "disabled_providers" => serde_json::json!(config.disabled_providers),
        "enabled_providers" => serde_json::json!(config.enabled_providers),
        // Round 228: permission tool names only —
        // patterns stay in the file (`boc
        // permissions check` is the explicit
        // effective-decision surface).
        // (Already the redacted display form from
        // `summarize`, like `formatter` above.)
        "permission" => opt(config.permission.clone()),
        // Round 294: action:effect list only —
        // resources stay in the file.
        "permissions" => opt(config.permissions.clone()),
        // Round 232: instructions entries with URL
        // entries redacted (already the redacted
        // display form from `summarize`).
        "instructions" => opt(config.instructions.clone()),
        // Round 265: skills entries with URL
        // entries redacted (already the redacted
        // display form from `summarize`).
        "skills" => opt(config.skills.clone()),
        // Round 233: usable compaction fields plus
        // other key names (already the redacted
        // display form from `summarize`).
        "compaction" => opt(config.compaction.clone()),
        // Round 234: boolean or "invalid" (already
        // the redacted display form).
        "snapshots" => opt(config.snapshots.clone()),
        "snapshot" => opt(config.snapshot.clone()),
        // Round 235: usable tool_output fields
        // plus other key names (already the
        // redacted display form).
        "tool_output" => opt(config.tool_output.clone()),
        // Round 236: usable shell name/path or
        // "invalid" (already the redacted display
        // form).
        "shell" => opt(config.shell.clone()),
        // Round 237: normalized tool entries
        // (already the redacted display form).
        "tools" => opt(config.tools.clone()),
        // Round 238: usable watcher patterns
        // (already the redacted display form).
        "watcher" => opt(config.watcher.clone()),
        // Round 239: usable mode or "invalid"
        // (already the redacted display form).
        "update" => opt(config.update.clone()),
        "autoupdate" => opt(config.autoupdate.clone()),
        "share" => opt(config.share.clone()),
        // Round 240: counts by action/effect only
        // (already the redacted display form).
        "policies" => opt(config.policies.clone()),
        "experimental" => opt(config.experimental.clone()),
        // Round 260: usable purpose fields (already
        // the redacted display form).
        "mcp_timeout" => opt(config.mcp_timeout.clone()),
        // Round 279: boolean or per-server summary
        // (already the redacted display form).
        "lsp" => opt(config.lsp.clone()),
        // Round 289: usable directory plus other
        // key names (already the redacted display
        // form from `summarize`).
        "worktree" => opt(config.worktree.clone()),
        // Round 290: usable whole number or
        // "invalid" (already the redacted
        // display form from `summarize`).
        "subagent_depth" => opt(config.subagent_depth.clone()),
        // Round 291: usable image fields plus
        // other key names (already the redacted
        // display form from `summarize`).
        "attachment" => opt(config.attachment.clone()),
        "media" => opt(config.media.clone()),
        // Round 326: warming label only \u{2014} the
        // prompt never enters the report
        // (already the redacted display form).
        "warming" => opt(config.warming.clone()),
        // Round 342: websearch label only (already
        // the redacted display form).
        "websearch" => opt(config.websearch.clone()),
        _ => unreachable!("key checked against KNOWN_TOP_LEVEL_KEYS"),
    };
    let environment = &report.environment;
    let mut file_value = None;
    let mut note = None;
    let (set, source) = match key {
        "enable_project_hooks" => {
            if let Some(over) = environment.project_hooks_env_override {
                file_value = Some(value.clone());
                value = Value::Bool(over);
                note = Some(format!(
                    "{} overrides the config value",
                    environment.project_hooks_env_var
                ));
                (true, "env")
            } else {
                if environment.project_hooks_env_unrecognized {
                    note = Some(format!(
                        "{} is set to an unrecognized value and ignored",
                        environment.project_hooks_env_var
                    ));
                }
                if present_in_file {
                    (true, "config")
                } else {
                    (false, "default")
                }
            }
        }
        "enable_project_tools" => {
            if let Some(over) = environment.project_tools_env_override {
                file_value = Some(value.clone());
                value = Value::Bool(over);
                note = Some(format!(
                    "{} overrides the config value",
                    environment.project_tools_env_var
                ));
                (true, "env")
            } else {
                if environment.project_tools_env_unrecognized {
                    note = Some(format!(
                        "{} is set to an unrecognized value and ignored",
                        environment.project_tools_env_var
                    ));
                }
                if present_in_file {
                    (true, "config")
                } else {
                    (false, "default")
                }
            }
        }
        "update_url" => {
            let effective = environment.update_effective_url.clone().map(Value::String);
            if environment.update_source == "env" {
                file_value = Some(value.clone());
                note = Some(format!(
                    "{} overrides the config value",
                    environment.update_env_var
                ));
            } else if environment.update_env_set {
                // Set but a placeholder: resolve_endpoint masks the
                // config value too, so nothing is in force.
                note = Some(format!(
                    "{} is set to a placeholder value, so no update \
                     endpoint is in force (the config value is not consulted)",
                    environment.update_env_var
                ));
            }
            value = opt(effective);
            let set = !value.is_null();
            (set, environment.update_source.as_str())
        }
        "close_to_tray" | "providers" | "mcp" | "model_pricing" | "agent" | "agents" | "mode"
        | "command" | "commands" | "formatter" | "disabled_providers" | "enabled_providers"
        | "permission" | "permissions" | "tools" | "watcher" | "policies" | "experimental"
        | "mcp_timeout" | "lsp" | "worktree" | "subagent_depth" | "attachment" | "media"
        | "websearch" => {
            if present_in_file {
                (true, "config")
            } else {
                (false, "default")
            }
        }
        _ => {
            if value.is_null() {
                (false, "none")
            } else {
                (true, "config")
            }
        }
    };
    Ok(ConfigValue {
        action: "get".to_string(),
        key: key.to_string(),
        set,
        present_in_file,
        source: source.to_string(),
        value,
        file_value,
        note,
        config_path: report.config_path,
        exists: report.exists,
    })
}

// ---------------------------------------------------------------------
// Config editing (round 50): `boc config set|unset`.
//
// Round 49 could name a typo'd key, but fixing it still meant
// hand-editing a file that may contain a literal API key. Editing
// here is deliberately narrow: only the twenty-five keys below can
// be set — twenty-four scalar, plus `stop_sequences` (round 78), the
// one list, taken as a JSON array of strings so a delimiter may
// contain commas/newlines exactly (providers/MCP/pricing are
// structured and secret-adjacent —
// Settings, `boc mcp connect` and `boc import` own those; there is
// no way to write an API key through this surface). The edit is
// applied to the raw JSON object, not the parsed struct, so unknown
// keys and every other value — literal keys included — are
// preserved exactly; reserialising the struct would silently drop
// unknown keys. The file is rewritten pretty-printed with sorted
// keys (serde_json's map order), via a temp file + rename in the
// same directory. A dry run and a no-op write nothing and create
// nothing. `unset` may also remove an unknown top-level key (the
// typo left behind after setting the correct one); its old value
// is never shown, because it could be a secret in the wrong field.
// ---------------------------------------------------------------------

/// Keys `boc config set` may write (all scalar except
/// `stop_sequences`, a JSON array of strings).
pub const SETTABLE_CONFIG_KEYS: &[&str] = &[
    "default_model",
    "small_model",
    "default_agent",
    "enable_project_hooks",
    "enable_project_tools",
    "close_to_tray",
    "update_url",
    "temperature",
    "top_p",
    "top_k",
    "min_p",
    "frequency_penalty",
    "presence_penalty",
    "max_output_tokens",
    "seed",
    "reasoning_effort",
    "parallel_tool_calls",
    "stop_sequences",
    "response_format",
    "tool_choice",
    "snapshots",
    "snapshot",
    "shell",
    "update",
    "autoupdate",
    "share",
    "subagent_depth",
];

/// Structured keys editing refuses: removing or replacing them
/// wholesale from a one-line command could wipe providers (and
/// their keys), MCP servers or pricing in one typo.
const COMPLEX_CONFIG_KEYS: &[&str] = &[
    "providers",
    "mcp",
    "model_pricing",
    "agent",
    "agents",
    "mode",
    "command",
    "commands",
    "formatter",
    "disabled_providers",
    "enabled_providers",
    "permission",
    "permissions",
    "instructions",
    "skills",
    "compaction",
    "tool_output",
    "tools",
    "watcher",
    "policies",
    "experimental",
    "mcp_timeout",
    "lsp",
    "worktree",
    "attachment",
    "media",
    "websearch",
];

/// What a `set`/`unset` did (or, dry-run, would do). Values are
/// display values: `update_url` is redacted, and an unset unknown
/// key reports presence only.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConfigEdit {
    /// `"set"` or `"unset"`.
    pub action: String,
    pub key: String,
    pub config_path: String,
    pub file_existed: bool,
    pub file_created: bool,
    pub dry_run: bool,
    /// The stored JSON would differ (false = already that way).
    pub changed: bool,
    pub written: bool,
    pub previous_present: bool,
    /// Redacted display value; `null` when absent, or when an
    /// unknown key is unset (value deliberately not shown).
    pub previous_value: Option<Value>,
    /// Redacted display value after the edit; `null` on unset.
    /// Setting `enable_project_hooks`/`close_to_tray` to `false`
    /// stores nothing (the default), so this is `false` while
    /// the key itself is removed; `parallel_tool_calls: false`
    /// is stored, because absent means something else (no field
    /// sent).
    pub new_value: Option<Value>,
    /// Unknown keys still in the file after the edit.
    pub unknown_keys: Vec<UnknownConfigKey>,
    pub warnings: Vec<String>,
}

fn parse_set_value(key: &str, value: &str) -> Result<Option<Value>> {
    // `Ok(None)` = store nothing (boolean false is the default and
    // the app omits it, so setting false removes the key).
    match key {
        "subagent_depth" => {
            // Round 290: stored as a JSON whole
            // number (0 = no subagent launches,
            // 1 = default depth, above 1 caps at
            // 1 with a discovery warning — stored
            // as written so the file says what
            // the user asked for). A refused
            // value is not echoed.
            let parsed: u64 = value.parse().map_err(|_| {
                anyhow::anyhow!(
                    "subagent_depth takes a whole number from 0 to {} \u{2014} usage: boc config set subagent_depth <0-{}> (the refused value is not repeated)",
                    crate::subagent::MAX_CONFIGURED_SUBAGENT_DEPTH,
                    crate::subagent::MAX_CONFIGURED_SUBAGENT_DEPTH
                )
            })?;
            if parsed > crate::subagent::MAX_CONFIGURED_SUBAGENT_DEPTH {
                anyhow::bail!(
                    "subagent_depth takes a whole number from 0 to {} \u{2014} usage: boc config set subagent_depth <0-{}> (the refused value is not repeated)",
                    crate::subagent::MAX_CONFIGURED_SUBAGENT_DEPTH,
                    crate::subagent::MAX_CONFIGURED_SUBAGENT_DEPTH
                );
            }
            Ok(Some(Value::from(parsed)))
        }
        // Round 234: both booleans are stored
        // (absent means capture on, so a stored
        // `true` is the explicit override of a
        // trusted layer's `false`, and a stored
        // `false` is the whole point).
        "snapshots" | "snapshot" => match value {
            "true" => Ok(Some(Value::Bool(true))),
            "false" => Ok(Some(Value::Bool(false))),
            _ => anyhow::bail!(
                "{key} takes true or false — usage: boc config set {key} <true|false> \
                 (the refused value is not repeated)"
            ),
        },
        "update" => {
            // Round 239: stored as written
            // (lowercase); a refused value is not
            // echoed. `auto` is stored honestly —
            // it checks + notifies only until a
            // signing/release channel exists.
            match value {
                "disable" | "notify" | "auto" => Ok(Some(Value::String(value.to_string()))),
                _ => anyhow::bail!(
                    "update takes disable, notify or auto — usage: boc config set update <disable|notify|auto> (the refused value is not repeated)"
                ),
            }
        }
        "autoupdate" => {
            // Round 239 legacy spelling: booleans
            // stored as booleans, "notify" as the
            // string, exactly as OpenCode v1 wrote
            // them.
            match value {
                "true" => Ok(Some(Value::Bool(true))),
                "false" => Ok(Some(Value::Bool(false))),
                "notify" => Ok(Some(Value::String("notify".to_string()))),
                _ => anyhow::bail!(
                    "autoupdate takes true, false or notify — usage: boc config set autoupdate <true|false|notify> (the refused value is not repeated)"
                ),
            }
        }
        "share" => {
            // Round 370: stored as written
            // (lowercase); a refused value is not
            // echoed. `auto` is stored honestly —
            // recognised and reported, never
            // applied (no hosted sync).
            match value {
                "manual" | "auto" | "disabled" => {
                    Ok(Some(Value::String(value.to_string())))
                }
                _ => anyhow::bail!(
                    "share takes manual, auto or disabled — usage: boc config set share <manual|auto|disabled> (the refused value is not repeated)"
                ),
            }
        }
        "shell" => {
            // Round 236: validated by core's one
            // shell validator; a refused value is
            // not echoed (it could be a secret
            // pasted into the wrong field).
            match crate::shell_escape::validate_shell(value) {
                Ok(shell) => Ok(Some(Value::String(shell))),
                Err(problem) => anyhow::bail!(
                    "{problem} — usage: boc config set shell <name|absolute-path> \
                     (e.g. pwsh, zsh, /bin/zsh)"
                ),
            }
        }
        "enable_project_hooks" | "enable_project_tools" | "close_to_tray" => match value {
            "true" => Ok(Some(Value::Bool(true))),
            "false" => Ok(None),
            _ => anyhow::bail!(
                "{key} takes true or false, not {value:?} — usage: boc config set {key} <true|false>"
            ),
        },
        "default_model" => {
            let valid = !value.chars().any(|c| c.is_whitespace() || c.is_control())
                && matches!(value.split_once('/'), Some((provider, model))
                    if !provider.is_empty() && !model.is_empty()
                        && provider.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)));
            if !valid {
                anyhow::bail!(
                    "default_model takes \"<provider>/<model>\" (no spaces), not {value:?} — \
                     e.g. boc config set default_model inferway/qwen/qwen4-35b-a3b-uncensored"
                );
            }
            Ok(Some(Value::String(value.to_string())))
        }
        "small_model" => {
            // Same form as default_model; the refused
            // value is not echoed (it could be a secret
            // pasted into the wrong field).
            if !crate::small_model::valid_small_model(value) {
                anyhow::bail!(
                    "small_model takes \"<provider>/<model>\" (no spaces) — \
                     e.g. boc config set small_model inferway/qwen/qwen4-35b-a3b-uncensored"
                );
            }
            Ok(Some(Value::String(value.to_string())))
        }
        "default_agent" => {
            // Stored lowercase (agent names resolve
            // case-insensitively); a refused value is
            // not echoed, like small_model.
            if !crate::agents::valid_agent_name(value) {
                anyhow::bail!(
                    "default_agent takes an agent ID (segments of letters/digits, '-', '_',                      starting alphanumeric, joined by '/' for a nested agent) —                      e.g. boc config set default_agent team/reviewer;                      `boc agents` lists the defined agents"
                );
            }
            Ok(Some(Value::String(value.to_ascii_lowercase())))
        }
        "update_url" => {
            if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
                anyhow::bail!("update_url must be one URL with no spaces");
            }
            if let Some(problem) = endpoint_problem_label(value, "update_url") {
                anyhow::bail!("{problem} — refusing to store it");
            }
            let parsed = url::Url::parse(value).expect("endpoint_problem_label parsed it");
            if !parsed.username().is_empty() || parsed.password().is_some() {
                anyhow::bail!(
                    "update_url must not carry credentials (user:pass@…) — \
                     they would sit in plain text in config.json"
                );
            }
            if parsed.fragment().is_some() {
                anyhow::bail!("update_url must not carry a #fragment — it is never sent");
            }
            Ok(Some(Value::String(value.to_string())))
        }
        "temperature" => {
            // Stored as a JSON number, never a string, so the
            // file round-trips through AppConfig as a float.
            // Parse as f64 so the stored JSON number is what
            // the user typed (0.2, not f32's 0.20000000298…);
            // AppConfig reads it back as f32.
            let parsed: f64 = value.parse().map_err(|_| {
                anyhow::anyhow!(
                    "temperature takes a number from 0 to {}, not {value:?} — \
                     usage: boc config set temperature <0-{}>",
                    crate::provider::MAX_TEMPERATURE,
                    crate::provider::MAX_TEMPERATURE
                )
            })?;
            if !parsed.is_finite()
                || !(0.0..=f64::from(crate::provider::MAX_TEMPERATURE)).contains(&parsed)
            {
                anyhow::bail!(
                    "temperature must be a number from 0 to {}, got {value:?} — \
                     refusing to store it",
                    crate::provider::MAX_TEMPERATURE
                );
            }
            Ok(Some(
                serde_json::Number::from_f64(parsed)
                    .map(Value::Number)
                    .expect("validated finite temperature is a JSON number"),
            ))
        }
        "top_p" => {
            // Stored as a JSON number, like temperature:
            // parse as f64 so the file holds what was typed
            // (0.9, not f32's expansion); AppConfig reads it
            // back as f32.
            let parsed: f64 = value.parse().map_err(|_| {
                anyhow::anyhow!(
                    "top_p takes a number from 0 to {}, not {value:?} — \
                     usage: boc config set top_p <0-{}>",
                    crate::provider::MAX_TOP_P,
                    crate::provider::MAX_TOP_P
                )
            })?;
            if !parsed.is_finite()
                || !(0.0..=f64::from(crate::provider::MAX_TOP_P)).contains(&parsed)
            {
                anyhow::bail!(
                    "top_p must be a number from 0 to {}, got {value:?} — \
                     refusing to store it",
                    crate::provider::MAX_TOP_P
                );
            }
            Ok(Some(
                serde_json::Number::from_f64(parsed)
                    .map(Value::Number)
                    .expect("validated finite top_p is a JSON number"),
            ))
        }
        "top_k" => {
            let parsed: u32 = value.parse().map_err(|_| {
                anyhow::anyhow!(
                    "top_k takes a whole number from 1 to {}, not {value:?} — \
                     usage: boc config set top_k <1-{}>",
                    crate::provider::MAX_TOP_K,
                    crate::provider::MAX_TOP_K
                )
            })?;
            let valid = crate::provider::validate_top_k(parsed)
                .map_err(|err| anyhow::anyhow!("{err} — refusing to store it"))?;
            Ok(Some(Value::Number(valid.into())))
        }
        "min_p" => {
            // Stored as a JSON number, like top_p: parse
            // as f64 so the file holds what was typed
            // (0.1, not f32's expansion); AppConfig reads
            // it back as f32. Zero refused — it would
            // disable the floor, which unset spells.
            let parsed: f64 = value.parse().map_err(|_| {
                anyhow::anyhow!(
                    "min_p takes a number above 0 and at most {}, not {value:?} — \
                     usage: boc config set min_p <above 0 to {}>",
                    crate::provider::MAX_MIN_P,
                    crate::provider::MAX_MIN_P
                )
            })?;
            if !parsed.is_finite()
                || parsed <= 0.0
                || parsed > f64::from(crate::provider::MAX_MIN_P)
            {
                anyhow::bail!(
                    "min_p must be a number above 0 and at most {}, got {value:?} — \
                     refusing to store it",
                    crate::provider::MAX_MIN_P
                );
            }
            Ok(Some(
                serde_json::Number::from_f64(parsed)
                    .map(Value::Number)
                    .expect("validated finite min_p is a JSON number"),
            ))
        }
        "frequency_penalty" => {
            // Stored as a JSON number, like top_p; negative
            // values are real (they encourage repetition).
            let parsed: f64 = value.parse().map_err(|_| {
                anyhow::anyhow!(
                    "frequency_penalty takes a number from {} to {}, not {value:?} — \
                     usage: boc config set frequency_penalty <-2 to 2>",
                    crate::provider::MIN_PENALTY,
                    crate::provider::MAX_PENALTY
                )
            })?;
            if !parsed.is_finite()
                || !(f64::from(crate::provider::MIN_PENALTY)
                    ..=f64::from(crate::provider::MAX_PENALTY))
                    .contains(&parsed)
            {
                anyhow::bail!(
                    "frequency_penalty must be a number from {} to {}, got {value:?} — \
                     refusing to store it",
                    crate::provider::MIN_PENALTY,
                    crate::provider::MAX_PENALTY
                );
            }
            Ok(Some(
                serde_json::Number::from_f64(parsed)
                    .map(Value::Number)
                    .expect("validated finite frequency_penalty is a JSON number"),
            ))
        }
        "presence_penalty" => {
            // Stored as a JSON number, like top_p; negative
            // values are real (they encourage repetition).
            let parsed: f64 = value.parse().map_err(|_| {
                anyhow::anyhow!(
                    "presence_penalty takes a number from {} to {}, not {value:?} — \
                     usage: boc config set presence_penalty <-2 to 2>",
                    crate::provider::MIN_PENALTY,
                    crate::provider::MAX_PENALTY
                )
            })?;
            if !parsed.is_finite()
                || !(f64::from(crate::provider::MIN_PENALTY)
                    ..=f64::from(crate::provider::MAX_PENALTY))
                    .contains(&parsed)
            {
                anyhow::bail!(
                    "presence_penalty must be a number from {} to {}, got {value:?} — \
                     refusing to store it",
                    crate::provider::MIN_PENALTY,
                    crate::provider::MAX_PENALTY
                );
            }
            Ok(Some(
                serde_json::Number::from_f64(parsed)
                    .map(Value::Number)
                    .expect("validated finite presence_penalty is a JSON number"),
            ))
        }
        "max_output_tokens" => {
            let parsed: u32 = value.parse().map_err(|_| {
                anyhow::anyhow!(
                    "max_output_tokens takes a whole number from 1 to {}, not {value:?} — \
                     usage: boc config set max_output_tokens <1-{}>",
                    crate::provider::MAX_OUTPUT_TOKENS,
                    crate::provider::MAX_OUTPUT_TOKENS
                )
            })?;
            let valid = crate::provider::validate_max_output_tokens(parsed)
                .map_err(|err| anyhow::anyhow!("{err} — refusing to store it"))?;
            Ok(Some(Value::Number(valid.into())))
        }
        "seed" => {
            let parsed: i64 = value.parse().map_err(|_| {
                anyhow::anyhow!(
                    "seed takes a whole number from 0 to {}, not {value:?} — \
                     usage: boc config set seed <0-{}>",
                    crate::provider::MAX_SEED,
                    crate::provider::MAX_SEED
                )
            })?;
            let valid = crate::provider::validate_seed(parsed)
                .map_err(|err| anyhow::anyhow!("{err} — refusing to store it"))?;
            Ok(Some(Value::Number(valid.into())))
        }
        "reasoning_effort" => {
            let valid = crate::provider::parse_reasoning_effort(value).map_err(|err| {
                anyhow::anyhow!(
                    "{err} — usage: boc config set reasoning_effort <{}>",
                    crate::provider::REASONING_EFFORT_VALUES.join("|")
                )
            })?;
            Ok(Some(Value::String(valid.as_str().to_string())))
        }
        "parallel_tool_calls" => {
            // Unlike the two default-false booleans above,
            // `false` here is stored: absent sends no field,
            // `false` sends `parallel_tool_calls: false`.
            let valid = crate::provider::parse_parallel_tool_calls(value).map_err(|err| {
                anyhow::anyhow!(
                    "{err} — usage: boc config set parallel_tool_calls <true|false>"
                )
            })?;
            Ok(Some(Value::Bool(valid)))
        }
        "stop_sequences" => {
            // The one list key: a JSON array of strings, so a
            // delimiter containing a comma or newline is exact
            // (`'["END", "\n\n"]'`) — a comma-separated form
            // could not express either. Validated by core's
            // one validator; an empty array is refused (unset
            // is how "no stop field" is stored).
            let parsed: Vec<String> = serde_json::from_str(value).map_err(|_| {
                anyhow::anyhow!(
                    "stop_sequences takes a JSON array of strings, not {value:?} — \
                     usage: boc config set stop_sequences '[\"<seq>\", ...]' \
                     (1-{} sequences)",
                    crate::provider::MAX_STOP_SEQUENCES
                )
            })?;
            let valid = crate::provider::validate_stop_sequences(&parsed)
                .map_err(|err| anyhow::anyhow!("{err} — refusing to store it"))?;
            Ok(Some(Value::Array(
                valid.into_iter().map(Value::String).collect(),
            )))
        }
        "response_format" => {
            // `text` is stored, not removed: absent sends no
            // field, `text` explicitly asks for prose (and
            // overrides nothing standing — it is the standing
            // value a `--response-format json` flag beats).
            let valid = crate::provider::parse_response_format(value).map_err(|err| {
                anyhow::anyhow!(
                    "{err} — usage: boc config set response_format <{}>",
                    crate::provider::RESPONSE_FORMAT_VALUES.join("|")
                )
            })?;
            Ok(Some(Value::String(valid.as_str().to_string())))
        }
        "tool_choice" => {
            // `auto` is stored, not removed: absent keeps
            // the same wire value, but a stored `auto` is
            // the standing value a flag beats, and storing
            // it records the choice explicitly.
            let valid = crate::provider::parse_tool_choice(value).map_err(|err| {
                anyhow::anyhow!(
                    "{err} — usage: boc config set tool_choice <{}>",
                    crate::provider::TOOL_CHOICE_VALUES.join("|")
                )
            })?;
            Ok(Some(Value::String(valid.as_str().to_string())))
        }
        _ => unreachable!("caller checked SETTABLE_CONFIG_KEYS"),
    }
}

fn display_value(key: &str, value: &Value) -> Value {
    if key == "subagent_depth" {
        // Round 290: an unusable previous value
        // is never echoed.
        let mut warnings = Vec::new();
        subagent_depth_display_value(value, &mut warnings)
    } else if key == "share" {
        let mut warnings = Vec::new();
        share_display_value(value, &mut warnings)
    } else if key == "update" || key == "autoupdate" {
        // Round 239: an unusable previous value
        // is never echoed.
        let mut warnings = Vec::new();
        update_display_value(key, value, &mut warnings)
    } else if key == "shell" {
        // Round 236: an unusable previous value is
        // never echoed (it could be a secret pasted
        // into the wrong field).
        let mut warnings = Vec::new();
        shell_display_value(value, &mut warnings)
    } else if key == "update_url" {
        value
            .as_str()
            .map(|raw| Value::String(redact_url(raw)))
            .unwrap_or(Value::Null)
    } else {
        value.clone()
    }
}

/// Set or unset one top-level key in `<config_dir>/config.json`.
/// `value` is required for `set`, ignored for `unset`. Refusals
/// (unknown/complex key, invalid value, unparseable or wrong-typed
/// existing file) happen before anything is written, and the
/// existing file is left byte-identical.
pub fn edit_config(
    config_dir: &Path,
    action: &str,
    key: &str,
    value: Option<&str>,
    dry_run: bool,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<ConfigEdit> {
    if key.is_empty() || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        anyhow::bail!("config key {key:?} is not a key name");
    }
    if COMPLEX_CONFIG_KEYS.contains(&key) {
        anyhow::bail!(
            "{key:?} is structured config and cannot be {} here — providers/MCP/pricing/agents/formatters/provider lists/permission/permissions/instructions/skills/compaction/tool_output/tools/watcher/policies/experimental/mcp_timeout/lsp/worktree/attachment/media/websearch \
             are managed in Settings, `boc mcp connect`, `boc agents`, `boc formatters`, `boc permissions` and `boc import`; \
             settable keys: {}",
            if action == "set" { "set" } else { "unset" },
            SETTABLE_CONFIG_KEYS.join(", ")
        );
    }
    let stored = match action {
        "set" => {
            if !SETTABLE_CONFIG_KEYS.contains(&key) {
                let hint = suggest_key(key, KNOWN_TOP_LEVEL_KEYS)
                    .map(|s| format!(" — did you mean {s:?}?"))
                    .unwrap_or_default();
                anyhow::bail!(
                    "{key:?} cannot be set here{hint}; settable keys: {} \
                     (API keys are never written by this command — use Settings/OS keyring \
                     or api_key_env)",
                    SETTABLE_CONFIG_KEYS.join(", ")
                );
            }
            let value = value.ok_or_else(|| {
                anyhow::anyhow!("usage: boc config set [--json] [--dry-run] <key> <value>")
            })?;
            parse_set_value(key, value)?
        }
        "unset" => None,
        _ => anyhow::bail!("unknown config edit {action:?} (set or unset)"),
    };

    let config_path = config_dir.join("config.json");
    let file_existed = config_path.exists();
    let mut root = if file_existed {
        let text = std::fs::read_to_string(&config_path)
            .with_context(|| format!("reading config {}", config_path.display()))?;
        if text.trim().is_empty() {
            serde_json::Map::new()
        } else {
            let raw: Value = serde_json::from_str(&text).map_err(|err| {
                anyhow::anyhow!(
                    "config.json is not valid JSON (line {}, column {}) — refusing to \
                     edit it; fix it first (`boc config validate`), nothing was changed",
                    err.line(),
                    err.column()
                )
            })?;
            let Some(object) = raw.as_object() else {
                anyhow::bail!(
                    "config.json top level must be a JSON object — refusing to edit it, \
                     nothing was changed"
                );
            };
            // A wrong-typed section means the app cannot load this
            // file at all; editing around it would mask that.
            if let Err(err) = serde_json::from_value::<AppConfig>(raw.clone()) {
                anyhow::bail!(
                    "config.json values do not match the expected types (line {}, \
                     column {}) — refusing to edit it; see `boc config validate`, \
                     nothing was changed",
                    err.line(),
                    err.column()
                );
            }
            object.clone()
        }
    } else {
        serde_json::Map::new()
    };

    let previous = root.get(key).cloned();
    let previous_present = previous.is_some();
    // An unknown key's old value is never reported (it may be a
    // secret pasted into the wrong field); known keys are safe,
    // with update_url redacted.
    let previous_value = if KNOWN_TOP_LEVEL_KEYS.contains(&key) {
        previous.as_ref().map(|v| display_value(key, v))
    } else {
        None
    };
    match &stored {
        Some(new) => {
            root.insert(key.to_string(), new.clone());
        }
        None => {
            root.remove(key);
        }
    }
    let new_value = match action {
        "set" => Some(match &stored {
            Some(new) => display_value(key, new),
            None => Value::Bool(false),
        }),
        _ => None,
    };
    let changed = previous.as_ref() != root.get(key);
    let unknown_keys = unknown_config_keys(&Value::Object(root.clone()));

    let mut warnings = Vec::new();
    if key == "enable_project_hooks"
        && env(crate::hooks::ENABLE_PROJECT_HOOKS_ENV).is_some_and(|v| !v.trim().is_empty())
    {
        warnings.push(format!(
            "{} is set in the environment and overrides this config value",
            crate::hooks::ENABLE_PROJECT_HOOKS_ENV
        ));
    }
    if key == "enable_project_tools"
        && env(crate::custom_tools::ENABLE_PROJECT_TOOLS_ENV).is_some_and(|v| !v.trim().is_empty())
    {
        warnings.push(format!(
            "{} is set in the environment and overrides this config value",
            crate::custom_tools::ENABLE_PROJECT_TOOLS_ENV
        ));
    }
    if key == "update_url"
        && action == "set"
        && env(crate::update::UPDATE_URL_ENV).is_some_and(|v| !v.trim().is_empty())
    {
        warnings.push(format!(
            "{} is set in the environment and overrides this config value",
            crate::update::UPDATE_URL_ENV
        ));
    }
    if (key == "default_model" || key == "small_model") && action == "set" {
        if let Some(model) = value {
            let provider_id = model.split_once('/').map(|(p, _)| p).unwrap_or("");
            let configured = serde_json::from_value::<AppConfig>(Value::Object(root.clone()))
                .map(|c| c.provider(provider_id).is_some())
                .unwrap_or(false);
            if !configured && crate::provider::preset_by_id(provider_id).is_none() {
                warnings.push(format!(
                    "provider {provider_id:?} is neither a preset nor in config providers — \
                     stored anyway; `boc models` lists presets, `boc doctor` flags this"
                ));
            }
        }
    }

    let mut written = false;
    if changed && !dry_run {
        std::fs::create_dir_all(config_dir)
            .with_context(|| format!("creating config dir {}", config_dir.display()))?;
        let text = format!("{}\n", serde_json::to_string_pretty(&Value::Object(root))?);
        // Temp file in the same directory + rename, so a crash
        // mid-write cannot leave a truncated config.json.
        let temp = config_dir.join(format!(".config.json.tmp-{}", uuid::Uuid::new_v4()));
        let write_result = (|| -> Result<()> {
            std::fs::write(&temp, &text).with_context(|| format!("writing {}", temp.display()))?;
            #[cfg(unix)]
            if file_existed {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(meta) = std::fs::metadata(&config_path) {
                    let _ = std::fs::set_permissions(
                        &temp,
                        std::fs::Permissions::from_mode(meta.permissions().mode()),
                    );
                }
            }
            std::fs::rename(&temp, &config_path)
                .with_context(|| format!("replacing {}", config_path.display()))?;
            Ok(())
        })();
        if write_result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        write_result?;
        written = true;
    }

    Ok(ConfigEdit {
        action: action.to_string(),
        key: key.to_string(),
        config_path: config_path.display().to_string(),
        file_existed,
        file_created: written && !file_existed,
        dry_run,
        changed,
        written,
        previous_present,
        previous_value,
        new_value,
        unknown_keys,
        warnings,
    })
}

/// Whole-value OpenCode `{env:NAME}` reference
/// (round 226): returns the variable name when the
/// entire value is exactly that form and the name is
/// a usable environment-variable name. Anything else
/// (embedded, malformed, `{file:…}`) is `None` here;
/// [`substitute_env_refs`] handles embedded forms
/// and refuses the rest by name, never by value.
pub fn parse_env_ref(value: &str) -> Option<String> {
    let inner = value.trim().strip_prefix("{env:")?.strip_suffix('}')?;
    crate::provider::valid_api_key_env_name(inner).then(|| inner.to_string())
}

/// Substitute `{env:NAME}` references (whole-value or
/// embedded, e.g. `Bearer {env:TOKEN}`) from `env`.
/// `{file:…}` references are never read here — a
/// config value must not turn into a file read — and
/// a missing variable or malformed reference is an
/// error naming the variable/field class only; the
/// configured value and any substituted secret are
/// never included in the message.
pub fn substitute_env_refs(
    value: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    loop {
        let Some(start) = rest.find('{') else {
            out.push_str(rest);
            return Ok(out);
        };
        let tail = &rest[start..];
        if tail.starts_with("{file:") {
            return Err(
                "{file:...} references are not substituted here — put the value                  in an environment variable and reference it as {env:NAME}"
                    .to_string(),
            );
        }
        if !tail.starts_with("{env:") {
            out.push_str(&rest[..start + 1]);
            rest = &rest[start + 1..];
            continue;
        }
        let Some(end) = tail.find('}') else {
            return Err("unterminated {env:...} reference".to_string());
        };
        let name = &tail["{env:".len()..end];
        if !crate::provider::valid_api_key_env_name(name) {
            return Err("{env:...} does not name a usable environment variable".to_string());
        }
        let Some(resolved) = env(name).filter(|v| !v.is_empty()) else {
            return Err(format!("environment variable {name} is not set"));
        };
        out.push_str(&rest[..start]);
        out.push_str(&resolved);
        rest = &tail[end + 1..];
    }
}

/// Whether `name` is a usable HTTP header name
/// (RFC 9110 token, bounded).
pub fn valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'!' | b'#'
                        | b'$'
                        | b'%'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'+'
                        | b'-'
                        | b'.'
                        | b'^'
                        | b'_'
                        | b'`'
                        | b'|'
                        | b'~'
                )
        })
}

/// Why a configured provider header must not be sent,
/// if it must not (round 226): an unusable name, a
/// reserved name the client owns (`Authorization`
/// comes from the API key, `Content-Type`/`Host`/
/// `Content-Length` from the transport — a config
/// header must not override them), or a value with
/// control characters / over the cap. The value is
/// never included in the message.
pub fn header_problem(name: &str, value: &str) -> Option<String> {
    if !valid_header_name(name) {
        return Some("header name is not a usable HTTP header name".to_string());
    }
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "authorization" | "content-type" | "host" | "content-length" | "content-encoding"
    ) {
        return Some(format!(
            "header {name} is reserved (the client sets it) and is not sent from config"
        ));
    }
    if value.chars().count() > 8192 || value.chars().any(|c| c.is_control()) {
        return Some(format!(
            "header {name} value is too long or contains control characters"
        ));
    }
    None
}

/// Whether `id` is a usable provider/server id in
/// config lists and maps (round 227; shared by
/// merged-config discovery and list validation).
/// Ids are names, never values, so a usable one may
/// be echoed; an unusable one must not be (it could
/// be a pasted secret).
pub fn valid_provider_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        && id != "."
        && id != ".."
}

/// Bounds for a configured MCP `timeout` (ms,
/// round 227). Below 100ms no real server answers;
/// above 10 minutes a hung server would stall a
/// turn past any useful wait. Out-of-range refuses
/// by name instead of clamping silently.
pub const MCP_TIMEOUT_MIN_MS: u64 = 100;
pub const MCP_TIMEOUT_MAX_MS: u64 = 600_000;

pub fn mcp_timeout_problem(timeout_ms: u64) -> Option<String> {
    if (MCP_TIMEOUT_MIN_MS..=MCP_TIMEOUT_MAX_MS).contains(&timeout_ms) {
        None
    } else {
        Some(format!(
            "timeout {timeout_ms}ms is outside {MCP_TIMEOUT_MIN_MS}-{MCP_TIMEOUT_MAX_MS}ms"
        ))
    }
}

/// Why a configured MCP header must not be sent
/// (round 227), or `None` when it may.
/// `Authorization` is handled separately (Bearer
/// token / OAuth), so it is not a problem here;
/// the transport-owned names a config header must
/// not override are refused, as are unusable names
/// and control-character/oversized values. The
/// value is never included in the message.
pub fn mcp_header_problem(name: &str, value: &str) -> Option<String> {
    if !valid_header_name(name) {
        return Some("header name is not a usable HTTP header name".to_string());
    }
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "content-type"
            | "host"
            | "content-length"
            | "accept"
            | "connection"
            | "transfer-encoding"
            | "mcp-session-id"
            | "mcp-protocol-version"
    ) {
        return Some(format!(
            "header {name} is reserved (the MCP transport sets it) and is not sent from config"
        ));
    }
    if value.chars().count() > 8192 || value.chars().any(|c| c.is_control()) {
        return Some(format!(
            "header {name} value is too long or contains control characters"
        ));
    }
    None
}

/// Import an existing OpenCode config file
/// (`opencode.json` or `opencode.jsonc`).
pub fn import_opencode_json(path: impl AsRef<Path>) -> Result<AppConfig> {
    let path = path.as_ref();
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    import_opencode_str(&text).with_context(|| format!("parsing {}", path.display()))
}

/// Largest ancestor config file `--ancestors`
/// import will read (round 303; the merged-config
/// limit, so a file too big to merge live is too
/// big to import from an ancestor too).
const MAX_ANCESTOR_IMPORT_BYTES: u64 = 1_048_576;

/// Source label for one file in an ancestor import
/// (round 303): distance-named like round 302's
/// merged-config labels, with the real filename
/// (`.jsonc` stays `.jsonc`), forward slashes on
/// every OS, no absolute path leaked.
fn ancestor_import_source(depth: usize, in_opencode_dir: bool, file_name: &str) -> String {
    let file = if in_opencode_dir {
        format!(".opencode/{file_name}")
    } else {
        file_name.to_string()
    };
    if depth == 0 {
        format!("project ({file})")
    } else {
        format!("ancestor project ({}{file})", "../".repeat(depth))
    }
}

/// Deep-merge `overlay` over `base` (round 303):
/// objects merge key by key, every other value
/// (scalar, array, null) replaces — OpenCode's
/// config merge shape, so a nearer provider entry
/// inherits the ancestor fields it does not restate
/// while a nearer array (e.g. `disabled_providers`)
/// replaces the ancestor one whole. Import is the
/// explicit trust act, so this is a plain merge,
/// not the live project layers' tighten-only rules.
fn deep_merge_import(base: &mut Value, overlay: Value) {
    match (base, overlay) {
        (Value::Object(base_map), Value::Object(overlay_map)) => {
            for (key, value) in overlay_map {
                match base_map.get_mut(&key) {
                    Some(existing) => deep_merge_import(existing, value),
                    None => {
                        base_map.insert(key, value);
                    }
                }
            }
        }
        (slot, value) => *slot = value,
    }
}

/// Read one ancestor-import layer strictly (round
/// 303): a symlinked file, a file resolving
/// outside the checkout, an oversized file, or a
/// file that is not a JSON/JSONC object refuses
/// the whole import by source label — values are
/// never echoed and nothing is partially imported,
/// because the user explicitly asked for the whole
/// chain and a silent skip would import a config
/// they did not ask for.
fn read_ancestor_import_layer(
    path: &Path,
    source: &str,
    boundary: &Path,
) -> Result<serde_json::Map<String, Value>> {
    let meta = std::fs::symlink_metadata(path)
        .with_context(|| format!("{source}: could not stat ancestor config"))?;
    if meta.file_type().is_symlink() {
        anyhow::bail!(
            "{source}: symlinked ancestor config refused — nothing imported; \
             name the real file directly if you trust it"
        );
    }
    if !crate::paths::canonical_within(path, boundary) {
        anyhow::bail!(
            "{source}: ancestor config resolves outside the checkout \
             (symlink) — nothing imported"
        );
    }
    if !meta.is_file() || meta.len() > MAX_ANCESTOR_IMPORT_BYTES {
        anyhow::bail!(
            "{source}: ancestor config is not a file within the \
             {MAX_ANCESTOR_IMPORT_BYTES}-byte limit — nothing imported"
        );
    }
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("{source}: could not read ancestor config"))?;
    let stripped = strip_jsonc(&text)
        .map_err(|_| anyhow::anyhow!("{source}: invalid JSONC — nothing imported"))?;
    let root: Value = serde_json::from_str(&stripped)
        .map_err(|_| anyhow::anyhow!("{source}: invalid JSON — nothing imported"))?;
    match root {
        Value::Object(map) => Ok(map),
        _ => anyhow::bail!("{source}: ancestor config root is not an object — nothing imported"),
    }
}

/// Import an OpenCode config file **and its
/// ancestor chain** (round 303, `boc import
/// --ancestors`): the explicit opt-in that closes
/// the round-302 stated limit. Plain
/// [`import_opencode_json`] still reads only the
/// named file — importing is the trust act, and
/// silently pulling providers/MCP/shell from a
/// repo root the user never named would widen it.
/// With the opt-in, the git-bounded chain
/// ([`crate::paths::project_chain_dirs`]: the
/// named file's project directory, then each
/// ancestor up to and including the first `.git`,
/// at most 16; no boundary, no inheritance)
/// contributes its `opencode.json(c)` and
/// `.opencode/opencode.json(c)` files (`.jsonc`
/// wins a slot, as in live merged config),
/// farthest-first, `.opencode` before direct in
/// each directory, deep-merged
/// (`deep_merge_import`), and the named file
/// applies last so the file the user actually
/// pointed at always wins — even over its own
/// directory's other slot. A named file inside
/// `.opencode/` starts the chain at that
/// directory's parent. Ancestor layers are strict
/// (`read_ancestor_import_layer`: symlink,
/// escape, oversize, invalid or non-object
/// refuses everything, named by distance, values
/// never echoed); the named file keeps its
/// existing behaviour except that its root must
/// also be an object when merging. Returns the
/// config plus the source labels in apply order,
/// ending with `named file (applied last)`.
pub fn import_opencode_json_with_ancestors(
    path: impl AsRef<Path>,
) -> Result<(AppConfig, Vec<String>)> {
    let path = path.as_ref();
    let named_abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let named_dir = named_abs
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let start_dir = if named_dir.file_name().is_some_and(|n| n == ".opencode") {
        named_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or(named_dir)
    } else {
        named_dir
    };
    let chain = crate::paths::project_chain_dirs(&start_dir);
    let boundary = chain.last().cloned().unwrap_or_else(|| start_dir.clone());
    let named_canonical = std::fs::canonicalize(&named_abs).ok();
    let mut merged = Value::Object(serde_json::Map::new());
    let mut sources: Vec<String> = Vec::new();
    for (depth, dir) in chain.iter().enumerate().rev() {
        for in_opencode_dir in [true, false] {
            let slot_dir = if in_opencode_dir {
                dir.join(".opencode")
            } else {
                dir.clone()
            };
            let Some(candidate) = ["opencode.jsonc", "opencode.json"]
                .into_iter()
                .map(|name| slot_dir.join(name))
                .find(|candidate| candidate.exists())
            else {
                continue;
            };
            if named_canonical.is_some()
                && std::fs::canonicalize(&candidate).ok() == named_canonical
            {
                continue;
            }
            let file_name = candidate
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "opencode.json".to_string());
            let source = ancestor_import_source(depth, in_opencode_dir, &file_name);
            let layer = read_ancestor_import_layer(&candidate, &source, &boundary)?;
            deep_merge_import(&mut merged, Value::Object(layer));
            sources.push(source);
        }
    }
    // The named file applies last, whatever slot it
    // sits in. It is read with the plain import's
    // error context (the user named this path), but
    // a non-object root refuses here: merging
    // ancestors under a scalar would silently drop
    // the named file.
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let stripped = strip_jsonc(&text).context("invalid JSONC")?;
    let named_root: Value = serde_json::from_str(&stripped).context("invalid JSON")?;
    if !named_root.is_object() {
        anyhow::bail!(
            "named file root is not an object — nothing imported \
             (plain `boc import` without --ancestors keeps the loose behaviour)"
        );
    }
    deep_merge_import(&mut merged, named_root);
    sources.push("named file (applied last)".to_string());
    let config = import_opencode_str(&serde_json::to_string(&merged)?)?;
    Ok((config, sources))
}

/// Loosely parse OpenCode config JSON/JSONC into an
/// [`AppConfig`] (round 216: JSONC comments and
/// trailing commas, which OpenCode accepts and its
/// docs now lead with, used to fail the import).
///
/// Understands the shapes OpenCode actually writes:
/// - `"model": "provider/model"` → `default_model`
///   (round 341: or the expanded selector object
///   `{providerID, model, variant}`; the variant
///   is not retained at the root)
/// - `"small_model": "provider/model"` → `small_model` (round 224,
///   selector object the same way)
/// - `"default_agent": "<name>"` → `default_agent` (round 229)
/// - `"disabled_providers"` / `"enabled_providers"` (round 227)
/// - `"permission"` (round 228, carried raw)
/// - `"permissions"` (round 294, native V2 array
///   carried raw)
/// - `"instructions"` (round 232, carried raw)
/// - `"skills"` (round 265, carried raw: v2 array
///   or v1 `{paths, urls}` object; HTTP catalog
///   entries are dropped at discovery, not fetched)
/// - `"compaction"` (round 233, carried raw)
/// - `"snapshots"` / `"snapshot"` (round 234, carried raw)
/// - `"tool_output"` (round 235, carried raw)
/// - `"shell"` (round 236, carried raw)
/// - `"tools"` (round 237, carried raw)
/// - `"watcher"` (round 238, carried raw)
/// - `"update"` / `"autoupdate"` (round 239, carried raw)
/// - `"policies"` / `"experimental"` (round 240, carried raw)
/// - `"subagent_depth"` (round 290, carried
///   raw: importing is the explicit act that
///   lets a project-named depth apply from
///   user config afterwards; discovery
///   validates and caps above 1)
/// - `"websearch"` (round 342, carried raw:
///   boolean or `{provider}` object; importing
///   is the explicit act that lets a
///   project-named provider apply from user
///   config afterwards; keys stay env-only)
/// - `"warming"` (round 326, carried raw minus
///   its `prompt`; enabled warns as not applied
///   at discovery, no billed request is sent)
/// - `"media"` (round 292, native V2 spelling of
///   `attachment`, carried raw the same way)
/// - `"attachment"` (round 291, carried raw:
///   `{image: {...}}` object only; importing is
///   the explicit act that lets project-named
///   limits apply from user config afterwards)
/// - `"worktree"` (round 289, carried raw:
///   `{directory}` object only; importing is the
///   explicit act that lets a project-named
///   directory apply from user config afterwards)
/// - `"lsp"` (round 279, carried raw: `true` /
///   `false` / per-server object; importing is the
///   explicit act that lets a command apply from
///   user config afterwards)
/// - `"mcp.timeout"` / `"mcp_timeout"` (round 260, global MCP
///   timeout defaults carried raw; a per-server `timeout`
///   object/scalar carries on the server entry)
/// - `"provider": { "<id>": { "name", "options": {"baseURL", "apiKey"},
///   "models": { "<model-id>": {...} } } }` (v1) and the
///   v2 `"providers": { "<id>": {...} }` map form
///   (round 295: native V2 `settings.baseURL` /
///   `settings.apiKey` win over the v1 spellings,
///   `env`'s first valid name carries as
///   `api_key_env`, the v1 `api` endpoint alias
///   reads, and `models.<id>.disabled` /
///   `status: "deprecated"` carry as
///   `disabled_models`)
/// - `"mcp": { "<id>": { "type": "remote"|"local", "url",
///   "command": ["npx", ...] | "npx", "args": [...], "enabled",
///   "oauth": {...} } }` (v1) and the v2
/// - per-server `disabled` / `oauth: false` / `cwd` /
///   `environment` / `protocol` / `codemode` / `pool`
///   (round 261; codemode/pool true are named as
///   not applied on listings, a required
///   `2026-07-28` protocol refuses)
/// - `oauth.callback_port` / `redirect_uri` /
///   `auth_server_metadata_url` (round 262; a
///   literal `client_secret` is not copied, an
///   `{env:NAME}` one carries as
///   `client_secret_env`)
///   `"mcp": { "servers": { "<id>": {...} } }` form
/// - `"mcpServers": { ... }` (Claude-style) as a fallback
/// - our own `"providers": [...]` / `"default_model"` round-trip shape
///
/// Anything unrecognized is ignored. Comment markers
/// and commas inside string values are never touched.
pub fn import_opencode_str(text: &str) -> Result<AppConfig> {
    let stripped = strip_jsonc(text).context("invalid JSONC")?;
    let root: Value = serde_json::from_str(&stripped).context("invalid JSON")?;
    let mut config = AppConfig::default();
    let Some(obj) = root.as_object() else {
        return Ok(config);
    };

    // Default model: OpenCode "model", or our
    // "default_model" (round 341: string or the
    // expanded selector object; the root retains
    // only provider + model, so a variant does
    // not carry into native config).
    config.default_model = obj
        .get("model")
        .and_then(|value| crate::small_model::parse_model_selector(value).0)
        .or_else(|| {
            obj.get("default_model")
                .and_then(|value| crate::small_model::parse_model_selector(value).0)
        })
        .map(|selector| selector.reference);

    // Small model (round 224): OpenCode's
    // "small_model" spelling is ours too. Importing
    // is the user's explicit act, so an imported
    // value may take effect from user config.
    config.small_model = obj
        .get("small_model")
        .and_then(|value| crate::small_model::parse_model_selector(value).0)
        .map(|selector| selector.reference);

    // Default agent (round 229): carried as written
    // (lowercased like every agent name); resolution
    // validates it against the catalog per turn and
    // falls back with a warning when it does not
    // name a visible primary agent.
    config.default_agent = obj
        .get("default_agent")
        .and_then(Value::as_str)
        .map(|name| name.trim().to_ascii_lowercase())
        .filter(|name| !name.is_empty());

    config.enable_project_hooks = obj
        .get("enable_project_hooks")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    config.enable_project_tools = obj
        .get("enable_project_tools")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    config.close_to_tray = obj
        .get("close_to_tray")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if let Some(pricing) = obj.get("model_pricing") {
        if let Ok(map) = serde_json::from_value(pricing.clone()) {
            config.model_pricing = map;
        }
    }

    // Providers: OpenCode map form.
    if let Some(providers) = obj.get("provider").and_then(Value::as_object) {
        for (id, value) in providers {
            config.providers.push(parse_provider(id, value));
        }
    }
    // Providers: v2 map form ("providers": { "<id>": {...} }).
    if let Some(providers) = obj.get("providers").and_then(Value::as_object) {
        for (id, value) in providers {
            config.upsert_provider(parse_provider(id, value));
        }
    }
    // Providers: our array form.
    if let Some(providers) = obj.get("providers").and_then(Value::as_array) {
        for value in providers {
            if let Ok(p) = serde_json::from_value::<ProviderConfig>(value.clone()) {
                if !p.id.is_empty() {
                    config.upsert_provider(p);
                }
            }
        }
    }
    config.providers.sort_by(|a, b| a.id.cmp(&b.id));

    // MCP servers: OpenCode "mcp" map, else Claude-style "mcpServers",
    // else our own "mcp" round-trip shape (same map, our field names —
    // parse_mcp_server handles both).
    let mcp_map = obj
        .get("mcp")
        .and_then(Value::as_object)
        .map(|mcp| {
            // v2 nests the servers: "mcp": { "servers": {...} }.
            // A v1 server literally named "servers" with a
            // type/command/url still parses as a server.
            match mcp.get("servers").and_then(Value::as_object) {
                Some(servers)
                    if !mcp.contains_key("type")
                        && !mcp.contains_key("command")
                        && !mcp.contains_key("url") =>
                {
                    servers
                }
                _ => mcp,
            }
        })
        .or_else(|| obj.get("mcpServers").and_then(Value::as_object));
    if let Some(servers) = mcp_map {
        for (id, value) in servers {
            // Round 260: `mcp.timeout` is the global
            // default object, not a server named
            // "timeout" (unless it carries a
            // type/command/url, when it is one).
            if id == "timeout"
                && value.is_object()
                && value.get("type").is_none()
                && value.get("command").is_none()
                && value.get("url").is_none()
            {
                continue;
            }
            config.mcp.insert(id.clone(), parse_mcp_server(value));
        }
    }
    // Round 260: global MCP timeout defaults —
    // `mcp.timeout` (v2 object) or our top-level
    // `mcp_timeout`, carried raw; discovery
    // validates fields. Importing is the user's
    // explicit act, so an imported value may
    // apply from user config afterwards — a
    // project file that was never imported
    // cannot set it.
    if let Some(timeout) = obj
        .get("mcp")
        .and_then(Value::as_object)
        .and_then(|mcp| mcp.get("timeout"))
        .filter(|value| value.is_object())
        .or_else(|| obj.get("mcp_timeout"))
    {
        config.mcp_timeout = Some(timeout.clone());
    }

    // JSON-config agents (round 221): carried raw;
    // `crate::agents` validates them at discovery.
    // Importing must not silently drop them.
    if let Some(agents) = obj.get("agent").and_then(Value::as_object) {
        config.agent = agents.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    }
    if let Some(agents) = obj.get("agents").and_then(Value::as_object) {
        config.agents = agents.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    }
    // Deprecated `"mode"` agent map (round 296):
    // carried raw the same way; discovery loads
    // its entries as primary agents.
    if let Some(agents) = obj.get("mode").and_then(Value::as_object) {
        config.mode = agents.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    }

    // JSON-config commands (round 231): carried
    // raw; `crate::commands` validates them at
    // discovery. Importing must not silently drop
    // them.
    if let Some(commands) = obj.get("command").and_then(Value::as_object) {
        config.command = commands
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
    }
    if let Some(commands) = obj.get("commands").and_then(Value::as_object) {
        config.commands = commands
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
    }

    // Formatter settings (round 222): carried raw;
    // `crate::formatters` validates them at
    // discovery. Importing is the user's explicit
    // act, so an imported `"formatter"` may enable
    // formatting from user config afterwards.
    if let Some(formatter) = obj.get("formatter") {
        config.formatter = Some(formatter.clone());
    }

    // Provider enable/disable lists (round 227):
    // usable ids only, deduped; an unusable entry
    // is dropped rather than carried (it could be
    // a pasted secret, and inspection would flag
    // the imported file). Empty enabled list stays
    // absent (no allowlist).
    let id_list = |key: &str| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(entries) = obj.get(key).and_then(Value::as_array) {
            for entry in entries {
                if let Some(id) = entry.as_str().map(str::trim) {
                    if valid_provider_id(id) && !out.iter().any(|seen| seen == id) {
                        out.push(id.to_string());
                    }
                }
            }
        }
        out
    };
    // Top-level permission rules (round 228):
    // carried raw (string/object only);
    // `crate::merged_config` validates them at
    // discovery. Importing is the user's explicit
    // act, so an imported `permission` may loosen
    // from user config afterwards — a project
    // file that was never imported only tightens.
    if let Some(permission) = obj.get("permission") {
        if permission.is_string() || permission.is_object() {
            config.permission = Some(permission.clone());
        }
    }
    // Native V2 permission rules (round 294):
    // carried raw (array only), same trust shape
    // as `permission` above.
    if let Some(permissions) = obj.get("permissions") {
        if permissions.is_array() {
            config.permissions = Some(permissions.clone());
        }
    }

    // Extra instruction files (round 232):
    // carried raw (array only);
    // `crate::merged_config` validates entries
    // at discovery, URL entries dropped there.
    if let Some(instructions) = obj.get("instructions") {
        if instructions.is_array() {
            config.instructions = Some(instructions.clone());
        }
    }

    // Extra skill directories (round 265):
    // carried raw (array or v1 object only);
    // `crate::merged_config` validates entries
    // at discovery, URL entries dropped there.
    // Importing is the user's explicit act, so
    // an imported absolute/`~/…` directory may
    // load from user config afterwards — a
    // project file that was never imported is
    // confined to relative project paths.
    if let Some(skills) = obj.get("skills") {
        if skills.is_array() || skills.is_object() {
            config.skills = Some(skills.clone());
        }
    }

    // Compaction settings (round 233): carried
    // raw (object only); `crate::merged_config`
    // validates fields at discovery. Importing
    // is the user's explicit act, so an imported
    // `compaction` may apply from user config
    // afterwards — a project file that was never
    // imported cannot set it.
    if let Some(compaction) = obj.get("compaction") {
        if compaction.is_object() {
            config.compaction = Some(compaction.clone());
        }
    }

    // Undo-snapshot capture (round 234):
    // carried raw (either spelling, any shape —
    // discovery validates and an unusable value
    // warns there instead of vanishing here).
    // Importing is the user's explicit act, so
    // an imported `false` may apply from user
    // config afterwards — a project file that
    // was never imported cannot switch undo off.
    if let Some(snapshots) = obj.get("snapshots") {
        config.snapshots = Some(snapshots.clone());
    }
    if let Some(snapshot) = obj.get("snapshot") {
        config.snapshot = Some(snapshot.clone());
    }

    // Tool-output truncation (round 235):
    // carried raw (object only);
    // `crate::merged_config` validates fields at
    // discovery. Importing is the user's
    // explicit act, so an imported value may
    // raise the limits from user config
    // afterwards — a project file that was
    // never imported may only lower them.
    if let Some(tool_output) = obj.get("tool_output") {
        if tool_output.is_object() {
            config.tool_output = Some(tool_output.clone());
        }
    }

    // Shell (round 236): carried raw (any shape
    // — discovery validates and an unusable value
    // warns there instead of vanishing here).
    // Importing is the user's explicit act, so an
    // imported shell may apply from user config
    // afterwards — a project file that was never
    // imported cannot choose the shell.
    if let Some(shell) = obj.get("shell") {
        config.shell = Some(shell.clone());
    }

    // Global tools map (round 237): carried raw
    // (object only); `crate::merged_config`
    // validates entries at discovery. Importing
    // is the user's explicit act, so an imported
    // `true` may re-enable from user config
    // afterwards — a project file that was never
    // imported may only disable.
    if let Some(tools) = obj.get("tools") {
        if tools.is_object() {
            config.tools = Some(tools.clone());
        }
    }

    // Watcher ignore globs (round 238): carried
    // raw (object only); `crate::merged_config`
    // validates entries at discovery. Importing
    // is the user's explicit act; a project file
    // that was never imported may still add
    // patterns live (tighten-only).
    if let Some(watcher) = obj.get("watcher") {
        if watcher.is_object() {
            config.watcher = Some(watcher.clone());
        }
    }

    // Update mode (round 239): carried raw
    // (either spelling, any shape — discovery
    // validates and an unusable value warns
    // there instead of vanishing here).
    // Importing is the user's explicit act, so
    // an imported mode may apply from user
    // config afterwards — a project file that
    // was never imported cannot set it.
    if let Some(update) = obj.get("update") {
        config.update = Some(update.clone());
    }
    if let Some(autoupdate) = obj.get("autoupdate") {
        config.autoupdate = Some(autoupdate.clone());
    }
    // Share mode (round 370): carried raw;
    // importing is the user's explicit act, so an
    // imported mode applies from user config —
    // a project `disabled` still sticks over it.
    if let Some(share) = obj.get("share") {
        config.share = Some(share.clone());
    }

    // Policies (round 240): carried raw (array /
    // object only); `crate::merged_config`
    // validates statements at discovery.
    // Importing is the user's explicit act, so
    // imported statements evaluate at user
    // authority afterwards — broader than a
    // project file that was never imported.
    if let Some(policies) = obj.get("policies") {
        if policies.is_array() {
            config.policies = Some(policies.clone());
        }
    }
    if let Some(experimental) = obj.get("experimental") {
        if experimental.is_object() {
            config.experimental = Some(experimental.clone());
        }
    }

    // Language servers (round 279): carried raw
    // (boolean or object only); discovery
    // validates. Importing is the user's explicit
    // act, so an imported command may apply from
    // user config afterwards — a project file
    // that was never imported may only disable.
    // Worktree parent (round 289): carried raw
    // (object only); discovery validates.
    // Importing is the user's explicit act, so an
    // imported directory may apply from user
    // config afterwards — a project file that was
    // never imported cannot choose it.
    // Subagent depth (round 290): carried raw
    // (any shape — discovery validates and an
    // unusable value warns there instead of
    // vanishing here).
    if let Some(depth) = obj.get("subagent_depth") {
        config.subagent_depth = Some(depth.clone());
    }
    // Cache warming (round 326): carried raw
    // (boolean or object); discovery validates
    // and an enabled value warns as not applied
    // there. The object `prompt` is dropped on
    // import \u{2014} warming requests are parked,
    // so the prompt text is never stored here.
    if let Some(warming) = obj.get("warming") {
        if warming.is_boolean() {
            config.warming = Some(warming.clone());
        } else if let Some(object) = warming.as_object() {
            let mut object = object.clone();
            object.remove("prompt");
            config.warming = Some(Value::Object(object));
        }
    }
    // Web search (round 342): carried raw
    // (boolean or object only); discovery
    // validates. Importing is the user's explicit
    // act, so an imported provider may apply from
    // user config afterwards — a project file
    // that was never imported may only disable.
    // Any key-like field inside the object warns
    // by name at discovery and is never used.
    if let Some(websearch) = obj.get("websearch") {
        if websearch.is_boolean() || websearch.is_object() {
            config.websearch = Some(websearch.clone());
        }
    }
    // Attachment limits (round 291): carried
    // raw (object only); discovery validates.
    if let Some(attachment) = obj.get("attachment") {
        if attachment.is_object() {
            config.attachment = Some(attachment.clone());
        }
    }
    // Media limits (round 292): native V2
    // spelling, carried raw (object only).
    if let Some(media) = obj.get("media") {
        if media.is_object() {
            config.media = Some(media.clone());
        }
    }
    if let Some(worktree) = obj.get("worktree") {
        if worktree.is_object() {
            config.worktree = Some(worktree.clone());
        }
    }

    if let Some(lsp) = obj.get("lsp") {
        if lsp.is_boolean() || lsp.is_object() {
            config.lsp = Some(lsp.clone());
        }
    }

    config.disabled_providers = id_list("disabled_providers");
    let enabled = id_list("enabled_providers");
    if !enabled.is_empty() {
        config.enabled_providers = Some(enabled);
    }

    Ok(config)
}

/// Strip JSONC comments (`//…`, `/*…*/`) and trailing
/// commas, string-aware: comment markers or commas
/// inside a string value survive byte-for-byte, and
/// newlines inside block comments are kept so serde
/// error positions stay meaningful. An unterminated
/// block comment or string is an error, never a
/// silent truncation.
pub(crate) fn strip_jsonc(text: &str) -> Result<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            // Copy the whole string verbatim.
            out.push(c);
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                out.push(ch);
                i += 1;
                if ch == '\\' {
                    if i < chars.len() {
                        out.push(chars[i]);
                        i += 1;
                    }
                } else if ch == '"' {
                    closed = true;
                    break;
                }
            }
            if !closed {
                anyhow::bail!("unterminated string");
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    i += 2;
                    closed = true;
                    break;
                }
                if chars[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            if !closed {
                anyhow::bail!("unterminated block comment");
            }
            out.push(' ');
            continue;
        }
        out.push(c);
        i += 1;
    }
    // Trailing commas: a comma whose next non-space
    // character closes an object/array, outside strings.
    let chars: Vec<char> = out.chars().collect();
    let mut cleaned = String::with_capacity(out.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            cleaned.push(c);
            i += 1;
            while i < chars.len() {
                let ch = chars[i];
                cleaned.push(ch);
                i += 1;
                if ch == '\\' && i < chars.len() {
                    cleaned.push(chars[i]);
                    i += 1;
                } else if ch == '"' {
                    break;
                }
            }
            continue;
        }
        if c == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if matches!(chars.get(j), Some('}') | Some(']')) {
                i += 1;
                continue;
            }
        }
        cleaned.push(c);
        i += 1;
    }
    Ok(cleaned)
}

fn parse_provider(id: &str, value: &Value) -> ProviderConfig {
    let mut provider = ProviderConfig {
        id: id.to_string(),
        ..Default::default()
    };
    let Some(obj) = value.as_object() else {
        return provider;
    };
    provider.name = obj.get("name").and_then(Value::as_str).map(str::to_string);
    // Direct fields (loose variants) …
    provider.base_url = str_field(obj, &["base_url", "baseURL", "baseUrl", "url", "api"]);
    provider.api_key = str_field(obj, &["api_key", "apiKey"]);
    provider.api_key_env = str_field(obj, &["api_key_env", "apiKeyEnv"]);
    // … and OpenCode's nested "options".
    if let Some(options) = obj.get("options").and_then(Value::as_object) {
        if provider.base_url.is_none() {
            provider.base_url = str_field(options, &["baseURL", "base_url", "baseUrl", "url"]);
        }
        if provider.api_key.is_none() {
            provider.api_key = str_field(options, &["apiKey", "api_key"]);
        }
        if provider.api_key_env.is_none() {
            provider.api_key_env = str_field(options, &["apiKeyEnv", "api_key_env"]);
        }
        // Round 226: options.headers (and a direct
        // "headers" map below). Values keep their
        // `{env:…}` form; resolution happens when a
        // client is built, never at import/display.
        if let Some(headers) = options.get("headers").and_then(Value::as_object) {
            for (name, value) in headers {
                if let Some(value) = value.as_str() {
                    provider.headers.insert(name.clone(), value.to_string());
                }
            }
        }
        // Round 309: v1 `options.timeout` /
        // `headerTimeout` / `chunkTimeout` carry
        // over on import (usable shapes only —
        // import has no warning surface, exactly
        // like other import fields; live trusted
        // layers warn by name).
        for (key, slot) in [
            ("timeout", &mut provider.timeouts.timeout),
            ("headerTimeout", &mut provider.timeouts.header_timeout),
            ("chunkTimeout", &mut provider.timeouts.chunk_timeout),
        ] {
            if let Some(value) = options.get(key) {
                if let Some(parsed) = crate::provider::parse_provider_timeout(value) {
                    *slot = Some(parsed);
                }
            }
        }
        // Round 310: v1 `options.setCacheKey`
        // carries over on import (boolean only;
        // anything else drops, import has no
        // warning surface).
        if let Some(value) = options.get("setCacheKey").and_then(Value::as_bool) {
            provider.set_cache_key = Some(value);
        }
        // Round 320: v1 `options.reasoningEffort`
        // carries over on import (usable only).
        // Round 321: v1 `options.textVerbosity`
        // likewise.
        if id != crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            provider.reasoning_effort = crate::provider::parse_settings_reasoning_effort(options).0;
            provider.text_verbosity = crate::provider::parse_settings_text_verbosity(options).0;
            // Round 329: v1 `options.serviceTier`
            // likewise.
            provider.service_tier = crate::provider::parse_settings_service_tier(options).0;
            // Round 330: v1
            // `options.parallelToolCalls` likewise.
            provider.parallel_tool_calls =
                crate::provider::parse_settings_parallel_tool_calls(options).0;
            // Round 331: v1 `options.temperature`
            // likewise.
            provider.temperature = crate::provider::parse_settings_temperature(options).0;
            // Round 332: v1 `options.topP`
            // likewise.
            provider.top_p = crate::provider::parse_settings_top_p(options).0;
            // Round 333: v1
            // `options.frequencyPenalty` /
            // `options.presencePenalty` likewise.
            provider.frequency_penalty =
                crate::provider::parse_settings_frequency_penalty(options).0;
            provider.presence_penalty = crate::provider::parse_settings_presence_penalty(options).0;
            // Round 334: v1 `options.topK` /
            // `options.minP` likewise.
            provider.top_k = crate::provider::parse_settings_top_k(options).0;
            provider.min_p = crate::provider::parse_settings_min_p(options).0;
            // Round 335: v1 `options.seed`
            // likewise.
            provider.seed = crate::provider::parse_settings_seed(options).0;
            // Round 336: v1 `options.maxTokens`
            // likewise.
            provider.max_tokens = crate::provider::parse_settings_max_tokens(options).0;
            // Round 337: v1
            // `options.stopSequences` likewise.
            provider.stop_sequences = crate::provider::parse_settings_stop_sequences(options).0;
            // Round 338: v1
            // `options.responseFormat` /
            // `options.toolChoice` likewise.
            let (response_format, response_schema, _) =
                crate::provider::parse_settings_response_format(options);
            provider.response_format = response_format;
            provider.response_schema = response_schema;
            let (tool_choice, tool_choice_name, _) =
                crate::provider::parse_settings_tool_choice(options);
            provider.tool_choice = tool_choice;
            provider.tool_choice_name = tool_choice_name;
        }
    }
    // Round 295: native V2 `env` (ordered credential
    // variable names) and `settings.baseURL` /
    // `settings.apiKey` (a valid V2 value wins over
    // the v1 spellings). Round 299: the whole chain
    // carries over on import — first valid name is
    // the primary, the rest are fallbacks in order
    // (unusable entries drop; import has no warning
    // surface).
    if provider.api_key.is_none() && provider.api_key_env.is_none() {
        if let Some(entries) = obj.get("env").and_then(Value::as_array) {
            let mut names: Vec<String> = Vec::new();
            for name in entries
                .iter()
                .take(16)
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|name| crate::provider::valid_api_key_env_name(name))
            {
                if !names.iter().any(|seen| seen == name) {
                    names.push(name.to_string());
                }
            }
            let mut names = names.into_iter();
            provider.api_key_env = names.next();
            provider.api_key_env_fallbacks = names.collect();
        }
    }
    if let Some(settings) = obj.get("settings").and_then(Value::as_object) {
        if let Some(base_url) = str_field(settings, &["baseURL", "base_url", "baseUrl", "url"]) {
            provider.base_url = Some(base_url);
        }
        if let Some(api_key) = str_field(settings, &["apiKey", "api_key"]) {
            provider.api_key = Some(api_key);
            provider.api_key_env = None;
            provider.api_key_env_fallbacks.clear();
        }
        // Round 309: a valid V2 `settings.*`
        // timeout wins over the v1 `options.*`
        // spelling field-for-field; an invalid
        // one overrides nothing.
        for (key, slot) in [
            ("timeout", &mut provider.timeouts.timeout),
            ("headerTimeout", &mut provider.timeouts.header_timeout),
            ("chunkTimeout", &mut provider.timeouts.chunk_timeout),
        ] {
            if let Some(value) = settings.get(key) {
                if let Some(parsed) = crate::provider::parse_provider_timeout(value) {
                    *slot = Some(parsed);
                }
            }
        }
        // Round 310: a valid V2
        // `settings.setCacheKey` wins over the v1
        // spelling; an invalid one overrides
        // nothing.
        if let Some(value) = settings.get("setCacheKey").and_then(Value::as_bool) {
            provider.set_cache_key = Some(value);
        }
        // Round 319: provider `settings.cache.ttl`
        // carries over on import (usable only;
        // Experiential Labs never takes it).
        if id != crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
            let (ttl, warming, _) = crate::provider::parse_cache_settings(settings);
            provider.cache_ttl = ttl;
            // Round 326: provider
            // `settings.cache.warming` carries
            // over on import (usable only; an
            // enabled value then warns on
            // inspection/live load as the parked
            // billed request it is).
            provider.cache_warming = warming;
            // Round 320: a valid V2
            // `settings.reasoningEffort` wins over
            // the v1 spelling; an invalid one
            // overrides nothing.
            if let Some(effort) = crate::provider::parse_settings_reasoning_effort(settings).0 {
                provider.reasoning_effort = Some(effort);
            }
            // Round 321: a valid V2
            // `settings.textVerbosity` wins over
            // the v1 spelling; an invalid one
            // overrides nothing.
            if let Some(verbosity) = crate::provider::parse_settings_text_verbosity(settings).0 {
                provider.text_verbosity = Some(verbosity);
            }
            // Round 329: a valid V2
            // `settings.serviceTier` wins over the
            // v1 spelling; an invalid one overrides
            // nothing.
            if let Some(tier) = crate::provider::parse_settings_service_tier(settings).0 {
                provider.service_tier = Some(tier);
            }
            // Round 330: a valid V2
            // `settings.parallelToolCalls` wins
            // over the v1 spelling; an invalid one
            // overrides nothing.
            if let Some(value) = crate::provider::parse_settings_parallel_tool_calls(settings).0 {
                provider.parallel_tool_calls = Some(value);
            }
            // Round 331: a valid V2
            // `settings.temperature` wins over
            // the v1 spelling; an invalid one
            // overrides nothing.
            if let Some(value) = crate::provider::parse_settings_temperature(settings).0 {
                provider.temperature = Some(value);
            }
            // Round 332: a valid V2
            // `settings.topP` wins over the v1
            // spelling; an invalid one overrides
            // nothing.
            if let Some(value) = crate::provider::parse_settings_top_p(settings).0 {
                provider.top_p = Some(value);
            }
            // Round 333: valid V2
            // `settings.frequencyPenalty` /
            // `settings.presencePenalty` win
            // over the v1 spellings; invalid
            // ones override nothing.
            if let Some(value) = crate::provider::parse_settings_frequency_penalty(settings).0 {
                provider.frequency_penalty = Some(value);
            }
            if let Some(value) = crate::provider::parse_settings_presence_penalty(settings).0 {
                provider.presence_penalty = Some(value);
            }
            // Round 334: valid V2
            // `settings.topK` / `settings.minP`
            // win over the v1 spellings;
            // invalid ones override nothing.
            if let Some(value) = crate::provider::parse_settings_top_k(settings).0 {
                provider.top_k = Some(value);
            }
            if let Some(value) = crate::provider::parse_settings_min_p(settings).0 {
                provider.min_p = Some(value);
            }
            // Round 335: a valid V2
            // `settings.seed` wins over the
            // v1 spelling; an invalid one
            // overrides nothing.
            if let Some(value) = crate::provider::parse_settings_seed(settings).0 {
                provider.seed = Some(value);
            }
            // Round 336: a valid V2
            // `settings.maxTokens` wins over
            // the v1 spelling; an invalid one
            // overrides nothing.
            if let Some(value) = crate::provider::parse_settings_max_tokens(settings).0 {
                provider.max_tokens = Some(value);
            }
            // Round 337: a valid V2
            // `settings.stopSequences` wins
            // over the v1 spelling; an invalid
            // one overrides nothing.
            if let Some(value) = crate::provider::parse_settings_stop_sequences(settings).0 {
                provider.stop_sequences = Some(value);
            }
            // Round 338: valid V2
            // `settings.responseFormat` /
            // `settings.toolChoice` win over
            // the v1 spellings; invalid ones
            // override nothing.
            let (response_format, response_schema, _) =
                crate::provider::parse_settings_response_format(settings);
            if let Some(value) = response_format {
                provider.response_format = Some(value);
                provider.response_schema = response_schema;
            }
            let (tool_choice, tool_choice_name, _) =
                crate::provider::parse_settings_tool_choice(settings);
            if let Some(value) = tool_choice {
                provider.tool_choice = Some(value);
                provider.tool_choice_name = tool_choice_name;
            }
            // Round 323: provider
            // `settings.encoding` carries over on
            // import (usable only).
            provider.encoding = crate::provider::parse_settings_encoding(settings).0;
            // Round 324: provider
            // `settings.transport` carries over
            // on import (usable only; a
            // `websocket` value then warns on
            // inspection/live load as the HTTP
            // fallback it is).
            provider.transport = crate::provider::parse_settings_transport(settings).0;
            // Round 325: provider
            // `settings.compaction.type` carries
            // over on import (usable only; a
            // `native` value then warns on
            // inspection/live load as the
            // local-summary fallback it is).
            provider.compaction_type = crate::provider::parse_settings_compaction(settings).0;
        }
    }
    if let Some(headers) = obj.get("headers").and_then(Value::as_object) {
        for (name, value) in headers {
            if let Some(value) = value.as_str() {
                provider
                    .headers
                    .entry(name.clone())
                    .or_insert_with(|| value.to_string());
            }
        }
    }
    // Round 311: provider `body` carries over on
    // import (sanitized fields only — reserved or
    // oversized fields drop; import has no warning
    // surface, live trusted layers warn by name).
    if let Some(body) = obj.get("body").and_then(Value::as_object) {
        let map: BTreeMap<String, Value> = body
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        provider.body = crate::provider::sanitize_provider_body(&map).0;
    }
    // Round 317: provider `compatibility`
    // carries over on import (usable fields
    // only; import has no warning surface, live
    // trusted layers warn by name).
    // Experiential Labs never takes it.
    if id != crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
        if let Some(value) = obj.get("compatibility") {
            provider.compatibility = crate::provider::parse_compatibility(value).0;
        }
    }
    // Round 226: an apiKey that is exactly
    // `{env:NAME}` is an env reference, not a literal
    // key — importing it literally (the pre-226
    // behaviour) sent the reference text as the key.
    if let Some(name) = provider.api_key.as_deref().and_then(parse_env_ref) {
        provider.api_key = None;
        if provider.api_key_env.is_none() {
            provider.api_key_env = Some(name);
        }
    }
    // Models: map of id → definition, or a plain string array.
    // Round 295: `disabled: true` / v1
    // `status: "deprecated"` removes the model from
    // selection on import too.
    let model_disabled = |definition: &Value| {
        definition.get("disabled").and_then(Value::as_bool) == Some(true)
            || definition.get("status").and_then(Value::as_str) == Some("deprecated")
    };
    match obj.get("models") {
        Some(Value::Object(models)) => {
            provider.disabled_models = models
                .iter()
                .filter(|(_, definition)| model_disabled(definition))
                .map(|(model_id, _)| model_id.clone())
                .collect();
            provider.disabled_models.sort();
            provider.models = models
                .iter()
                .filter(|(_, definition)| !model_disabled(definition))
                .map(|(model_id, _)| model_id.clone())
                .collect();
            provider.models.sort();
            // Round 278: declared variants carry over
            // on import (the user's explicit trust
            // act), allowlisted fields only; warnings
            // have no surface here, so unusable fields
            // drop exactly as other import fields do —
            // live trusted layers warn by name.
            for (model_id, definition) in models {
                if model_disabled(definition) {
                    continue;
                }
                let mut warnings = Vec::new();
                let variants = crate::variants::parse_model_variants(
                    definition,
                    "import",
                    id,
                    model_id,
                    &mut warnings,
                );
                if !variants.is_empty() {
                    provider.model_variants.insert(model_id.clone(), variants);
                }
                // Round 315: `name` / `limit` / `cost`
                // / `capabilities` carry over on
                // import (usable fields only; import
                // has no warning surface, live trusted
                // layers warn by name). Experiential
                // Labs never takes metadata.
                if id != crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    let mut meta_warnings = Vec::new();
                    let metadata = crate::provider::parse_model_metadata(
                        definition,
                        "import",
                        id,
                        model_id,
                        &mut meta_warnings,
                    );
                    if !metadata.is_empty() {
                        provider.model_metadata.insert(model_id.clone(), metadata);
                    }
                }
                // Round 312: per-model `headers` /
                // `body` carry over on import
                // (sanitized/usable only; import has
                // no warning surface).
                let mut request = crate::provider::ModelRequestConfig::default();
                if let Some(headers) = definition.get("headers").and_then(Value::as_object) {
                    for (name, value) in headers {
                        if let Some(value) = value.as_str() {
                            if header_problem(name, value).is_none() && request.headers.len() < 32 {
                                request.headers.insert(name.clone(), value.to_string());
                            }
                        }
                    }
                }
                if let Some(body) = definition.get("body").and_then(Value::as_object) {
                    let map: BTreeMap<String, Value> = body
                        .iter()
                        .map(|(key, value)| (key.clone(), value.clone()))
                        .collect();
                    request.body = crate::provider::sanitize_provider_body(&map).0;
                }
                if !request.is_empty() {
                    provider.model_request.insert(model_id.clone(), request);
                }
                // Round 314: `modelID` carries over on
                // import (usable, different pair only;
                // import has no warning surface, live
                // trusted layers warn by name).
                // Experiential Labs never remaps.
                if id != crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                    if let Some(wire) = definition
                        .get("modelID")
                        .and_then(Value::as_str)
                        .map(str::trim)
                    {
                        if crate::provider::usable_model_id(model_id)
                            && crate::provider::usable_model_id(wire)
                            && wire != model_id
                        {
                            provider
                                .model_wire_ids
                                .insert(model_id.clone(), wire.to_string());
                        }
                    }
                }
            }
        }
        Some(Value::Array(models)) => {
            for model in models {
                let Some(model_id) = model.as_str().map(str::to_string).or_else(|| {
                    model
                        .get("id")
                        .or_else(|| model.get("modelID"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                }) else {
                    continue;
                };
                if model_disabled(model) {
                    provider.disabled_models.push(model_id);
                } else {
                    // Round 314: an array entry naming
                    // both `id` (selectable) and
                    // `modelID` (wire) carries the alias.
                    if id != crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        if let Some(wire) =
                            model.get("modelID").and_then(Value::as_str).map(str::trim)
                        {
                            if crate::provider::usable_model_id(&model_id)
                                && crate::provider::usable_model_id(wire)
                                && wire != model_id
                            {
                                provider
                                    .model_wire_ids
                                    .insert(model_id.clone(), wire.to_string());
                            }
                        }
                    }
                    if id != crate::provider::EXPERIENTIAL_LABS_PRESET_ID {
                        let mut meta_warnings = Vec::new();
                        let metadata = crate::provider::parse_model_metadata(
                            model,
                            "import",
                            id,
                            &model_id,
                            &mut meta_warnings,
                        );
                        if !metadata.is_empty() {
                            provider.model_metadata.insert(model_id.clone(), metadata);
                        }
                    }
                    provider.models.push(model_id);
                }
            }
            provider.disabled_models.sort();
            provider.disabled_models.dedup();
        }
        _ => {}
    }
    provider
}

fn parse_mcp_server(value: &Value) -> McpServerConfig {
    let mut server = McpServerConfig {
        enabled: true,
        ..Default::default()
    };
    let Some(obj) = value.as_object() else {
        return server;
    };
    server.url = str_field(obj, &["url"]);
    server.auth = str_field(obj, &["auth"]);
    // Round 261: `oauth: false` carries as the
    // no-sign-in switch (clearing an OAuth
    // declaration), an oauth object as before.
    match obj.get("oauth") {
        Some(Value::Bool(false)) => {
            server.oauth_disabled = true;
            if server.auth.as_deref() == Some("oauth") {
                server.auth = None;
            }
        }
        Some(oauth @ Value::Object(_)) => {
            if server.auth.is_none() {
                server.auth = Some("oauth".into());
            }
            server.oauth = Some(parse_oauth_config(oauth));
        }
        _ => {}
    }
    if let Some(enabled) = obj.get("enabled").and_then(Value::as_bool) {
        server.enabled = enabled;
    }
    // Round 261: v2 `disabled`, local `cwd` +
    // `environment`/`env`, and
    // `protocol`/`codemode`/`pool` carry over
    // (usable shapes only, like the timeout
    // rule — import is the explicit trust act;
    // env values may be secrets and land in
    // user config exactly as headers do).
    if let Some(disabled) = obj.get("disabled").and_then(Value::as_bool) {
        server.disabled = Some(disabled);
    }
    server.cwd = str_field(obj, &["cwd"]);
    for key in ["environment", "env"] {
        if let Some(env) = obj.get(key).and_then(Value::as_object) {
            for (name, value) in env {
                if let Some(value) = value.as_str() {
                    server.env.insert(name.clone(), value.to_string());
                }
            }
        }
    }
    if let Some(protocol) = obj.get("protocol").and_then(Value::as_str) {
        if matches!(protocol.trim(), "auto" | "legacy" | "2026-07-28") {
            server.protocol = Some(protocol.trim().to_string());
        }
    }
    server.codemode = obj.get("codemode").and_then(Value::as_bool);
    server.pool = obj.get("pool").and_then(Value::as_bool);
    // Round 227: headers + timeout carry over
    // (import is the explicit trust act; header
    // values may be secrets and land in user
    // config exactly as a provider key would —
    // listings show names only). A non-integer or
    // out-of-range timeout is dropped, not
    // clamped; merged/live discovery warns instead
    // because there the file stays authoritative.
    if let Some(headers) = obj.get("headers").and_then(Value::as_object) {
        for (name, value) in headers {
            if let Some(value) = value.as_str() {
                if mcp_header_problem(name, value).is_none() {
                    server.headers.insert(name.clone(), value.to_string());
                }
            }
        }
    }
    // Round 260: a scalar timeout keeps the
    // round-227 rule (in-range only, dropped
    // otherwise); a `timeout` object carries its
    // usable purpose fields only.
    match obj.get("timeout") {
        Some(value @ Value::Object(_)) => {
            let mut warnings = Vec::new();
            let parsed = crate::mcp::parse_mcp_timeout_object(value, "timeout", &mut warnings);
            if !parsed.is_empty() {
                let mut out = serde_json::Map::new();
                for (key, ms) in [
                    ("startup", parsed.startup_ms),
                    ("catalog", parsed.catalog_ms),
                    ("execution", parsed.execution_ms),
                ] {
                    if let Some(ms) = ms {
                        out.insert(key.to_string(), Value::from(ms));
                    }
                }
                server.timeout = Some(Value::Object(out));
            }
        }
        Some(value) => {
            server.timeout_ms = value
                .as_u64()
                .filter(|timeout| mcp_timeout_problem(*timeout).is_none());
        }
        None => {
            server.timeout_ms = obj
                .get("timeout_ms")
                .and_then(Value::as_u64)
                .filter(|timeout| mcp_timeout_problem(*timeout).is_none());
        }
    }
    // Command: OpenCode local form is an array ["npx", "-y", ...];
    // Claude/ours is a string plus separate "args".
    match obj.get("command") {
        Some(Value::Array(parts)) => {
            let parts: Vec<String> = parts
                .iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect();
            if let Some((first, rest)) = parts.split_first() {
                server.command = Some(first.clone());
                server.args = rest.to_vec();
            }
        }
        Some(Value::String(cmd)) => server.command = Some(cmd.clone()),
        _ => {}
    }
    if server.args.is_empty() {
        if let Some(args) = obj.get("args").and_then(Value::as_array) {
            server.args = args
                .iter()
                .filter_map(|a| a.as_str().map(str::to_string))
                .collect();
        }
    }
    // Transport: normalize OpenCode's remote/local to our names;
    // infer from url/command when absent.
    server.transport = Some(match str_field(obj, &["type", "transport"]).as_deref() {
        Some("remote") | Some("http") | Some("streamable-http") => "streamable-http".into(),
        Some("sse") => "sse".into(),
        Some("local") | Some("stdio") => "stdio".into(),
        Some(other) => other.to_string(),
        None if server.url.is_some() => "streamable-http".into(),
        None => "stdio".into(),
    });
    server
}

/// Parse an `oauth` object (ours or OpenCode's
/// `{"clientId", "clientSecret", "scope"}` shape)
/// for **import**. Round 262 carries the v2
/// sign-in fields (`callback_port`,
/// `redirect_uri`, `auth_server_metadata_url`,
/// usable shapes only). A literal secret
/// (`clientSecret`/`client_secret`, tokens, …) is
/// deliberately **not copied** into our config —
/// importing must not move a plaintext secret
/// into another file; only an exact
/// `{env:NAME}` reference carries, as
/// `client_secret_env`. The declared layer itself
/// (trusted OpenCode config / `mcp.json`) is
/// still honoured in memory at sign-in time.
fn parse_oauth_config(value: &Value) -> McpOAuthConfig {
    let mut oauth = McpOAuthConfig::default();
    let Some(obj) = value.as_object() else {
        return oauth;
    };
    oauth.client_id = str_field(obj, &["client_id", "clientId"]);
    oauth.issuer = str_field(obj, &["issuer", "authorization_server"]);
    oauth.resource = str_field(obj, &["resource"]);
    oauth.callback_port = obj
        .get("callback_port")
        .and_then(Value::as_u64)
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port != 0);
    oauth.redirect_uri = str_field(obj, &["redirect_uri"]);
    oauth.auth_server_metadata_url = str_field(obj, &["auth_server_metadata_url"]);
    oauth.client_secret_env = str_field(obj, &["client_secret_env"]).or_else(|| {
        str_field(obj, &["client_secret", "clientSecret"])
            .and_then(|secret| parse_env_ref(secret.trim()))
    });
    match obj.get("scopes") {
        Some(Value::Array(scopes)) => {
            oauth.scopes = scopes
                .iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect();
        }
        _ => {
            if let Some(scope) = str_field(obj, &["scope"]) {
                oauth.scopes = scope.split_whitespace().map(str::to_string).collect();
            }
        }
    }
    oauth
}

fn str_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| obj.get(*k).and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPENCODE_FIXTURE: &str = r#"{
        "$schema": "https://opencode.ai/config.json",
        "model": "inferway/qwen3-coder-uncensored",
        "small_model": "inferway/qwen3-small",
        "default_agent": "Reviewer",
        "theme": "opencode",
        "provider": {
            "inferway": {
                "npm": "@ai-sdk/openai-compatible",
                "name": "Inferway",
                "options": {
                    "baseURL": "https://api.inferway.example/v1",
                    "apiKey": "{env:INFERWAY_API_KEY}",
                    "headers": {"X-Team": "blue", "X-Token": "{env:TEAM_TOKEN}"}
                },
                "models": {
                    "qwen3-coder-uncensored": {"name": "Qwen3 Coder Uncensored"},
                    "qwen3-small": {"name": "Qwen3 Small"}
                }
            },
            "openai": {
                "options": {"apiKey": "sk-test-not-real"}
            }
        },
        "mcp": {
            "google-drive": {
                "type": "remote",
                "url": "https://drivemcp.googleapis.com/mcp/v1",
                "oauth": {},
                "enabled": true
            },
            "filesystem": {
                "type": "local",
                "command": ["npx", "-y", "@modelcontextprotocol/server-filesystem", "."],
                "enabled": false
            }
        },
        "permission": {"bash": "ask"},
        "instructions": ["CONTRIBUTING.md", "docs/guidelines/*.md"]
    }"#;

    #[test]
    fn small_model_set_get_inspect_and_refusals() {
        // Round 224: small_model is a known, settable,
        // gettable key; a malformed value refuses
        // without being echoed, and inspection warns
        // (value withheld) instead of naming it unknown.
        let dir = std::env::temp_dir().join(format!("boc-cfg-small-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        let edit = edit_config(
            &dir,
            "set",
            "small_model",
            Some("inferway/qwen/small"),
            false,
            &no_env,
        )
        .unwrap();
        assert!(edit.written);
        let got = get_config_value(&dir, "small_model", &no_env).unwrap();
        assert_eq!(got.value, serde_json::json!("inferway/qwen/small"));
        assert_eq!(got.source, "config");
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().small_model.as_deref(),
            Some("inferway/qwen/small")
        );

        let err = edit_config(
            &dir,
            "set",
            "small_model",
            Some("sk-secret-looking"),
            false,
            &no_env,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("<provider>/<model>"), "{err}");
        assert!(!err.contains("sk-secret"), "{err}");

        std::fs::write(dir.join("config.json"), r#"{"small_model":"bogus"}"#).unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("small_model is not in")),
            "{:?}",
            report.warnings
        );
        assert!(!report.warnings.join(" ").contains("bogus"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn default_agent_set_get_inspect_import_and_refusals() {
        // Round 229: default_agent is known,
        // settable (stored lowercase) and gettable;
        // a malformed value refuses unrepeated and
        // inspection warns without echoing it.
        let dir = std::env::temp_dir().join(format!("boc-cfg-agent-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        let edit = edit_config(
            &dir,
            "set",
            "default_agent",
            Some("Reviewer"),
            false,
            &no_env,
        )
        .unwrap();
        assert!(edit.written);
        let got = get_config_value(&dir, "default_agent", &no_env).unwrap();
        assert_eq!(got.value, serde_json::json!("reviewer"));
        assert_eq!(got.source, "config");
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().default_agent.as_deref(),
            Some("reviewer")
        );
        let err = edit_config(
            &dir,
            "set",
            "default_agent",
            Some("bad name secret"),
            false,
            &no_env,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("agent ID"), "{err}");
        assert!(!err.contains("secret"), "{err}");
        // Round 300: a nested slash ID is settable
        // (stored lowercase).
        let edit = edit_config(
            &dir,
            "set",
            "default_agent",
            Some("Team/Reviewer"),
            false,
            &no_env,
        )
        .unwrap();
        assert!(edit.written);
        let got = get_config_value(&dir, "default_agent", &no_env).unwrap();
        assert_eq!(got.value, serde_json::json!("team/reviewer"));
        std::fs::write(dir.join("config.json"), r#"{"default_agent":"bad name"}"#).unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("default_agent is not a usable")),
            "{:?}",
            report.warnings
        );
        assert!(!report.warnings.join(" ").contains("bad name"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn instructions_known_get_inspect_redacts_urls_and_refuses_wholesale_edit() {
        // Round 232: `instructions` is a known key;
        // get/inspect show entries with URL entries
        // redacted (never fetched); wholesale
        // set/unset refuses like other structured
        // keys.
        let dir = std::env::temp_dir().join(format!("boc-cfg-instr-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"instructions":["CONTRIBUTING.md","https://user:pw@example.com/rules.md?token=sekrit",42]}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let shown = report.config.unwrap().instructions.unwrap();
        let shown = shown.to_string();
        assert!(shown.contains("CONTRIBUTING.md"), "{shown}");
        assert!(!shown.contains("sekrit"), "{shown}");
        assert!(!shown.contains("pw"), "{shown}");
        assert!(
            report.warnings.iter().any(|w| w.contains("not fetched")),
            "{:?}",
            report.warnings
        );
        let got = get_config_value(&dir, "instructions", &no_env).unwrap();
        assert!(!got.value.to_string().contains("sekrit"));
        for action in ["set", "unset"] {
            let err = edit_config(
                &dir,
                action,
                "instructions",
                Some("[\"x.md\"]"),
                false,
                &no_env,
            )
            .unwrap_err()
            .to_string();
            assert!(err.contains("instructions"), "{err}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn skills_known_get_inspect_redacts_urls_imports_and_refuses_wholesale_edit() {
        // Round 265: `skills` is a known key;
        // get/inspect show entries with URL entries
        // redacted (HTTP catalogs never fetched),
        // both spellings; import carries either raw;
        // wholesale set/unset refuses.
        let dir = std::env::temp_dir().join(format!("boc-cfg-skills-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"skills":["./team-skills","https://user:pw@example.com/skills/?token=<redacted>",42]}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let shown = report.config.unwrap().skills.unwrap().to_string();
        assert!(shown.contains("./team-skills"), "{shown}");
        assert!(!shown.contains("sekrit"), "{shown}");
        assert!(!shown.contains("pw"), "{shown}");
        assert!(
            report.warnings.iter().any(|w| w.contains("not fetched")),
            "{:?}",
            report.warnings
        );
        let got = get_config_value(&dir, "skills", &no_env).unwrap();
        assert!(got.set);
        assert!(!got.value.to_string().contains("sekrit"));
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "skills", Some("[\"./x\"]"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("skills"), "{err}");
        }
        // V1 object form: paths/urls shown, other
        // keys by name only.
        std::fs::write(
            dir.join("config.json"),
            r#"{"skills":{"paths":["~/shared"],"urls":["https://example.com/skills/"],"bogus":"sekrit"}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        let shown = report.config.unwrap().skills.unwrap().to_string();
        assert!(shown.contains("~/shared"), "{shown}");
        assert!(shown.contains("bogus"), "{shown}");
        assert!(!shown.contains("sekrit"), "{shown}");
        let imported = import_opencode_str(r#"{"skills":["./team-skills"]}"#).unwrap();
        assert_eq!(imported.skills, Some(serde_json::json!(["./team-skills"])));
        let imported =
            import_opencode_str(r#"{"skills":{"paths":["~/shared"],"urls":[]}}"#).unwrap();
        assert_eq!(
            imported.skills,
            Some(serde_json::json!({"paths": ["~/shared"], "urls": []}))
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn compaction_known_get_inspect_import_and_refuses_wholesale_edit() {
        // Round 233: `compaction` is a known key;
        // get/inspect show usable fields plus other
        // key names only (unknown values never
        // shown); import carries the object raw;
        // wholesale set/unset refuses.
        let dir = std::env::temp_dir().join(format!("boc-cfg-compact-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"compaction":{"auto":false,"prune":true,"reserved":20000,"buffer":"12.5%","keep":{"tokens":15000,"bogus":"sekrit"},"preserve_recent_tokens":9000,"tail_turns":3,"background":"sekrit"}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let warnings = report.warnings.join(" ");
        assert!(warnings.contains("buffer wins"), "{warnings}");
        assert!(warnings.contains("keep.tokens wins"), "{warnings}");
        let shown = report.config.unwrap().compaction.unwrap().to_string();
        assert!(shown.contains("\"auto\":false"), "{shown}");
        assert!(shown.contains("\"buffer\":\"12.5%\""), "{shown}");
        assert!(shown.contains("\"tokens\":15000"), "{shown}");
        assert!(shown.contains("\"tail_turns\":3"), "{shown}");
        assert!(shown.contains("background"), "{shown}");
        assert!(shown.contains("keep.bogus"), "{shown}");
        assert!(!shown.contains("sekrit"), "{shown}");
        let got = get_config_value(&dir, "compaction", &no_env).unwrap();
        assert!(got.set);
        assert!(!got.value.to_string().contains("sekrit"));
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "compaction", Some("{}"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("compaction"), "{err}");
        }
        let imported =
            import_opencode_str(r#"{"compaction":{"auto":false,"reserved":4000}}"#).unwrap();
        assert_eq!(
            imported.compaction,
            Some(serde_json::json!({"auto": false, "reserved": 4000}))
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tool_output_known_get_inspect_import_and_refuses_wholesale_edit() {
        // Round 235: `tool_output` is a known
        // key; get/inspect show usable fields
        // plus other key names only; import
        // carries the object raw; wholesale
        // set/unset refuses.
        let dir = std::env::temp_dir().join(format!("boc-cfg-toolout-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"tool_output":{"max_lines":4000,"max_bytes":102400,"bogus":"sekrit"}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let shown = report.config.unwrap().tool_output.unwrap().to_string();
        assert!(shown.contains("\"max_lines\":4000"), "{shown}");
        assert!(shown.contains("bogus"), "{shown}");
        assert!(!shown.contains("sekrit"), "{shown}");
        let got = get_config_value(&dir, "tool_output", &no_env).unwrap();
        assert!(got.set);
        assert!(!got.value.to_string().contains("sekrit"));
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "tool_output", Some("{}"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("tool_output"), "{err}");
        }
        let imported = import_opencode_str(r#"{"tool_output":{"max_lines":500}}"#).unwrap();
        assert_eq!(
            imported.tool_output,
            Some(serde_json::json!({"max_lines": 500}))
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn snapshots_known_get_inspect_set_import() {
        // Round 234: both spellings are known
        // keys; get/inspect show booleans and
        // redact unusable values to "invalid";
        // set stores true AND false explicitly
        // (absent = on, so false is meaningful
        // and true overrides a trusted false);
        // import carries both spellings raw.
        let dir = std::env::temp_dir().join(format!("boc-cfg-snap-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"snapshots":false,"snapshot":"sekrit"}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let shown = report.config.unwrap();
        assert_eq!(shown.snapshots, Some(serde_json::json!(false)));
        assert_eq!(shown.snapshot, Some(serde_json::json!("invalid")));
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("snapshot is not a boolean")),
            "{:?}",
            report.warnings
        );
        let got = get_config_value(&dir, "snapshots", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(got.value, serde_json::json!(false));
        let edit = edit_config(&dir, "set", "snapshots", Some("true"), false, &no_env).unwrap();
        assert!(edit.written);
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(raw["snapshots"], serde_json::json!(true));
        let err = edit_config(&dir, "set", "snapshot", Some("sekrit"), false, &no_env)
            .unwrap_err()
            .to_string();
        assert!(!err.contains("sekrit"), "{err}");
        let imported = import_opencode_str(r#"{"snapshots":false,"snapshot":true}"#).unwrap();
        assert_eq!(imported.snapshots, Some(serde_json::json!(false)));
        assert_eq!(imported.snapshot, Some(serde_json::json!(true)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn subagent_depth_known_get_inspect_import_and_set() {
        // Round 290: `subagent_depth` is a known
        // scalar key; get/inspect show a usable
        // whole number and redact an unusable
        // value (never echoed), set stores a
        // JSON number and refuses junk un-echoed,
        // unset removes it, import carries it raw.
        let dir = std::env::temp_dir().join(format!("boc-cfg-depth-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(dir.join("config.json"), r#"{"subagent_depth":0}"#).unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().subagent_depth,
            Some(serde_json::json!(0))
        );
        let got = get_config_value(&dir, "subagent_depth", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(got.value, serde_json::json!(0));

        std::fs::write(
            dir.join("config.json"),
            r#"{"subagent_depth":"{env:SEKRET}"}"#,
        )
        .unwrap();
        let got = get_config_value(&dir, "subagent_depth", &no_env).unwrap();
        assert_eq!(got.value, serde_json::json!("invalid"));
        let edit = edit_config(&dir, "set", "subagent_depth", Some("2"), false, &no_env).unwrap();
        assert!(edit.written);
        assert_eq!(edit.previous_value, Some(serde_json::json!("invalid")));
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(raw["subagent_depth"], serde_json::json!(2));
        let err = edit_config(
            &dir,
            "set",
            "subagent_depth",
            Some("sekrit"),
            false,
            &no_env,
        )
        .unwrap_err()
        .to_string();
        assert!(!err.contains("sekrit"), "{err}");
        let err = edit_config(&dir, "set", "subagent_depth", Some("99"), false, &no_env)
            .unwrap_err()
            .to_string();
        assert!(!err.contains("99"), "{err}");
        let edit = edit_config(&dir, "unset", "subagent_depth", None, false, &no_env).unwrap();
        assert!(edit.written);
        let imported = import_opencode_str(r#"{"subagent_depth":0}"#).unwrap();
        assert_eq!(imported.subagent_depth, Some(serde_json::json!(0)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn attachment_known_get_inspect_import_and_set_refuses() {
        // Round 291: `attachment` is a known key;
        // get/inspect show usable image fields plus
        // other key names, redact unusable values,
        // wholesale set/unset refuses as structured
        // config, import carries the object raw.
        let dir = std::env::temp_dir().join(format!("boc-cfg-attach-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"attachment":{"image":{"max_width":800,"auto_resize":false,"bogus":"sekrit"},"video":{"x":1}}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().attachment,
            Some(serde_json::json!({
                "image": {"auto_resize": false, "max_width": 800},
                "other_keys": ["video", "image.bogus"]
            }))
        );
        assert!(
            !report.warnings.join(" ").contains("sekrit"),
            "{:?}",
            report.warnings
        );
        let got = get_config_value(&dir, "attachment", &no_env).unwrap();
        assert!(got.set);
        let err = edit_config(&dir, "set", "attachment", Some("{}"), false, &no_env)
            .unwrap_err()
            .to_string();
        assert!(err.contains("structured config"), "{err}");
        let imported =
            import_opencode_str(r#"{"attachment":{"image":{"max_height":600}}}"#).unwrap();
        assert_eq!(
            imported.attachment,
            Some(serde_json::json!({"image": {"max_height": 600}}))
        );
        let imported = import_opencode_str(r#"{"attachment":"sekrit"}"#).unwrap();
        assert_eq!(imported.attachment, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn media_known_get_inspect_import_and_set_refuses() {
        // Round 292: native V2 `media` mirrors
        // `attachment` in user config — known key,
        // redacted get/inspect, structured set
        // refusal, raw import (object only).
        let dir = std::env::temp_dir().join(format!("boc-cfg-media-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"media":{"image":{"max_width":800,"bogus":"sekrit"}}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().media,
            Some(serde_json::json!({
                "image": {"max_width": 800},
                "other_keys": ["image.bogus"]
            }))
        );
        assert!(
            !report.warnings.join(" ").contains("sekrit"),
            "{:?}",
            report.warnings
        );
        let got = get_config_value(&dir, "media", &no_env).unwrap();
        assert!(got.set);
        let err = edit_config(&dir, "set", "media", Some("{}"), false, &no_env)
            .unwrap_err()
            .to_string();
        assert!(err.contains("structured config"), "{err}");
        let imported = import_opencode_str(r#"{"media":{"image":{"max_height":600}}}"#).unwrap();
        assert_eq!(
            imported.media,
            Some(serde_json::json!({"image": {"max_height": 600}}))
        );
        let imported = import_opencode_str(r#"{"media":"sekrit"}"#).unwrap();
        assert_eq!(imported.media, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn worktree_known_get_inspect_import_and_set_refuses() {
        // Round 289: `worktree` is a known key;
        // get/inspect show a usable directory plus
        // other key names, redact an unusable
        // directory (never echoed), wholesale
        // set/unset refuses as structured config,
        // and import carries the object raw (a
        // non-object does not carry).
        let dir = std::env::temp_dir().join(format!("boc-cfg-worktree-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"worktree":{"directory":"~/trees","strategy":"sekrit"}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().worktree,
            Some(serde_json::json!({
                "directory": "~/trees",
                "other_keys": ["strategy"]
            }))
        );
        assert!(
            !report.warnings.join(" ").contains("sekrit"),
            "{:?}",
            report.warnings
        );
        let got = get_config_value(&dir, "worktree", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(got.value["directory"], serde_json::json!("~/trees"));

        std::fs::write(
            dir.join("config.json"),
            r#"{"worktree":{"directory":"{env:SEKRET}"}}"#,
        )
        .unwrap();
        let got = get_config_value(&dir, "worktree", &no_env).unwrap();
        assert_eq!(got.value, serde_json::json!("invalid"));
        let err = edit_config(&dir, "set", "worktree", Some("~/x"), false, &no_env)
            .unwrap_err()
            .to_string();
        assert!(err.contains("structured config"), "{err}");
        let err = edit_config(&dir, "unset", "worktree", None, false, &no_env)
            .unwrap_err()
            .to_string();
        assert!(err.contains("structured config"), "{err}");

        let imported = import_opencode_str(r#"{"worktree":{"directory":"../worktrees"}}"#).unwrap();
        assert_eq!(
            imported.worktree,
            Some(serde_json::json!({"directory": "../worktrees"}))
        );
        let imported = import_opencode_str(r#"{"worktree":"../worktrees"}"#).unwrap();
        assert_eq!(imported.worktree, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn shell_known_get_inspect_set_import() {
        // Round 236: `shell` is a known key;
        // get/inspect show a usable shell and
        // redact an unusable value to "invalid";
        // set validates (refused values are not
        // echoed, and an unusable previous value
        // is not echoed either); import carries
        // it raw.
        let dir = std::env::temp_dir().join(format!("boc-cfg-shell-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(dir.join("config.json"), r#"{"shell":"sekrit-shell-value"}"#).unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().shell,
            Some(serde_json::json!("invalid"))
        );
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("not a shell this build knows")),
            "{:?}",
            report.warnings
        );
        let got = get_config_value(&dir, "shell", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(got.value, serde_json::json!("invalid"));
        let edit = edit_config(&dir, "set", "shell", Some("pwsh"), false, &no_env).unwrap();
        assert!(edit.written);
        assert_eq!(edit.previous_value, Some(serde_json::json!("invalid")));
        assert_eq!(edit.new_value, Some(serde_json::json!("pwsh")));
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(raw["shell"], serde_json::json!("pwsh"));
        let err = edit_config(&dir, "set", "shell", Some("./sekrit"), false, &no_env)
            .unwrap_err()
            .to_string();
        assert!(!err.contains("sekrit"), "{err}");
        let imported = import_opencode_str(r#"{"shell":"/bin/zsh"}"#).unwrap();
        assert_eq!(imported.shell, Some(serde_json::json!("/bin/zsh")));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tools_known_get_inspect_import_and_complex_refusal() {
        // Round 237: `tools` is a known key;
        // get/inspect show usable normalized
        // entries (bad entries warn and drop);
        // wholesale set/unset refuses (structured
        // key); import carries the object raw.
        let dir = std::env::temp_dir().join(format!("boc-cfg-tools-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"tools":{"write":false,"bash":"sekrit-value","mcp__github__*":false}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().tools,
            Some(serde_json::json!({"mcp__github__*": false, "write_file": false}))
        );
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("expected true or false")),
            "{:?}",
            report.warnings
        );
        assert!(
            !report.warnings.join(" ").contains("sekrit"),
            "{:?}",
            report.warnings
        );
        let got = get_config_value(&dir, "tools", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(
            got.value,
            serde_json::json!({"mcp__github__*": false, "write_file": false})
        );
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "tools", Some("{}"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured config"), "{err}");
        }
        let imported = import_opencode_str(r#"{"tools":{"bash":false}}"#).unwrap();
        assert_eq!(imported.tools, Some(serde_json::json!({"bash": false})));
        let imported = import_opencode_str(r#"{"tools":false}"#).unwrap();
        assert_eq!(imported.tools, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn lsp_known_get_inspect_import_and_complex_refusal() {
        // Round 279/281: `lsp` is a known key;
        // get/inspect show the redacted per-server
        // summary (command args/env values/init
        // options never enter the report);
        // wholesale set/unset refuses; import
        // carries boolean/object raw.
        let dir = std::env::temp_dir().join(format!("boc-cfg-lsp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"lsp":{"rust":{"command":["my-ra","sekrit-arg"],"env":{"RA_TOKEN":"sekrit-env"},"initialization":{"token":"sekrit-init"}},"typescript":{"disabled":true},"pyright":{"command":["pyright-langserver","sekrit-arg"],"extensions":[".py"]}}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let shown = report.config.unwrap().lsp.unwrap();
        let text = shown.to_string();
        assert!(text.contains("RA_TOKEN"), "{text}");
        assert!(!text.contains("sekrit"), "{text}");
        assert!(!text.contains("my-ra"), "{text}");
        // Round 283: pyright is a catalog
        // built-in, so its entry shows
        // custom:false/usable with extensions,
        // command still presence-only.
        assert!(text.contains("\"custom\":false"), "{text}");
        assert!(text.contains("\"py\""), "{text}");
        assert!(!text.contains("pyright-langserver"), "{text}");
        assert!(!report.warnings.join(" ").contains("sekrit"));
        let got = get_config_value(&dir, "lsp", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(got.value, shown);
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "lsp", Some("false"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured config"), "{err}");
        }
        let imported = import_opencode_str(r#"{"lsp":false}"#).unwrap();
        assert_eq!(imported.lsp, Some(serde_json::json!(false)));
        let imported = import_opencode_str(r#"{"lsp":{"rust":{"disabled":true}}}"#).unwrap();
        assert_eq!(
            imported.lsp,
            Some(serde_json::json!({"rust": {"disabled": true}}))
        );
        let imported = import_opencode_str(r#"{"lsp":"sekrit"}"#).unwrap();
        assert_eq!(imported.lsp, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn websearch_known_get_inspect_import_and_complex_refusal() {
        // Round 342: `websearch` is a known key;
        // get/inspect show the label only (an
        // apiKey field warns by name, never
        // echoed); wholesale set/unset refuses;
        // import carries boolean/object raw.
        let dir = std::env::temp_dir().join(format!("boc-cfg-websearch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"websearch":{"provider":"exa","apiKey":"sekrit"}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().websearch,
            Some(serde_json::json!("provider exa"))
        );
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("websearch.apiKey is not applied")));
        assert!(!report.warnings.join(" ").contains("sekrit"));
        let got = get_config_value(&dir, "websearch", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(got.value, serde_json::json!("provider exa"));
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "websearch", Some("{}"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured config"), "{err}");
        }
        let imported = import_opencode_str(r#"{"websearch":{"provider":"tavily"}}"#).unwrap();
        assert_eq!(
            imported.websearch,
            Some(serde_json::json!({"provider": "tavily"}))
        );
        let imported = import_opencode_str(r#"{"websearch":false}"#).unwrap();
        assert_eq!(imported.websearch, Some(serde_json::json!(false)));
        let imported = import_opencode_str(r#"{"websearch":"exa"}"#).unwrap();
        assert_eq!(imported.websearch, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn watcher_known_get_inspect_import_and_complex_refusal() {
        // Round 238: `watcher` is a known key;
        // get/inspect show usable patterns (bad
        // entries warn and drop, never echoed);
        // wholesale set/unset refuses (structured
        // key); import carries the object raw.
        let dir = std::env::temp_dir().join(format!("boc-cfg-watcher-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"watcher":{"ignore":["dist/**","/abs/sekrit","*.log"],"poll":true}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert_eq!(
            report.config.unwrap().watcher,
            Some(serde_json::json!({"ignore": ["dist/**", "*.log"], "other_keys": ["poll"]}))
        );
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("watcher.poll is not applied")),
            "{:?}",
            report.warnings
        );
        assert!(!report.warnings.join(" ").contains("sekrit"));
        let got = get_config_value(&dir, "watcher", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(
            got.value,
            serde_json::json!({"ignore": ["dist/**", "*.log"], "other_keys": ["poll"]})
        );
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "watcher", Some("{}"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured config"), "{err}");
        }
        let imported = import_opencode_str(r#"{"watcher":{"ignore":["dist/**"]}}"#).unwrap();
        assert_eq!(
            imported.watcher,
            Some(serde_json::json!({"ignore": ["dist/**"]}))
        );
        let imported = import_opencode_str(r#"{"watcher":false}"#).unwrap();
        assert_eq!(imported.watcher, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn mcp_timeout_known_get_inspect_import_and_complex_refusal() {
        // Round 260: `mcp_timeout` is a known key;
        // get/inspect show usable purpose fields
        // (bad fields warn and drop, never echoed);
        // wholesale set/unset refuses; import
        // carries mcp.timeout + per-server timeout
        // object; a user config with a per-server
        // timeout object loads (it used to fail
        // the whole file through the scalar alias).
        let dir = std::env::temp_dir().join(format!("boc-cfg-mcptimeout-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"mcp_timeout":{"startup":45000,"catalog":"sekrit"},
                "mcp":{"docs":{"type":"streamable-http",
                  "url":"https://mcp.example/docs",
                  "timeout":{"execution":5000}}}}"#,
        )
        .unwrap();
        let loaded = AppConfig::load(&dir).unwrap();
        assert_eq!(
            loaded.mcp["docs"].timeout_overrides().execution_ms,
            Some(5000)
        );
        assert_eq!(loaded.mcp_timeouts_in_force().startup_ms, Some(45000));
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let effective = report.config.unwrap();
        assert_eq!(
            effective.mcp_timeout,
            Some(serde_json::json!({"startup": 45000}))
        );
        assert_eq!(effective.mcp[0].timeouts.execution_ms, Some(5000));
        assert!(!report.warnings.join(" ").contains("sekrit"));
        let got = get_config_value(&dir, "mcp_timeout", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(got.value, serde_json::json!({"startup": 45000}));
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "mcp_timeout", Some("{}"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured config"), "{err}");
        }
        let imported = import_opencode_str(
            r#"{"mcp":{"timeout":{"startup":45000},
                        "servers":{"docs":{"type":"remote",
                          "url":"https://mcp.example/docs",
                          "timeout":{"catalog":30000,"bogus":1}}}}}"#,
        )
        .unwrap();
        assert_eq!(
            imported.mcp_timeout,
            Some(serde_json::json!({"startup": 45000}))
        );
        assert_eq!(
            imported.mcp["docs"].timeout_overrides().catalog_ms,
            Some(30000)
        );
        assert!(!imported.mcp.contains_key("timeout"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn env_refs_and_header_validation() {
        // Round 226: whole-value and embedded
        // `{env:…}` substitution; `{file:…}` never
        // reads; errors name the variable, never a
        // value.
        let env = |name: &str| (name == "TEAM_TOKEN").then(|| "tok-secret".to_string());
        assert_eq!(
            parse_env_ref("{env:TEAM_TOKEN}").as_deref(),
            Some("TEAM_TOKEN")
        );
        assert_eq!(parse_env_ref("Bearer {env:TEAM_TOKEN}"), None);
        assert_eq!(parse_env_ref("{env:bad-name}"), None);
        assert_eq!(
            substitute_env_refs("Bearer {env:TEAM_TOKEN}", &env).unwrap(),
            "Bearer tok-secret"
        );
        assert_eq!(
            substitute_env_refs("plain {brace}", &env).unwrap(),
            "plain {brace}"
        );
        let err = substitute_env_refs("{env:MISSING}", &env).unwrap_err();
        assert!(err.contains("MISSING"), "{err}");
        let err = substitute_env_refs("{file:/etc/passwd}", &env).unwrap_err();
        assert!(err.contains("{file:...}"), "{err}");
        assert!(!err.contains("/etc/passwd"), "{err}");
        assert!(header_problem("X-Team", "blue").is_none());
        assert!(header_problem("Authorization", "Bearer x")
            .unwrap()
            .contains("reserved"));
        assert!(header_problem("Bad Name", "x").is_some());
        assert!(header_problem("X-Ok", "bad\nvalue").is_some());
    }

    #[test]
    fn import_and_inspect_model_metadata() {
        // Round 315: import carries name/limit/cost/
        // capabilities as native `model_metadata`
        // (known key, summary label), Experiential
        // metadata drops on import, and a hand-edited
        // unusable entry is an inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1"},
                "models":{"a1":{"name":"Acme One","limit":{"context":200000,"output":32000},
                  "cost":{"input":2,"output":10,"cache_read":0.2},
                  "capabilities":{"tools":false,"input":["text"]}}}},
              "experiential-labs":{"models":{"x":{"limit":{"context":1000}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        let metadata = &acme.model_metadata["a1"];
        assert_eq!(metadata.name.as_deref(), Some("Acme One"));
        assert_eq!(metadata.context_limit, Some(200000));
        assert_eq!(metadata.cache_read_price_per_million, Some(0.2));
        assert_eq!(metadata.tools_supported, Some(false));
        assert!(config
            .provider("experiential-labs")
            .unwrap()
            .model_metadata
            .is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "model_metadata"),
            "{unknown:?}"
        );
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(
            summary.model_metadata,
            ["a1 (Acme One); context 200000, output 32000; \
              cost in $2/M, out $10/M, cache-read $0.2/M; tools no, input text"]
        );
        // Hand-edited unusable metadata: inspection
        // error naming the model, label dropped.
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            model_metadata: [(
                "a1".to_string(),
                crate::provider::ModelMetadata {
                    context_limit: Some(0),
                    ..Default::default()
                },
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("model_metadata")),
            "{bad_errors:?}"
        );
        assert!(bad_effective.providers[0].model_metadata.is_empty());
    }

    #[test]
    fn import_and_inspect_compatibility() {
        // Round 317/318: import carries provider +
        // model `compatibility` (known native
        // key, summary labels), Experiential
        // compatibility drops on import, and a
        // hand-edited unusable field is an
        // inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1"},
                "compatibility":{"reasoningField":"provider_thinking",
                                 "requireReasoning":true,
                                 "maxTokensField":"max_completion_tokens",
                                 "cacheFormat":"anthropic"},
                "models":{"a1":{"compatibility":
                  {"reasoningField":"thinking_text",
                   "streamUsage":false}}}},
              "experiential-labs":{
                "compatibility":{"reasoningField":"thinking_text"},
                "models":{"x":{"compatibility":
                  {"reasoningField":"thinking_text"}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(
            acme.compatibility.reasoning_field.as_deref(),
            Some("provider_thinking")
        );
        assert_eq!(
            acme.model_metadata["a1"]
                .compatibility
                .reasoning_field
                .as_deref(),
            Some("thinking_text")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.compatibility.is_empty());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "compatibility"),
            "{unknown:?}"
        );
        // Native re-save round-trips the spellings.
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"reasoningField\""), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(
            summary.compatibility,
            "reasoningField provider_thinking, requireReasoning true, maxTokensField max_completion_tokens, cacheFormat anthropic"
        );
        assert_eq!(
            summary.model_metadata,
            ["a1 compatibility reasoningField thinking_text, streamUsage false"]
        );
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            compatibility: crate::provider::ProviderCompatibility {
                reasoning_field: Some("content".to_string()),
                max_tokens_field: None,
                ..Default::default()
            },
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("compatibility")),
            "{bad_errors:?}"
        );
        assert!(bad_effective.providers[0].compatibility.is_empty());
    }

    #[test]
    fn import_and_inspect_cache_ttl() {
        // Round 319: import carries provider +
        // model + variant cache ttl (known native
        // key, summary labels), Experiential drops
        // it, and a hand-edited unusable ttl is an
        // inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "cache":{"ttl":"1h"}},
                "models":{"a1":{
                  "settings":{"cache":{"ttl":"30m"}},
                  "variants":[{"id":"deep",
                    "settings":{"cache":{"ttl":"24h"}}}]}}},
              "experiential-labs":{
                "settings":{"cache":{"ttl":"24h"}},
                "models":{"x":{"settings":{"cache":{"ttl":"24h"}}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.cache_ttl.as_deref(), Some("1h"));
        assert_eq!(acme.model_metadata["a1"].cache_ttl.as_deref(), Some("30m"));
        assert_eq!(
            acme.model_variants["a1"][0].cache_ttl.as_deref(),
            Some("24h")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.cache_ttl.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(unknown.iter().all(|k| k.key != "cache_ttl"), "{unknown:?}");
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"cache_ttl\":\"1h\""), "{text}");
        assert!(text.contains("\"cache_ttl\":\"24h\""), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.cache_ttl, "1h");
        assert_eq!(summary.model_metadata, ["a1 cache ttl 30m"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            cache_ttl: Some("sekrit".to_string()),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("cache_ttl")),
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].cache_ttl.is_empty());
    }

    #[test]
    fn import_and_inspect_reasoning_effort() {
        // Round 320: import carries provider +
        // model settings.reasoningEffort (V2 wins
        // over v1 options, known native key,
        // summary labels), Experiential drops it,
        // and a hand-edited unusable level is an
        // inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"reasoningEffort":"low"},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "reasoningEffort":"medium"},
                "models":{"a1":{
                  "settings":{"reasoningEffort":"high"}},
                          "a2":{
                  "options":{"reasoningEffort":"low"}}}},
              "experiential-labs":{
                "settings":{"reasoningEffort":"low"},
                "models":{"x":{"settings":{"reasoningEffort":"low"}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.reasoning_effort.as_deref(), Some("medium"));
        assert_eq!(
            acme.model_metadata["a1"].reasoning_effort.as_deref(),
            Some("high")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.reasoning_effort.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "reasoning_effort"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"reasoning_effort\":\"medium\""), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.reasoning_effort, "medium");
        // Round 322: a2's v1 options level
        // imports into native model_metadata.
        assert_eq!(
            summary.model_metadata,
            ["a1 reasoningEffort high", "a2 reasoningEffort low"]
        );
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            reasoning_effort: Some("sekrit".to_string()),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("reasoning_effort")),
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].reasoning_effort.is_empty());
    }

    #[test]
    fn import_and_inspect_text_verbosity() {
        // Round 321: import carries provider +
        // model textVerbosity (V2 settings wins
        // over v1 options at both levels, known
        // native key, summary labels),
        // Experiential drops it, and a
        // hand-edited unusable level is an
        // inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"textVerbosity":"low"},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "textVerbosity":"high"},
                "models":{"a1":{
                  "options":{"textVerbosity":"high"},
                  "settings":{"textVerbosity":"low"}}}},
              "experiential-labs":{
                "settings":{"textVerbosity":"low"},
                "models":{"x":{"settings":{"textVerbosity":"low"}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.text_verbosity.as_deref(), Some("high"));
        assert_eq!(
            acme.model_metadata["a1"].text_verbosity.as_deref(),
            Some("low")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.text_verbosity.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "text_verbosity"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"text_verbosity\":\"high\""), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.text_verbosity, "high");
        assert_eq!(summary.model_metadata, ["a1 textVerbosity low"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            text_verbosity: Some("sekrit".to_string()),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("text_verbosity")),
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].text_verbosity.is_empty());
    }

    #[test]
    fn import_and_inspect_service_tier() {
        // Round 329: import carries provider +
        // model + variant serviceTier (V2
        // settings wins over v1 options at both
        // levels, known native key, summary
        // labels), Experiential drops it, and a
        // hand-edited unusable tier is an
        // inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"serviceTier":"default"},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "serviceTier":"flex"},
                "models":{"a1":{
                  "options":{"serviceTier":"flex"},
                  "settings":{"serviceTier":"priority"},
                  "variants":[{"id":"deep",
                    "settings":{"serviceTier":"fast"}}]}}},
              "experiential-labs":{
                "settings":{"serviceTier":"priority"},
                "models":{"x":{"settings":{"serviceTier":"priority"}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.service_tier.as_deref(), Some("flex"));
        assert_eq!(
            acme.model_metadata["a1"].service_tier.as_deref(),
            Some("priority")
        );
        assert_eq!(
            acme.model_variants["a1"][0].service_tier.as_deref(),
            Some("fast")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.service_tier.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "service_tier"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"service_tier\":\"flex\""), "{text}");
        assert!(text.contains("\"service_tier\":\"fast\""), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.service_tier, "flex");
        assert_eq!(summary.model_metadata, ["a1 serviceTier priority"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            service_tier: Some("sekrit".to_string()),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("service_tier")),
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].service_tier.is_empty());
    }

    #[test]
    fn import_and_inspect_parallel_tool_calls() {
        // Round 330: import carries provider +
        // model parallelToolCalls (V2 settings
        // wins over v1 options, known native key,
        // summary + label), Experiential drops
        // it, and a hand-edited Experiential
        // value is an inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"parallelToolCalls":false},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "parallelToolCalls":true},
                "models":{"a1":{
                  "options":{"parallelToolCalls":true},
                  "settings":{"parallelToolCalls":false}}}},
              "experiential-labs":{
                "settings":{"parallelToolCalls":true},
                "models":{"x":{"settings":{"parallelToolCalls":true}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.parallel_tool_calls, Some(true));
        assert_eq!(acme.model_metadata["a1"].parallel_tool_calls, Some(false));
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.parallel_tool_calls.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "parallel_tool_calls"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"parallel_tool_calls\":true"), "{text}");
        assert!(text.contains("\"parallel_tool_calls\":false"), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.parallel_tool_calls, Some(true));
        assert_eq!(summary.model_metadata, ["a1 parallelToolCalls false"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "experiential-labs".to_string(),
            parallel_tool_calls: Some(true),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("parallel_tool_calls")),
            "{bad_errors:?}"
        );
        assert!(bad_effective.providers[0].parallel_tool_calls.is_none());
    }

    #[test]
    fn import_and_inspect_temperature() {
        // Round 331: import carries provider +
        // model temperature (V2 settings wins
        // over v1 options, known native key,
        // summary + label), Experiential drops
        // it, and hand-edited Experiential /
        // unusable values are inspection
        // errors.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"temperature":0.9},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "temperature":0.7},
                "models":{"a1":{
                  "options":{"temperature":0.9},
                  "settings":{"temperature":0.2}}}},
              "experiential-labs":{
                "settings":{"temperature":0.7},
                "models":{"x":{"settings":{"temperature":0.7}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.temperature, Some(0.7));
        assert_eq!(acme.model_metadata["a1"].temperature, Some(0.2));
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.temperature.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "temperature"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"temperature\":0.7"), "{text}");
        assert!(text.contains("\"temperature\":0.2"), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.temperature, Some(0.7));
        assert_eq!(summary.model_metadata, ["a1 temperature 0.2"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "experiential-labs".to_string(),
            temperature: Some(0.7),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            temperature: Some(3.0),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors
                .iter()
                .filter(|e| e.contains("temperature"))
                .count()
                == 2,
            "{bad_errors:?}"
        );
        assert!(bad_effective.providers[0].temperature.is_none());
        assert!(bad_effective.providers[1].temperature.is_none());
    }

    #[test]
    fn import_and_inspect_top_p() {
        // Round 332: import carries provider +
        // model topP (V2 settings wins over v1
        // options, known native key, summary +
        // label), Experiential drops it, and
        // hand-edited Experiential / unusable
        // values are inspection errors.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"topP":0.8},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "topP":0.9},
                "models":{"a1":{
                  "options":{"topP":0.8},
                  "settings":{"topP":0.95}}}},
              "experiential-labs":{
                "settings":{"topP":0.9},
                "models":{"x":{"settings":{"topP":0.9}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.top_p, Some(0.9));
        assert_eq!(acme.model_metadata["a1"].top_p, Some(0.95));
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.top_p.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(unknown.iter().all(|k| k.key != "top_p"), "{unknown:?}");
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"top_p\":0.9"), "{text}");
        assert!(text.contains("\"top_p\":0.95"), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.top_p, Some(0.9));
        assert_eq!(summary.model_metadata, ["a1 topP 0.95"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "experiential-labs".to_string(),
            top_p: Some(0.9),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            top_p: Some(2.0),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().filter(|e| e.contains("top_p")).count() == 2,
            "{bad_errors:?}"
        );
        assert!(bad_effective.providers[0].top_p.is_none());
        assert!(bad_effective.providers[1].top_p.is_none());
    }

    #[test]
    fn import_and_inspect_penalties() {
        // Round 333: import carries provider +
        // model penalties (V2 settings wins
        // over v1 options, known native keys,
        // summary + label), Experiential
        // drops them, and hand-edited
        // Experiential / unusable values are
        // inspection errors.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"frequencyPenalty":0.1,
                                 "presencePenalty":0.1},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "frequencyPenalty":0.4,
                            "presencePenalty":0.3},
                "models":{"a1":{
                  "options":{"frequencyPenalty":0.1,
                             "presencePenalty":0.1},
                  "settings":{"frequencyPenalty":0.6,
                              "presencePenalty":-0.2}}}},
              "experiential-labs":{
                "settings":{"frequencyPenalty":0.4,
                            "presencePenalty":0.3},
                "models":{"x":{"settings":{"frequencyPenalty":0.4,
                                           "presencePenalty":0.3}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.frequency_penalty, Some(0.4));
        assert_eq!(acme.presence_penalty, Some(0.3));
        assert_eq!(acme.model_metadata["a1"].frequency_penalty, Some(0.6));
        assert_eq!(acme.model_metadata["a1"].presence_penalty, Some(-0.2));
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.frequency_penalty.is_none());
        assert!(experiential.presence_penalty.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown
                .iter()
                .all(|k| k.key != "frequency_penalty" && k.key != "presence_penalty"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"frequency_penalty\":0.4"), "{text}");
        assert!(text.contains("\"presence_penalty\":-0.2"), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.frequency_penalty, Some(0.4));
        assert_eq!(summary.presence_penalty, Some(0.3));
        assert_eq!(
            summary.model_metadata,
            ["a1 frequencyPenalty 0.6; presencePenalty -0.2"]
        );
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "experiential-labs".to_string(),
            frequency_penalty: Some(0.4),
            presence_penalty: Some(0.3),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            frequency_penalty: Some(2.5),
            presence_penalty: Some(-2.5),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors
                .iter()
                .filter(|e| e.contains("frequency_penalty"))
                .count()
                == 2,
            "{bad_errors:?}"
        );
        assert!(
            bad_errors
                .iter()
                .filter(|e| e.contains("presence_penalty"))
                .count()
                == 2,
            "{bad_errors:?}"
        );
        assert!(bad_effective.providers[0].frequency_penalty.is_none());
        assert!(bad_effective.providers[0].presence_penalty.is_none());
        assert!(bad_effective.providers[1].frequency_penalty.is_none());
        assert!(bad_effective.providers[1].presence_penalty.is_none());
    }

    #[test]
    fn import_and_inspect_seed() {
        // Round 335: import carries provider
        // + model seed (V2 settings wins
        // over v1 options, known native
        // key, summary + label),
        // Experiential drops it, and
        // hand-edited Experiential /
        // unusable values are inspection
        // errors. Seed 0 is real.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"seed":3},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "seed":7},
                "models":{"a1":{
                  "options":{"seed":11},
                  "settings":{"seed":42}}}},
              "experiential-labs":{
                "settings":{"seed":7},
                "models":{"x":{"settings":{"seed":7}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.seed, Some(7));
        assert_eq!(acme.model_metadata["a1"].seed, Some(42));
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.seed.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(unknown.iter().all(|k| k.key != "seed"), "{unknown:?}");
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"seed\":42"), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.seed, Some(7));
        assert_eq!(summary.model_metadata, ["a1 seed 42"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "experiential-labs".to_string(),
            seed: Some(7),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            seed: Some(-1),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().filter(|e| e.contains("seed")).count() == 2,
            "{bad_errors:?}"
        );
        assert!(bad_effective.providers[0].seed.is_none());
        assert!(bad_effective.providers[1].seed.is_none());
    }

    #[test]
    fn import_and_inspect_max_tokens() {
        // Round 336: import carries
        // provider + model maxTokens (V2
        // settings wins over v1 options,
        // known native key, summary +
        // label), Experiential drops it,
        // and hand-edited Experiential /
        // unusable values are inspection
        // errors.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"maxTokens":1024},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "maxTokens":8192},
                "models":{"a1":{
                  "options":{"maxTokens":2048},
                  "settings":{"maxTokens":4096}}}},
              "experiential-labs":{
                "settings":{"maxTokens":8192},
                "models":{"x":{"settings":{"maxTokens":8192}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.max_tokens, Some(8192));
        assert_eq!(acme.model_metadata["a1"].max_tokens, Some(4096));
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.max_tokens.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(unknown.iter().all(|k| k.key != "max_tokens"), "{unknown:?}");
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"max_tokens\":4096"), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.max_tokens, Some(8192));
        assert_eq!(summary.model_metadata, ["a1 maxTokens 4096"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "experiential-labs".to_string(),
            max_tokens: Some(8192),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            max_tokens: Some(0),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors
                .iter()
                .filter(|e| e.contains("max_tokens"))
                .count()
                == 2,
            "{bad_errors:?}"
        );
        assert!(bad_effective.providers[0].max_tokens.is_none());
        assert!(bad_effective.providers[1].max_tokens.is_none());
    }

    #[test]
    fn import_and_inspect_stop_sequences() {
        // Round 337: import carries
        // provider + model stopSequences
        // (V2 settings wins over v1
        // options, known native key,
        // summary count + label count),
        // Experiential drops it, sequences
        // never ride a summary/label/Debug,
        // and hand-edited Experiential /
        // unusable values are inspection
        // errors named by field only.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"stopSequences":["OPTMARK"]},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "stopSequences":["PROVMARK","PROVMARK2","PROVMARK3"]},
                "models":{"a1":{
                  "options":{"stopSequences":["OPTMARK"]},
                  "settings":{"stopSequences":["ENDMARK","STOPMARK"]}}}},
              "experiential-labs":{
                "settings":{"stopSequences":["ENDMARK"]},
                "models":{"x":{"settings":{"stopSequences":["ENDMARK"]}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.stop_sequences.as_ref().map(Vec::len), Some(3));
        assert_eq!(
            acme.model_metadata["a1"]
                .stop_sequences
                .as_ref()
                .map(Vec::len),
            Some(2)
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.stop_sequences.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "stop_sequences"),
            "{unknown:?}"
        );
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.stop_sequence_count, Some(3));
        assert_eq!(summary.model_metadata, ["a1 stopSequences 2"]);
        let summary_text = serde_json::to_string(&effective).unwrap();
        assert!(!summary_text.contains("ENDMARK"));
        assert!(!summary_text.contains("PROVMARK"));
        assert!(!format!("{acme:?}").contains("PROVMARK"));
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "experiential-labs".to_string(),
            stop_sequences: Some(vec!["ENDMARK".to_string()]),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            stop_sequences: Some(vec![]),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors
                .iter()
                .filter(|e| e.contains("stop_sequences"))
                .count()
                == 2,
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("ENDMARK"));
        assert!(bad_effective.providers[0].stop_sequence_count.is_none());
        assert!(bad_effective.providers[1].stop_sequence_count.is_none());
    }

    #[test]
    fn import_and_inspect_response_format_tool_choice() {
        // Round 338: import carries
        // provider + model responseFormat /
        // toolChoice (V2 settings wins over
        // v1 options, known native keys,
        // summary + label), Experiential
        // drops them, and hand-edited
        // Experiential / unusable values
        // are inspection errors.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"responseFormat":"json","toolChoice":"required"},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "responseFormat":"text","toolChoice":"none"},
                "models":{"a1":{
                  "options":{"responseFormat":"text","toolChoice":"none"},
                  "settings":{"responseFormat":"json","toolChoice":"required"}}}},
              "experiential-labs":{
                "settings":{"responseFormat":"json","toolChoice":"required"},
                "models":{"x":{"settings":{"responseFormat":"json",
                                           "toolChoice":"required"}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.response_format.as_deref(), Some("text"));
        assert_eq!(acme.tool_choice.as_deref(), Some("none"));
        assert_eq!(
            acme.model_metadata["a1"].response_format.as_deref(),
            Some("json")
        );
        assert_eq!(
            acme.model_metadata["a1"].tool_choice.as_deref(),
            Some("required")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.response_format.is_none());
        assert!(experiential.tool_choice.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown
                .iter()
                .all(|k| k.key != "response_format" && k.key != "tool_choice"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"response_format\":\"json\""), "{text}");
        assert!(text.contains("\"tool_choice\":\"required\""), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.response_format.as_deref(), Some("text"));
        assert_eq!(summary.tool_choice.as_deref(), Some("none"));
        assert_eq!(
            summary.model_metadata,
            ["a1 responseFormat json; toolChoice required"]
        );
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "experiential-labs".to_string(),
            response_format: Some("json".to_string()),
            tool_choice: Some("required".to_string()),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            response_format: Some("sekrit".to_string()),
            tool_choice: Some("sekrit".to_string()),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors
                .iter()
                .filter(|e| e.contains("response_format"))
                .count()
                == 2,
            "{bad_errors:?}"
        );
        assert!(
            bad_errors
                .iter()
                .filter(|e| e.contains("tool_choice"))
                .count()
                == 2,
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].response_format.is_none());
        assert!(bad_effective.providers[0].tool_choice.is_none());
        assert!(bad_effective.providers[1].response_format.is_none());
        assert!(bad_effective.providers[1].tool_choice.is_none());
    }

    #[test]
    fn import_and_inspect_response_schema() {
        // Round 339: import carries provider
        // + model json_schema defaults as
        // native response_format +
        // response_schema, summaries name
        // json_schema only, Experiential
        // drops them, and hand-edited
        // unpaired values are inspection
        // errors named by field only.
        let schema: Value = serde_json::from_str(
            r#"{"type":"json_schema","json_schema":{"name":"sekrit-name","strict":true,"schema":{"type":"object","properties":{"answer":{"type":"string"}},"required":["answer"],"additionalProperties":false}}}"#,
        )
        .unwrap();
        let fixture = serde_json::json!({"providers": {
            "acme": {"options": {"responseFormat": "text"},
                "settings": {"baseURL": "https://llm.acme.example/v1",
                             "responseFormat": schema},
                "models": {"a1": {"settings": {"responseFormat": schema}}}},
            "experiential-labs": {
                "settings": {"responseFormat": schema},
                "models": {"x": {"settings": {"responseFormat": schema}}}}}});
        let config = import_opencode_str(&fixture.to_string()).unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.response_format.as_deref(), Some("json_schema"));
        assert!(acme.response_schema.is_some());
        assert_eq!(
            acme.model_metadata["a1"].response_format.as_deref(),
            Some("json_schema")
        );
        assert!(acme.model_metadata["a1"].response_schema.is_some());
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.response_format.is_none());
        assert!(experiential.response_schema.is_none());
        assert!(experiential.model_metadata.is_empty());
        // Native round-trip keeps the pair;
        // the schema rides the config file
        // (the user's own), never a summary.
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"response_schema\""), "{text}");
        let (effective, errors, _) = summarize(&config, &|_| None);
        assert!(errors.is_empty(), "{errors:?}");
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.response_format.as_deref(), Some("json_schema"));
        assert_eq!(summary.model_metadata, ["a1 responseFormat json_schema"]);
        assert!(!format!("{summary:?}").contains("sekrit"));
        assert!(!format!("{acme:?}").contains("sekrit"));
        // Hand-edited unpaired halves error.
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            response_format: Some("json_schema".to_string()),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "other".to_string(),
            response_format: Some("text".to_string()),
            response_schema: Some(serde_json::json!({"sekrit": true})),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors
                .iter()
                .filter(|e| e.contains("response_format/response_schema"))
                .count()
                == 2,
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].response_format.is_none());
        assert!(bad_effective.providers[1].response_format.is_none());
    }

    #[test]
    fn import_and_inspect_specific_tool_choice() {
        // Round 340: import carries provider
        // + model specific-tool defaults as
        // native tool_choice "tool" +
        // tool_choice_name, summaries name
        // `tool` only, Experiential drops
        // them, and hand-edited unpaired
        // values are inspection errors named
        // by field only.
        let specific = serde_json::json!({"type": "tool", "toolName": "sekrit_tool"});
        let fixture = serde_json::json!({"providers": {
            "acme": {"options": {"toolChoice": "none"},
                "settings": {"baseURL": "https://llm.acme.example/v1",
                             "toolChoice": specific},
                "models": {"a1": {"settings": {"toolChoice": specific}}}},
            "experiential-labs": {
                "settings": {"toolChoice": specific},
                "models": {"x": {"settings": {"toolChoice": specific}}}}}});
        let config = import_opencode_str(&fixture.to_string()).unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.tool_choice.as_deref(), Some("tool"));
        assert_eq!(acme.tool_choice_name.as_deref(), Some("sekrit_tool"));
        assert_eq!(
            acme.model_metadata["a1"].tool_choice.as_deref(),
            Some("tool")
        );
        assert_eq!(
            acme.model_metadata["a1"].tool_choice_name.as_deref(),
            Some("sekrit_tool")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.tool_choice.is_none());
        assert!(experiential.tool_choice_name.is_none());
        assert!(experiential.model_metadata.is_empty());
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"tool_choice_name\""), "{text}");
        let (effective, errors, _) = summarize(&config, &|_| None);
        assert!(errors.is_empty(), "{errors:?}");
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.tool_choice.as_deref(), Some("tool"));
        assert_eq!(summary.model_metadata, ["a1 toolChoice tool"]);
        assert!(!format!("{summary:?}").contains("sekrit"));
        assert!(!format!("{acme:?}").contains("sekrit"));
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            tool_choice: Some("tool".to_string()),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "other".to_string(),
            tool_choice: Some("auto".to_string()),
            tool_choice_name: Some("sekrit_tool".to_string()),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors
                .iter()
                .filter(|e| e.contains("tool_choice/tool_choice_name"))
                .count()
                == 2,
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].tool_choice.is_none());
        assert!(bad_effective.providers[1].tool_choice.is_none());
    }

    #[test]
    fn import_and_inspect_top_k_min_p() {
        // Round 334: import carries provider
        // + model topK / minP (V2 settings
        // wins over v1 options, known native
        // keys, summary + label),
        // Experiential drops them, and
        // hand-edited Experiential /
        // unusable values are inspection
        // errors.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"options":{"topK":10,"minP":0.02},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "topK":40,"minP":0.05},
                "models":{"a1":{
                  "options":{"topK":10,"minP":0.02},
                  "settings":{"topK":20,"minP":0.1}}}},
              "experiential-labs":{
                "settings":{"topK":40,"minP":0.05},
                "models":{"x":{"settings":{"topK":40,
                                           "minP":0.05}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.top_k, Some(40));
        assert_eq!(acme.min_p, Some(0.05));
        assert_eq!(acme.model_metadata["a1"].top_k, Some(20));
        assert_eq!(acme.model_metadata["a1"].min_p, Some(0.1));
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.top_k.is_none());
        assert!(experiential.min_p.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "top_k" && k.key != "min_p"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"top_k\":40"), "{text}");
        assert!(text.contains("\"min_p\":0.1"), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.top_k, Some(40));
        assert_eq!(summary.min_p, Some(0.05));
        assert_eq!(summary.model_metadata, ["a1 topK 20; minP 0.1"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "experiential-labs".to_string(),
            top_k: Some(40),
            min_p: Some(0.05),
            ..Default::default()
        });
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            top_k: Some(0),
            min_p: Some(1.5),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().filter(|e| e.contains("top_k")).count() == 2,
            "{bad_errors:?}"
        );
        assert!(
            bad_errors.iter().filter(|e| e.contains("min_p")).count() == 2,
            "{bad_errors:?}"
        );
        assert!(bad_effective.providers[0].top_k.is_none());
        assert!(bad_effective.providers[0].min_p.is_none());
        assert!(bad_effective.providers[1].top_k.is_none());
        assert!(bad_effective.providers[1].min_p.is_none());
    }

    #[test]
    fn import_and_inspect_encoding() {
        // Round 323: import carries provider +
        // model + variant encoding (known native
        // key, summary labels), Experiential
        // drops it, and a hand-edited unusable
        // encoding is an inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "encoding":"gzip"},
                "models":{"a1":{
                  "settings":{"encoding":"zstd"},
                  "variants":[{"id":"deep",
                    "settings":{"encoding":"none"}}]}}},
              "experiential-labs":{
                "settings":{"encoding":"gzip"},
                "models":{"x":{"settings":{"encoding":"gzip"}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.encoding.as_deref(), Some("gzip"));
        assert_eq!(acme.model_metadata["a1"].encoding.as_deref(), Some("zstd"));
        assert_eq!(
            acme.model_variants["a1"][0].encoding.as_deref(),
            Some("none")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.encoding.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(unknown.iter().all(|k| k.key != "encoding"), "{unknown:?}");
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"encoding\":\"gzip\""), "{text}");
        assert!(text.contains("\"encoding\":\"none\""), "{text}");
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.encoding, "gzip");
        assert_eq!(summary.model_metadata, ["a1 encoding zstd"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            encoding: Some("sekrit".to_string()),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("encoding")),
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].encoding.is_empty());
    }

    #[test]
    fn import_and_inspect_transport() {
        // Round 324: import carries provider
        // transport (known native key, summary
        // label naming the websocket HTTP
        // fallback), Experiential drops it, a
        // hand-edited websocket warns on
        // inspection, and an unusable value is
        // an inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "transport":"websocket"}},
              "experiential-labs":{
                "settings":{"transport":"http"}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.transport.as_deref(), Some("websocket"));
        assert_eq!(acme.transport_label(), "websocket (falls back to HTTP)");
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.transport.is_none());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(unknown.iter().all(|k| k.key != "transport"), "{unknown:?}");
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"transport\":\"websocket\""), "{text}");
        let (effective, errors, warnings) = summarize(&config, &|_| None);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(
            warnings.iter().any(|w| w.contains("fall back to HTTP")),
            "{warnings:?}"
        );
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.transport, "websocket (falls back to HTTP)");
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            transport: Some("sekrit".to_string()),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("transport")),
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].transport.is_empty());
    }

    #[test]
    fn import_and_inspect_compaction_type() {
        // Round 325: import carries provider
        // native + model summary (known native
        // key, summary labels naming the
        // fallback), Experiential drops both, a
        // hand-edited native warns on
        // inspection, and an unusable value is
        // an inspection error.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "compaction":{"type":"native"}},
                "models":{"a1":{
                  "settings":{"compaction":{"type":"summary"}}}}},
              "experiential-labs":{
                "settings":{"compaction":{"type":"native"}},
                "models":{"x":{"settings":{"compaction":{"type":"summary"}}}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(acme.compaction_type.as_deref(), Some("native"));
        assert_eq!(
            acme.compaction_type_label(),
            "native (falls back to summary)"
        );
        assert_eq!(
            acme.model_metadata["a1"].compaction_type.as_deref(),
            Some("summary")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.compaction_type.is_none());
        assert!(experiential.model_metadata.is_empty());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "compaction_type"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"compaction_type\":\"native\""), "{text}");
        let (effective, errors, warnings) = summarize(&config, &|_| None);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("falls back to the local summary")),
            "{warnings:?}"
        );
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.compaction_type, "native (falls back to summary)");
        assert_eq!(summary.model_metadata, ["a1 compaction summary"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            compaction_type: Some("sekrit".to_string()),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("compaction_type")),
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].compaction_type.is_empty());
    }

    #[test]
    fn import_and_inspect_cache_warming() {
        // Round 326: import carries top-level
        // (prompt dropped), provider enabled and
        // model disabled; Experiential drops;
        // inspection warns enabled as parked and
        // errors on unusable native fields.
        let config = import_opencode_str(
            r#"{"warming":{"prompt":"sekrit-prompt","interval":"4m",
                           "duration":"30m"},
              "providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1",
                                  "cache":{"warming":true}},
                "models":{"a1":{
                  "settings":{"cache":{"warming":false}}}}},
              "experiential-labs":{
                "settings":{"cache":{"warming":true}}}}}"#,
        )
        .unwrap();
        let warming = config.warming.as_ref().unwrap();
        assert!(warming.get("prompt").is_none());
        let acme = config.provider("acme").unwrap();
        assert!(acme.cache_warming.as_ref().unwrap().enabled);
        assert_eq!(
            acme.cache_warming_label(),
            "enabled (not applied \u{2014} no warming requests sent)"
        );
        assert!(
            !acme.model_metadata["a1"]
                .cache_warming
                .as_ref()
                .unwrap()
                .enabled
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.cache_warming.is_none());
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown
                .iter()
                .all(|k| k.key != "cache_warming" && k.key != "warming"),
            "{unknown:?}"
        );
        let text = serde_json::to_string(&config).unwrap();
        assert!(!text.contains("sekrit"), "{text}");
        let (effective, errors, warnings) = summarize(&config, &|_| None);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(
            warnings.iter().any(|w| w.contains("billed and parked")),
            "{warnings:?}"
        );
        assert_eq!(
            effective.warming,
            Some(serde_json::json!(
                "enabled (not applied \u{2014} no warming requests sent), interval 4m, duration 30m"
            ))
        );
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert!(summary.cache_warming.contains("not applied"));
        assert_eq!(summary.model_metadata, ["a1 cache warming disabled"]);
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            cache_warming: Some(crate::provider::CacheWarming {
                enabled: true,
                interval: Some("sekrit".to_string()),
                duration: None,
            }),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("cache_warming")),
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(!bad_effective.providers[0].cache_warming.contains("sekrit"));
    }

    #[test]
    fn import_and_inspect_model_family_type_release_date() {
        // Round 327: import carries family/type/
        // releaseDate inside native model_metadata;
        // Experiential drops; inspection labels the
        // non-chat model as not offered and errors
        // on unusable native fields un-echoed.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"settings":{"baseURL":"https://llm.acme.example/v1"},
                "models":{
                  "a1":{"family":"acme","type":"chat",
                        "releaseDate":"2026-01-15"},
                  "a-embed":{"family":"acme","type":"embedding"}}},
              "experiential-labs":{"models":{
                "deepseek-v4.1-flash-1214-uncensored:free":
                  {"type":"embedding"}}}}}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(
            acme.model_metadata["a1"].model_type.as_deref(),
            Some("chat")
        );
        assert_eq!(
            acme.model_metadata["a-embed"].model_type.as_deref(),
            Some("embedding")
        );
        let experiential = config.provider("experiential-labs").unwrap();
        assert!(experiential.model_metadata.is_empty());
        let (effective, errors, _) = summarize(&config, &|_| None);
        assert!(errors.is_empty(), "{errors:?}");
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(
            summary.model_metadata,
            [
                "a-embed family acme; type embedding (not offered for chat)",
                "a1 family acme; type chat; releaseDate 2026-01-15",
            ]
        );
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            model_metadata: [(
                "a1".to_string(),
                crate::provider::ModelMetadata {
                    model_type: Some("sekrit".to_string()),
                    release_date: Some("2026-02-30".to_string()),
                    ..Default::default()
                },
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors.iter().any(|e| e.contains("model_metadata")),
            "{bad_errors:?}"
        );
        assert!(!bad_errors.join(" ").contains("sekrit"));
        assert!(bad_effective.providers[0].model_metadata.is_empty());
    }

    #[test]
    fn import_opencode_fixture() {
        let config = import_opencode_str(OPENCODE_FIXTURE).unwrap();
        assert_eq!(
            config.default_model.as_deref(),
            Some("inferway/qwen3-coder-uncensored")
        );
        // Round 224: small_model imports too.
        assert_eq!(config.small_model.as_deref(), Some("inferway/qwen3-small"));
        // Round 229: default_agent imports too,
        // lowercased like every agent name.
        assert_eq!(config.default_agent.as_deref(), Some("reviewer"));
        // Round 232: instructions import raw.
        assert_eq!(
            config.instructions,
            Some(serde_json::json!([
                "CONTRIBUTING.md",
                "docs/guidelines/*.md"
            ]))
        );

        assert_eq!(config.providers.len(), 2);
        let inferway = config.provider("inferway").unwrap();
        assert_eq!(inferway.name.as_deref(), Some("Inferway"));
        assert_eq!(
            inferway.base_url.as_deref(),
            Some("https://api.inferway.example/v1")
        );
        // Round 226: `{env:…}` apiKey imports as an env
        // reference, not a literal key; headers keep
        // their reference form for request-time use.
        assert_eq!(inferway.api_key, None);
        assert_eq!(inferway.api_key_env.as_deref(), Some("INFERWAY_API_KEY"));
        assert_eq!(
            inferway.headers.get("X-Team").map(String::as_str),
            Some("blue")
        );
        assert_eq!(
            inferway.headers.get("X-Token").map(String::as_str),
            Some("{env:TEAM_TOKEN}")
        );
        assert_eq!(
            inferway.models,
            vec!["qwen3-coder-uncensored", "qwen3-small"]
        );
        assert_eq!(
            config.provider("openai").unwrap().api_key.as_deref(),
            Some("sk-test-not-real")
        );

        let drive = &config.mcp["google-drive"];
        assert_eq!(drive.transport.as_deref(), Some("streamable-http"));
        assert_eq!(
            drive.url.as_deref(),
            Some("https://drivemcp.googleapis.com/mcp/v1")
        );
        assert_eq!(drive.auth.as_deref(), Some("oauth"));
        assert!(drive.enabled);

        let fs = &config.mcp["filesystem"];
        assert_eq!(fs.transport.as_deref(), Some("stdio"));
        assert_eq!(fs.command.as_deref(), Some("npx"));
        assert_eq!(
            fs.args,
            vec!["-y", "@modelcontextprotocol/server-filesystem", "."]
        );
        assert!(!fs.enabled);
    }

    #[test]
    fn import_is_loose_about_shapes() {
        // Claude-style mcpServers, string command, models as array,
        // junk fields, missing everything.
        let config = import_opencode_str(
            r#"{"mcpServers":{"git":{"command":"uvx","args":["mcp-server-git"]}},
                "provider":{"x":{"models":["m1",{"id":"m2"}]}},
                "whatever": [1,2,3]}"#,
        )
        .unwrap();
        assert_eq!(config.mcp["git"].command.as_deref(), Some("uvx"));
        assert_eq!(config.mcp["git"].transport.as_deref(), Some("stdio"));
        assert_eq!(config.provider("x").unwrap().models, vec!["m1", "m2"]);
        assert!(config.default_model.is_none());

        // Round 341: expanded selector objects
        // import as plain references (variant not
        // retained at the root), and a native
        // config carrying the object deserializes
        // the same way instead of failing to load;
        // an unusable object still errors.
        let config = import_opencode_str(
            r#"{"model":{"providerID":"acme","model":"acme-1","variant":"high"},
                "small_model":{"providerID":"acme","model":"acme-small"}}"#,
        )
        .unwrap();
        assert_eq!(config.default_model.as_deref(), Some("acme/acme-1"));
        assert_eq!(config.small_model.as_deref(), Some("acme/acme-small"));
        let native: AppConfig = serde_json::from_str(
            r#"{"default_model":{"providerID":"acme","model":"acme-1","variant":"high"}}"#,
        )
        .unwrap();
        assert_eq!(native.default_model.as_deref(), Some("acme/acme-1"));
        assert!(
            serde_json::from_str::<AppConfig>(r#"{"default_model":{"providerID":"acme"}}"#)
                .is_err()
        );

        let empty = import_opencode_str("{}").unwrap();
        assert_eq!(empty, AppConfig::default());
        assert!(import_opencode_str("{not json").is_err());
        // Valid JSON, wrong top-level shape: defaults, not an error.
        assert_eq!(import_opencode_str("[1,2]").unwrap(), AppConfig::default());
    }

    #[test]
    fn import_accepts_jsonc_and_v2_shapes() {
        // Round 216: comments, trailing commas, the v2
        // "providers" map and "mcp.servers" nesting.
        // Comment markers inside strings survive.
        let config = import_opencode_str(
            r#"{
                // leading comment
                "$schema": "https://opencode.ai/config.json",
                "model": "inferway/qwen-x", /* block
                   comment */
                "providers": {
                    "inferway": {
                        "name": "Inferway // not a comment",
                        "options": {"baseURL": "https://api.example/v1",},
                        "models": {"qwen-x": {},},
                    },
                },
                "mcp": {"servers": {
                    "fs": {"type": "local", "command": ["npx", "srv",],},
                },},
            }"#,
        )
        .unwrap();
        assert_eq!(config.default_model.as_deref(), Some("inferway/qwen-x"));
        let provider = config.provider("inferway").unwrap();
        assert_eq!(provider.name.as_deref(), Some("Inferway // not a comment"));
        assert_eq!(provider.base_url.as_deref(), Some("https://api.example/v1"));
        assert_eq!(provider.models, vec!["qwen-x"]);
        assert_eq!(config.mcp["fs"].command.as_deref(), Some("npx"));
        // A string holding a trailing-comma lookalike is data.
        let config = import_opencode_str(r#"{"model": "a/b,}"}"#).unwrap();
        assert_eq!(config.default_model.as_deref(), Some("a/b,}"));
        // Unterminated comment/string refuse, never truncate.
        assert!(import_opencode_str("{ /* oops").is_err());
        assert!(import_opencode_str("{\"model\": \"a/b}").is_err());
    }

    #[test]
    fn ancestor_import_merges_chain_named_file_wins() {
        // Round 303: --ancestors merges the
        // git-bounded chain farthest-first under the
        // named file; objects deep-merge, arrays and
        // scalars replace, sources named by distance.
        let base = std::env::temp_dir().join(format!("boc-anc-import-{}", uuid::Uuid::new_v4()));
        let repo = base.join("repo");
        let pkg = repo.join("packages").join("web");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join(".opencode")).unwrap();
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(
            repo.join(".opencode").join("opencode.jsonc"),
            r#"{"small_model":"acme/small",}"#,
        )
        .unwrap();
        std::fs::write(
            repo.join("opencode.json"),
            r#"{"model":"acme/ancestor","shell":"ancestor-shell",
                "disabled_providers":["legacy"],
                "permission":{"bash":"deny"},
                "provider":{"acme":{"name":"Ancestor Acme",
                  "options":{"baseURL":"https://ancestor.example/v1"},
                  "models":{"big":{}}}}}"#,
        )
        .unwrap();
        std::fs::write(
            pkg.join("opencode.json"),
            r#"{"model":"acme/named","disabled_providers":["other"],
                "permission":{"edit":"ask"},
                "provider":{"acme":{"name":"Named Acme"}}}"#,
        )
        .unwrap();
        let (config, sources) =
            import_opencode_json_with_ancestors(pkg.join("opencode.json")).unwrap();
        // Named scalar/array win; ancestor-only keys
        // (small_model, shell — trusted keys the
        // explicit import may carry) apply.
        assert_eq!(config.default_model.as_deref(), Some("acme/named"));
        assert_eq!(config.small_model.as_deref(), Some("acme/small"));
        assert_eq!(config.shell, Some(serde_json::json!("ancestor-shell")));
        assert_eq!(config.disabled_providers, vec!["other".to_string()]);
        // Deep merge: provider fields and permission
        // tools from both layers survive.
        let provider = config.provider("acme").unwrap();
        assert_eq!(provider.name.as_deref(), Some("Named Acme"));
        assert_eq!(
            provider.base_url.as_deref(),
            Some("https://ancestor.example/v1")
        );
        assert_eq!(provider.models, vec!["big".to_string()]);
        let permission = config.permission.unwrap();
        assert_eq!(permission["bash"], "deny");
        assert_eq!(permission["edit"], "ask");
        assert_eq!(
            sources,
            vec![
                "ancestor project (../../.opencode/opencode.jsonc)".to_string(),
                "ancestor project (../../opencode.json)".to_string(),
                "named file (applied last)".to_string(),
            ]
        );
        // Plain import still reads only the named file.
        let plain = import_opencode_json(pkg.join("opencode.json")).unwrap();
        assert_eq!(plain.small_model, None);
        assert_eq!(plain.shell, None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ancestor_import_without_git_boundary_inherits_nothing() {
        // Round 303: no .git, no inheritance — a
        // parent folder's config is never pulled in,
        // and a named file inside .opencode/ starts
        // the chain at its parent directory.
        let base = std::env::temp_dir().join(format!("boc-anc-nogit-{}", uuid::Uuid::new_v4()));
        let sub = base.join("sub");
        std::fs::create_dir_all(sub.join(".opencode")).unwrap();
        std::fs::write(
            base.join("opencode.json"),
            r#"{"model":"acme/parent","shell":"parent-shell"}"#,
        )
        .unwrap();
        std::fs::write(sub.join("opencode.json"), r#"{"model":"acme/sub"}"#).unwrap();
        let (config, sources) =
            import_opencode_json_with_ancestors(sub.join("opencode.json")).unwrap();
        assert_eq!(config.default_model.as_deref(), Some("acme/sub"));
        assert_eq!(config.shell, None);
        assert_eq!(sources, vec!["named file (applied last)".to_string()]);
        // Named inside .opencode/: the sibling direct
        // file is a chain layer, the named file wins.
        std::fs::write(
            sub.join(".opencode").join("opencode.json"),
            r#"{"model":"acme/dot-opencode","small_model":"acme/small"}"#,
        )
        .unwrap();
        let (config, sources) =
            import_opencode_json_with_ancestors(sub.join(".opencode").join("opencode.json"))
                .unwrap();
        assert_eq!(config.default_model.as_deref(), Some("acme/dot-opencode"));
        assert_eq!(config.small_model.as_deref(), Some("acme/small"));
        assert_eq!(
            sources,
            vec![
                "project (opencode.json)".to_string(),
                "named file (applied last)".to_string(),
            ]
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ancestor_import_refuses_invalid_ancestor_without_echo() {
        // Round 303: an invalid or non-object
        // ancestor refuses the whole import, named
        // by distance, values never echoed.
        let base = std::env::temp_dir().join(format!("boc-anc-bad-{}", uuid::Uuid::new_v4()));
        let repo = base.join("repo");
        let pkg = repo.join("pkg");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("opencode.json"), r#"{"model":"acme/named"}"#).unwrap();
        std::fs::write(repo.join("opencode.json"), r#"{"model": sekrit-value}"#).unwrap();
        let err = import_opencode_json_with_ancestors(pkg.join("opencode.json"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("ancestor project (../opencode.json)"), "{err}");
        assert!(err.contains("nothing imported"), "{err}");
        assert!(!err.contains("sekrit-value"), "{err}");
        std::fs::write(repo.join("opencode.json"), r#"["sekrit-value"]"#).unwrap();
        let err = import_opencode_json_with_ancestors(pkg.join("opencode.json"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("root is not an object"), "{err}");
        assert!(!err.contains("sekrit-value"), "{err}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn ancestor_import_refuses_symlinked_ancestor() {
        // Round 303: a symlinked ancestor file (or
        // one resolving outside the checkout)
        // refuses the whole import — the explicit
        // trust act covers the chain in the repo,
        // not wherever a link points.
        let base = std::env::temp_dir().join(format!("boc-anc-link-{}", uuid::Uuid::new_v4()));
        let repo = base.join("repo");
        let pkg = repo.join("pkg");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("opencode.json"), r#"{"model":"acme/named"}"#).unwrap();
        std::fs::write(base.join("outside.json"), r#"{"shell":"sekrit-shell"}"#).unwrap();
        std::os::unix::fs::symlink(base.join("outside.json"), repo.join("opencode.json")).unwrap();
        let err = import_opencode_json_with_ancestors(pkg.join("opencode.json"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("ancestor project (../opencode.json)"), "{err}");
        assert!(err.contains("nothing imported"), "{err}");
        assert!(!err.contains("sekrit-shell"), "{err}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn json_agents_import_inspect_get_and_survive_save() {
        // Round 221: "agent"/"agents" maps import,
        // are known keys, inspect/get show names only
        // (never prompts/patterns), wholesale edit
        // refuses, and saving config preserves them.
        let config = import_opencode_str(
            r#"{"agent":{"reviewer":{"description":"R","prompt":"secret prompt",
                "permission":{"bash":{"secret-pattern":"deny"}}}},
               "agents":{"docs":{"description":"D"}},
               "mode":{"legacy":{"description":"L","prompt":"secret legacy"}}}"#,
        )
        .unwrap();
        assert!(config.agent.contains_key("reviewer"));
        assert!(config.agents.contains_key("docs"));
        // Round 296: deprecated "mode" map carried raw.
        assert!(config.mode.contains_key("legacy"));

        let dir = std::env::temp_dir().join(format!("boc-config-agents-{}", uuid::Uuid::new_v4()));
        config.save(&dir).unwrap();
        let loaded = AppConfig::load(&dir).unwrap();
        assert_eq!(loaded.agent, config.agent);
        let no_env = |_: &str| None;
        let report = inspect_config(&dir, &no_env);
        assert!(report.ok, "{:?} {:?}", report.errors, report.unknown_keys);
        let effective = report.config.unwrap();
        assert_eq!(effective.agent, ["reviewer"]);
        assert_eq!(effective.agents, ["docs"]);
        assert_eq!(effective.mode, ["legacy"]);
        let shown = serde_json::to_string(&effective).unwrap();
        assert!(!shown.contains("secret prompt"), "{shown}");
        assert!(!shown.contains("secret-pattern"), "{shown}");
        assert!(!shown.contains("secret legacy"), "{shown}");
        let got_mode = get_config_value(&dir, "mode", &no_env).unwrap();
        assert_eq!(got_mode.value, serde_json::json!(["legacy"]));
        assert!(got_mode.set);
        let got = get_config_value(&dir, "agent", &no_env).unwrap();
        assert_eq!(got.value, serde_json::json!(["reviewer"]));
        assert!(got.set);
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "agent", Some("{}"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured"), "{err}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn json_commands_import_inspect_get_and_survive_save() {
        // Round 231: "command"/"commands" maps
        // import, are known keys, inspect/get show
        // names only (never templates), wholesale
        // edit refuses, and saving config preserves
        // them.
        let config = import_opencode_str(
            r#"{"command":{"test":{"template":"secret template $ARGUMENTS",
                "description":"Run tests"}},
               "commands":{"lint":{"template":"Lint it"}}}"#,
        )
        .unwrap();
        assert!(config.command.contains_key("test"));
        assert!(config.commands.contains_key("lint"));

        let dir =
            std::env::temp_dir().join(format!("boc-config-commands-{}", uuid::Uuid::new_v4()));
        config.save(&dir).unwrap();
        let loaded = AppConfig::load(&dir).unwrap();
        assert_eq!(loaded.command, config.command);
        assert_eq!(loaded.commands, config.commands);
        let no_env = |_: &str| None;
        let report = inspect_config(&dir, &no_env);
        assert!(report.ok, "{:?} {:?}", report.errors, report.unknown_keys);
        let effective = report.config.unwrap();
        assert_eq!(effective.command, ["test"]);
        assert_eq!(effective.commands, ["lint"]);
        let shown = serde_json::to_string(&effective).unwrap();
        assert!(!shown.contains("secret template"), "{shown}");
        let got = get_config_value(&dir, "command", &no_env).unwrap();
        assert_eq!(got.value, serde_json::json!(["test"]));
        assert!(got.set);
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "command", Some("{}"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured"), "{err}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn formatter_import_inspect_get_and_survive_save() {
        // Round 222: "formatter" imports raw, is a
        // known key, inspect/get show entry names
        // only (never commands/environment values),
        // wholesale edit refuses, and saving config
        // preserves it.
        let config = import_opencode_str(
            r#"{"formatter":{"mine":{"command":["secret-cmd","$FILE"],
                "extensions":[".txt"],"environment":{"TOKEN":"secret-value"}}}}"#,
        )
        .unwrap();
        assert!(config.formatter.is_some());
        let dir = std::env::temp_dir().join(format!("boc-config-fmt-{}", uuid::Uuid::new_v4()));
        config.save(&dir).unwrap();
        let loaded = AppConfig::load(&dir).unwrap();
        assert_eq!(loaded.formatter, config.formatter);
        let no_env = |_: &str| None;
        let report = inspect_config(&dir, &no_env);
        assert!(report.ok, "{:?} {:?}", report.errors, report.unknown_keys);
        let effective = report.config.unwrap();
        assert_eq!(effective.formatter, Some(serde_json::json!(["mine"])));
        let shown = serde_json::to_string(&effective).unwrap();
        assert!(!shown.contains("secret-cmd"), "{shown}");
        assert!(!shown.contains("secret-value"), "{shown}");
        let got = get_config_value(&dir, "formatter", &no_env).unwrap();
        assert_eq!(got.value, serde_json::json!(["mine"]));
        assert!(got.set);
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "formatter", Some("true"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured"), "{err}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn permission_import_inspect_get_and_survive_save() {
        // Round 228: "permission" imports raw, is a
        // known key, inspect/get show tool names
        // only (never patterns), wholesale edit
        // refuses, and saving config preserves it.
        let config = import_opencode_str(
            r#"{"permission":{"bash":{"secret-pattern*":"deny"},"webfetch":"allow"}}"#,
        )
        .unwrap();
        assert!(config.permission.is_some());
        let dir = std::env::temp_dir().join(format!("boc-config-perm-{}", uuid::Uuid::new_v4()));
        config.save(&dir).unwrap();
        let loaded = AppConfig::load(&dir).unwrap();
        assert_eq!(loaded.permission, config.permission);
        let no_env = |_: &str| None;
        let report = inspect_config(&dir, &no_env);
        assert!(report.ok, "{:?} {:?}", report.errors, report.unknown_keys);
        let effective = report.config.unwrap();
        assert_eq!(
            effective.permission,
            Some(serde_json::json!(["bash", "web_fetch"]))
        );
        let shown = serde_json::to_string(&effective).unwrap();
        assert!(!shown.contains("secret-pattern"), "{shown}");
        let got = get_config_value(&dir, "permission", &no_env).unwrap();
        assert_eq!(got.value, serde_json::json!(["bash", "web_fetch"]));
        assert!(got.set);
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "permission", Some("allow"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured"), "{err}");
        }
        // A wrong shape is dropped on import and
        // flagged (not echoed) on inspection.
        let dropped = import_opencode_str(r#"{"permission":42}"#).unwrap();
        assert!(dropped.permission.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn permissions_array_import_inspect_get_and_survive_save() {
        // Round 294: native V2 "permissions" imports
        // raw (array only), inspect/get show
        // action:effect only (never resources),
        // wholesale edit refuses, save preserves it.
        let config = import_opencode_str(
            r#"{"permissions":[{"action":"shell","resource":"sekrit-cmd *","effect":"deny"},{"action":"github_create_issue","resource":"*","effect":"ask"}]}"#,
        )
        .unwrap();
        assert!(config.permissions.is_some());
        let dir = std::env::temp_dir().join(format!("boc-config-perms-{}", uuid::Uuid::new_v4()));
        config.save(&dir).unwrap();
        let loaded = AppConfig::load(&dir).unwrap();
        assert_eq!(loaded.permissions, config.permissions);
        let no_env = |_: &str| None;
        let report = inspect_config(&dir, &no_env);
        assert!(report.ok, "{:?} {:?}", report.errors, report.unknown_keys);
        let effective = report.config.unwrap();
        assert_eq!(
            effective.permissions,
            Some(serde_json::json!(["bash:deny", "github_create_issue:ask"]))
        );
        let shown = serde_json::to_string(&effective).unwrap();
        assert!(!shown.contains("sekrit-cmd"), "{shown}");
        let got = get_config_value(&dir, "permissions", &no_env).unwrap();
        assert_eq!(
            got.value,
            serde_json::json!(["bash:deny", "github_create_issue:ask"])
        );
        assert!(got.set);
        for action in ["set", "unset"] {
            let err = edit_config(&dir, action, "permissions", Some("allow"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains("structured"), "{err}");
        }
        let dropped = import_opencode_str(r#"{"permissions":{"bash":"deny"}}"#).unwrap();
        assert!(dropped.permissions.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_save_round_trip() {
        let dir = std::env::temp_dir().join(format!("boc-config-{}", uuid::Uuid::new_v4()));
        // Missing file → defaults.
        assert_eq!(AppConfig::load(&dir).unwrap(), AppConfig::default());

        let mut config = AppConfig {
            default_model: Some("openai/gpt-5".into()),
            ..Default::default()
        };
        config.upsert_provider(ProviderConfig {
            id: "openai".into(),
            api_key_env: Some("OPENAI_API_KEY".into()),
            models: vec!["gpt-5".into()],
            ..Default::default()
        });
        config.mcp.insert(
            "github".into(),
            McpServerConfig {
                transport: Some("streamable-http".into()),
                url: Some("https://api.githubcopilot.com/mcp/".into()),
                auth: Some("oauth".into()),
                enabled: true,
                ..Default::default()
            },
        );
        let path = config.save(&dir).unwrap();
        assert!(path.ends_with("config.json"));

        let loaded = AppConfig::load(&dir).unwrap();
        assert_eq!(loaded, config);
        // Our own file also imports loosely back to itself.
        let imported = import_opencode_json(&path).unwrap();
        assert_eq!(imported.default_model, config.default_model);
        assert_eq!(imported.providers.len(), 1);
        assert_eq!(imported.mcp["github"].auth.as_deref(), Some("oauth"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn variant_stop_survives_import_save_and_resave() {
        // Round 304: importing a declared variant's
        // `stop`, then any later config re-save, used
        // to drop the sequences silently (the options
        // serialization omits them for listings).
        let dir = std::env::temp_dir().join(format!("boc-variant-stop-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("opencode.json");
        std::fs::write(
            &source,
            r#"{"provider":{"acme":{"name":"Acme","options":{"baseURL":"https://acme.example/v1"},"models":{"acme-1":{"variants":{"deep":{"reasoningEffort":"high","stop":["ENDMARK","STOPMARK"],"headers":{"X-Team":"sekrit-team"},"body":{"metadata":{"team":"sekrit-team"}}}}}}}}}"#,
        )
        .unwrap();
        let imported = import_opencode_json(&source).unwrap();
        let variant = imported.model_variant("acme", "acme-1", "deep").unwrap();
        assert_eq!(
            variant.options.stop_sequences.as_deref(),
            Some(["ENDMARK".to_string(), "STOPMARK".to_string()].as_slice())
        );
        // Save (as import does), load, re-save (as
        // `boc config set` does), load again: the
        // sequences are still there, in the file.
        let cfg_dir = dir.join("config");
        imported.save(&cfg_dir).unwrap();
        let loaded = AppConfig::load(&cfg_dir).unwrap();
        loaded.save(&cfg_dir).unwrap();
        let text = std::fs::read_to_string(cfg_dir.join("config.json")).unwrap();
        assert!(text.contains(r#""stop_sequences""#), "{text}");
        assert!(text.contains("ENDMARK"), "{text}");
        let reloaded = AppConfig::load(&cfg_dir).unwrap();
        let variant = reloaded.model_variant("acme", "acme-1", "deep").unwrap();
        assert_eq!(
            variant.options.validated_stop_sequences(),
            Some(vec!["ENDMARK".to_string(), "STOPMARK".to_string()])
        );
        // Round 313: variant headers/body survive
        // import + re-save too.
        assert_eq!(variant.headers.len(), 1);
        assert!(variant.body.contains_key("metadata"));
        // Inspection labels stay names-only.
        let report = inspect_config(&cfg_dir, &|_| None);
        let shown = serde_json::to_string(&report.config).unwrap();
        assert!(!shown.contains("ENDMARK"), "{shown}");
        assert!(!shown.contains("sekrit"), "{shown}");
        assert!(
            shown.contains("acme-1#deep body metadata; headers X-Team"),
            "{shown}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_persisted_variant_stop_is_named_not_echoed() {
        // Round 304: a hand-edited native config
        // bypasses the declaration parser; inspection
        // names provider/model/variant/field, never
        // the sequences, and application refuses them.
        let dir = std::env::temp_dir().join(format!("boc-variant-stop-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"providers":[{"id":"acme","models":["acme-1"],"model_variants":{"acme-1":[{"name":"deep","options":{"stop_sequences":["ENDMARK","ENDMARK"]},"headers":{"Authorization":"sekrit-auth"},"body":{"model":"sekrit-model"}}]}}]}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &|_| None);
        let joined = report.errors.join("\n");
        assert!(
            joined.contains(
                "provider \"acme\" model \"acme-1\" variant \"deep\" stop_sequences is invalid"
            ),
            "{joined}"
        );
        assert!(!joined.contains("ENDMARK"), "{joined}");
        // Round 313: reserved variant header/body
        // fields are named, never echoed.
        assert!(joined.contains("Authorization is reserved"), "{joined}");
        assert!(
            joined.contains("variant \"deep\": body.model is reserved"),
            "{joined}"
        );
        assert!(!joined.contains("sekrit"), "{joined}");
        let loaded = AppConfig::load(&dir).unwrap();
        let variant = loaded.model_variant("acme", "acme-1", "deep").unwrap();
        assert_eq!(variant.options.validated_stop_sequences(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upsert_replaces_by_id() {
        let mut config = AppConfig::default();
        config.upsert_provider(ProviderConfig {
            id: "a".into(),
            ..Default::default()
        });
        config.upsert_provider(ProviderConfig {
            id: "a".into(),
            name: Some("A2".into()),
            ..Default::default()
        });
        assert_eq!(config.providers.len(), 1);
        assert_eq!(config.provider("a").unwrap().name.as_deref(), Some("A2"));
    }

    #[test]
    fn mcp_oauth_config_round_trips_without_secrets() {
        let mut config = AppConfig::default();
        config.set_mcp_oauth(
            "github",
            McpOAuthConfig {
                client_id: Some("dyn-123".into()),
                issuer: Some("https://auth.example.com".into()),
                resource: Some("https://api.githubcopilot.com/mcp/".into()),
                scopes: vec!["read".into()],
                ..Default::default()
            },
        );
        assert_eq!(config.mcp["github"].auth.as_deref(), Some("oauth"));
        assert_eq!(
            config.mcp_oauth("github").unwrap().client_id.as_deref(),
            Some("dyn-123")
        );
        assert!(config.mcp_oauth("nope").is_none());

        let dir = std::env::temp_dir().join(format!("boc-config-oauth-{}", uuid::Uuid::new_v4()));
        let path = config.save(&dir).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("dyn-123"), "{text}");
        for forbidden in ["client_secret", "access_token", "refresh_token", "secret"] {
            assert!(
                !text.contains(forbidden),
                "config contains {forbidden}: {text}"
            );
        }
        assert_eq!(AppConfig::load(&dir).unwrap(), config);
        // Loose import of our own file keeps the oauth identifiers.
        let imported = import_opencode_json(&path).unwrap();
        assert_eq!(imported.mcp_oauth("github"), config.mcp_oauth("github"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_drops_oauth_secrets_from_opencode_shape() {
        // OpenCode stores clientSecret in config; we must not carry it.
        let config = import_opencode_str(
            r#"{"mcp":{"github":{"type":"remote","url":"https://api.githubcopilot.com/mcp/",
                "oauth":{"clientId":"abc","clientSecret":"do-not-keep","scope":"read write"}}}}"#,
        )
        .unwrap();
        let oauth = config.mcp_oauth("github").unwrap();
        assert_eq!(oauth.client_id.as_deref(), Some("abc"));
        assert_eq!(oauth.scopes, vec!["read", "write"]);
        let serialized = serde_json::to_string(&config).unwrap();
        assert!(!serialized.contains("do-not-keep"), "{serialized}");
        assert!(!serialized.contains("clientSecret"), "{serialized}");
    }

    #[test]
    fn oauth_signin_fields_carry_and_secret_never_serializes() {
        // Round 262: callback_port/redirect_uri/
        // auth_server_metadata_url/client_secret_env
        // round-trip; a literal client_secret is
        // read in memory, redacted in Debug, and
        // dropped by serialization/save/import.
        let mut config = AppConfig::default();
        config.set_mcp_oauth(
            "company",
            McpOAuthConfig {
                client_id: Some("cid-1".into()),
                callback_port: Some(19876),
                redirect_uri: Some("http://127.0.0.1:19876/callback".into()),
                auth_server_metadata_url: Some(
                    "https://auth.example/.well-known/oauth-authorization-server".into(),
                ),
                client_secret_env: Some("COMPANY_MCP_SECRET".into()),
                client_secret: Some("literal-secret-value".into()),
                ..Default::default()
            },
        );
        let oauth = config.mcp_oauth("company").unwrap();
        assert!(oauth.has_client_secret());
        assert!(!format!("{oauth:?}").contains("literal-secret-value"));
        assert!(!format!("{config:?}").contains("literal-secret-value"));
        let serialized = serde_json::to_string(&config).unwrap();
        assert!(!serialized.contains("literal-secret-value"), "{serialized}");
        assert!(!serialized.contains("client_secret\""), "{serialized}");
        assert!(serialized.contains("COMPANY_MCP_SECRET"), "{serialized}");
        assert!(serialized.contains("19876"), "{serialized}");
        // Save/load round-trips the carried fields and
        // drops the literal secret for good.
        let dir = std::env::temp_dir().join(format!("boc-cfg-oauth262-{}", uuid::Uuid::new_v4()));
        let path = config.save(&dir).unwrap();
        let loaded = AppConfig::load(&dir).unwrap();
        let oauth = loaded.mcp_oauth("company").unwrap();
        assert_eq!(oauth.callback_port, Some(19876));
        assert_eq!(
            oauth.client_secret_env.as_deref(),
            Some("COMPANY_MCP_SECRET")
        );
        assert!(oauth.client_secret.is_none());
        let imported = import_opencode_json(&path).unwrap();
        assert_eq!(
            imported.mcp_oauth("company").unwrap().callback_port,
            Some(19876)
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn import_oauth_signin_fields_env_secret_only() {
        // Round 262: importing the v2 OAuth sign-in
        // fields keeps callback_port/redirect_uri/
        // auth_server_metadata_url; a literal
        // client_secret is never copied, an
        // `{env:NAME}` one carries as the env name.
        let config = import_opencode_str(
            r#"{"mcp":{"servers":{"company":{"type":"remote",
                "url":"https://mcp.example/company",
                "oauth":{"client_id":"cid-1","callback_port":19876,
                         "redirect_uri":"http://127.0.0.1:19876/callback",
                         "auth_server_metadata_url":"https://auth.example/.well-known/oauth-authorization-server",
                         "client_secret":"{env:COMPANY_MCP_SECRET}"}}}}}"#,
        )
        .unwrap();
        let oauth = config.mcp_oauth("company").unwrap();
        assert_eq!(oauth.callback_port, Some(19876));
        assert_eq!(
            oauth.redirect_uri.as_deref(),
            Some("http://127.0.0.1:19876/callback")
        );
        assert_eq!(
            oauth.client_secret_env.as_deref(),
            Some("COMPANY_MCP_SECRET")
        );
        assert!(oauth.client_secret.is_none());

        let literal = import_opencode_str(
            r#"{"mcp":{"company":{"type":"remote","url":"https://mcp.example/company",
                "oauth":{"client_secret":"do-not-keep"}}}}"#,
        )
        .unwrap();
        let oauth = literal.mcp_oauth("company").unwrap();
        assert!(!oauth.has_client_secret());
        assert!(oauth.client_secret_env.is_none());
        let serialized = serde_json::to_string(&literal).unwrap();
        assert!(!serialized.contains("do-not-keep"), "{serialized}");
    }

    #[test]
    fn inspect_oauth_signin_fields_presence_and_literal_warning() {
        // Round 262: inspection reports the sign-in
        // fields by port/presence only and warns on a
        // literal client_secret without showing it.
        let dir = std::env::temp_dir().join(format!("boc-cfg-oauthinsp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"mcp":{"company":{"type":"remote","url":"https://mcp.example/company",
                "auth":"oauth","enabled":true,
                "oauth":{"client_id":"cid-1","callback_port":19876,
                         "redirect_uri":"http://127.0.0.1:19876/callback",
                         "client_secret":"literal-secret-value"}}}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &|_| None);
        let text = serde_json::to_string(&report).unwrap();
        assert!(!text.contains("literal-secret-value"), "{text}");
        assert!(!text.contains("127.0.0.1:19876/callback"), "{text}");
        let summary = &report.config.unwrap().mcp[0];
        let oauth = summary.oauth.as_ref().unwrap();
        assert_eq!(oauth.callback_port, Some(19876));
        assert!(oauth.has_redirect_uri);
        assert!(oauth.has_client_secret);
        assert!(
            report.warnings.iter().any(|w| w.contains("client_secret")),
            "{:?}",
            report.warnings
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn enable_project_tools_round_trips_get_set_and_env_override() {
        // Round 371: same trust opt-in contract as hooks.
        assert!(!AppConfig::default().enable_project_tools);
        let dir = std::env::temp_dir().join(format!("boc-cfg-tools-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let env = |_: &str| None;
        let edit = edit_config(
            &dir,
            "set",
            "enable_project_tools",
            Some("true"),
            false,
            &env,
        )
        .unwrap();
        assert!(edit.changed);
        assert!(AppConfig::load(&dir).unwrap().enable_project_tools);
        let got = get_config_value(&dir, "enable_project_tools", &env).unwrap();
        assert_eq!(got.value, Value::Bool(true));
        assert_eq!(got.source, "config");
        let env_on = |name: &str| {
            (name == crate::custom_tools::ENABLE_PROJECT_TOOLS_ENV).then(|| "off".to_string())
        };
        let got = get_config_value(&dir, "enable_project_tools", &env_on).unwrap();
        assert_eq!(got.value, Value::Bool(false));
        assert_eq!(got.source, "env");
        let report = inspect_config(&dir, &env_on);
        assert_eq!(report.environment.project_tools_effective, Some(false));
        assert!(report.config.unwrap().enable_project_tools);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn enable_project_hooks_round_trips_and_defaults_off() {
        assert!(!AppConfig::default().enable_project_hooks);
        let dir = std::env::temp_dir().join(format!("boc-cfg-hooks-{}", uuid::Uuid::new_v4()));
        let config = AppConfig {
            enable_project_hooks: true,
            ..Default::default()
        };
        config.save(&dir).unwrap();
        assert!(AppConfig::load(&dir).unwrap().enable_project_hooks);
        // Setting false stores nothing (the default).
        let edit = edit_config(
            &dir,
            "set",
            "enable_project_hooks",
            Some("false"),
            false,
            &|_| None,
        )
        .unwrap();
        assert!(edit.written);
        assert_eq!(edit.new_value, Some(Value::Bool(false)));
        let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(!text.contains("enable_project_hooks"), "{text}");
        assert!(!AppConfig::load(&dir).unwrap().enable_project_hooks);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn close_to_tray_round_trips_and_defaults_off() {
        assert!(!AppConfig::default().close_to_tray);
        let dir = std::env::temp_dir().join(format!("boc-cfg-tray-{}", uuid::Uuid::new_v4()));
        let config = AppConfig {
            close_to_tray: true,
            ..Default::default()
        };
        config.save(&dir).unwrap();
        assert!(AppConfig::load(&dir).unwrap().close_to_tray);
        let got = get_config_value(&dir, "close_to_tray", &|_| None).unwrap();
        assert_eq!(got.value, Value::Bool(true));
        assert_eq!(got.source, "config");
        let edit = edit_config(&dir, "set", "close_to_tray", Some("false"), false, &|_| {
            None
        })
        .unwrap();
        assert!(edit.written);
        let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(!text.contains("close_to_tray"), "{text}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unknown_keys_named_with_suggestions_at_every_level() {
        let raw = serde_json::json!({
            "defualt_model": "x/y",
            "providers": [{"id": "acme", "baseUrl": "https://acme.example/v1"}],
            "mcp": {"docs": {"type": "remote", "url": "https://mcp.example/docs",
                             "oauth": {"clientId": "cid"}}},
            "model_pricing": {"acme/a1": {"input": 1.0}}
        });
        let unknown = unknown_config_keys(&raw);
        let named: Vec<(&str, &str)> = unknown
            .iter()
            .map(|k| (k.path.as_str(), k.key.as_str()))
            .collect();
        assert!(
            named.contains(&("(top level)", "defualt_model")),
            "{named:?}"
        );
        assert!(named.contains(&("providers[0]", "baseUrl")), "{named:?}");
        assert!(named.contains(&("mcp.docs.oauth", "clientId")), "{named:?}");
        assert!(
            named.contains(&("model_pricing.acme/a1", "input")),
            "{named:?}"
        );
        let typo = unknown.iter().find(|k| k.key == "defualt_model").unwrap();
        assert_eq!(typo.suggestion.as_deref(), Some("default_model"));
        // Known keys at every level name nothing.
        let clean = serde_json::json!({
            "default_model": "acme/a1",
            "providers": [{"id": "acme", "base_url": "https://acme.example/v1",
                           "disabled_models": ["a-old"]}],
            "mcp": {"docs": {"type": "remote", "oauth": {"client_id": "cid"}}},
            "model_pricing": {"acme/a1": {"input_per_million": 1.0}}
        });
        assert!(unknown_config_keys(&clean).is_empty());
    }

    #[test]
    fn inspect_redacts_secrets_and_reports_env_overrides() {
        let dir = std::env::temp_dir().join(format!("boc-cfg-insp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"enable_project_hooks":false,
                "update_url":"https://user:p4ss@updates.example/feed?key=QUERYSECRET",
                "providers":[{"id":"acme","base_url":"https://acme.example/v1",
                              "api_key":"literal-secret-value",
                              "api_key_env":"ACME_KEY","models":["a1"]}],
                "mcp":{"docs":{"type":"remote","url":"https://mcp.example/docs",
                               "enabled":true}}}"#,
        )
        .unwrap();
        let env = |name: &str| match name {
            crate::hooks::ENABLE_PROJECT_HOOKS_ENV => Some("true".to_string()),
            "ACME_KEY" => Some("env-secret".to_string()),
            _ => None,
        };
        let report = inspect_config(&dir, &env);
        let text = serde_json::to_string(&report).unwrap();
        for secret in ["literal-secret-value", "p4ss", "QUERYSECRET", "env-secret"] {
            assert!(!text.contains(secret), "echoed {secret}: {text}");
        }
        assert_eq!(report.environment.project_hooks_env_override, Some(true));
        assert_eq!(report.environment.project_hooks_effective, Some(true));
        let provider = &report.config.as_ref().unwrap().providers[0];
        assert!(provider.has_literal_api_key);
        assert_eq!(provider.api_key_env_set, Some(true));
        assert!(
            report.warnings.iter().any(|w| w.contains("plain text")),
            "{:?}",
            report.warnings
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn inspect_missing_empty_and_broken_files_create_nothing() {
        let dir = std::env::temp_dir().join(format!("boc-cfg-missing-{}", uuid::Uuid::new_v4()));
        let report = inspect_config(&dir, &|_| None);
        assert!(!report.exists);
        assert!(report.parse_ok);
        assert!(report.config.is_some());
        assert!(!dir.exists(), "inspection created the config dir");

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), "  \n").unwrap();
        let report = inspect_config(&dir, &|_| None);
        assert!(report.exists && report.empty && report.parse_ok);
        assert!(report.config.is_some());

        std::fs::write(dir.join("config.json"), "{\"default_model\":").unwrap();
        let report = inspect_config(&dir, &|_| None);
        assert!(!report.parse_ok);
        assert!(report.config.is_none());
        assert!(!report.errors.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn get_reports_effective_value_source_and_redaction() {
        let dir = std::env::temp_dir().join(format!("boc-cfg-get-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"default_model":"acme/a1","enable_project_hooks":false,
                "update_url":"https://user:p4ss@updates.example/feed"}"#,
        )
        .unwrap();
        let no_env = |_: &str| None;
        let got = get_config_value(&dir, "default_model", &no_env).unwrap();
        assert!(got.set && got.present_in_file);
        assert_eq!(got.source, "config");
        assert_eq!(got.value, serde_json::json!("acme/a1"));
        // Unset key: nothing in force.
        let got = get_config_value(&dir, "small_model", &no_env).unwrap();
        assert!(!got.set && !got.present_in_file);
        assert_eq!(got.source, "none");
        assert_eq!(got.value, Value::Null);
        // Env override wins and reports the file value.
        let env = |name: &str| {
            (name == crate::hooks::ENABLE_PROJECT_HOOKS_ENV).then(|| "true".to_string())
        };
        let got = get_config_value(&dir, "enable_project_hooks", &env).unwrap();
        assert_eq!(got.value, Value::Bool(true));
        assert_eq!(got.source, "env");
        assert_eq!(got.file_value, Some(Value::Bool(false)));
        // update_url is redacted.
        let got = get_config_value(&dir, "update_url", &no_env).unwrap();
        let text = got.value.to_string();
        assert!(!text.contains("p4ss"), "{text}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn get_refuses_unknown_keys_and_broken_files_without_echoing() {
        let dir = std::env::temp_dir().join(format!("boc-cfg-geterr-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"defualt_model":"literal-secret-value"}"#,
        )
        .unwrap();
        let err = get_config_value(&dir, "defualt_model", &|_| None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown config key"), "{err}");
        assert!(err.contains("default_model"), "{err}");
        assert!(!err.contains("literal-secret-value"), "{err}");

        std::fs::write(dir.join("config.json"), "{\"default_model\":").unwrap();
        let err = get_config_value(&dir, "default_model", &|_| None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("validate"), "{err}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn edit_set_preserves_unknown_keys_and_secrets_in_file_only() {
        let dir = std::env::temp_dir().join(format!("boc-cfg-edit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"defualt_model":"literal-secret-value",
                "providers":[{"id":"acme","api_key":"literal-secret-value"}]}"#,
        )
        .unwrap();
        let edit = edit_config(
            &dir,
            "set",
            "default_model",
            Some("acme/a1"),
            false,
            &|_| None,
        )
        .unwrap();
        assert!(edit.written && edit.changed);
        assert!(
            edit.unknown_keys.iter().any(|k| k.key == "defualt_model"),
            "{:?}",
            edit.unknown_keys
        );
        let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(text.contains("defualt_model"), "{text}");
        assert!(text.contains("literal-secret-value"), "{text}");
        assert!(text.contains("acme/a1"), "{text}");
        // The edit report itself never carries the secret.
        let report = serde_json::to_string(&edit).unwrap();
        assert!(!report.contains("literal-secret-value"), "{report}");
        // Dry run writes nothing.
        let before = std::fs::read_to_string(dir.join("config.json")).unwrap();
        let edit = edit_config(&dir, "set", "default_model", Some("acme/a2"), true, &|_| {
            None
        })
        .unwrap();
        assert!(edit.dry_run && !edit.written);
        assert_eq!(
            std::fs::read_to_string(dir.join("config.json")).unwrap(),
            before
        );
        // Unsetting the unknown typo removes it, value unshown.
        let edit = edit_config(&dir, "unset", "defualt_model", None, false, &|_| None).unwrap();
        assert!(edit.written && edit.previous_present);
        assert_eq!(edit.previous_value, None);
        let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(!text.contains("defualt_model"), "{text}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn edit_validates_values_and_refuses_unsafe_keys() {
        let dir = std::env::temp_dir().join(format!("boc-cfg-editval-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        for (key, value) in [
            ("temperature", "9"),
            ("temperature", "warm"),
            ("top_p", "2"),
            ("default_model", "no-slash-secret"),
            ("enable_project_hooks", "maybe"),
            ("update_url", "ftp://updates.example/feed"),
        ] {
            let _err = edit_config(&dir, "set", key, Some(value), false, &no_env)
                .unwrap_err()
                .to_string();
        }
        // Structured and unknown keys refuse by name.
        for key in ["providers", "mcp", "api_key", "defualt_model"] {
            let err = edit_config(&dir, "set", key, Some("x"), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(err.contains(key), "{key}: {err}");
        }
        // Nothing was created by the refusals.
        assert!(!dir.join("config.json").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn edit_refuses_broken_existing_file_untouched() {
        let dir = std::env::temp_dir().join(format!("boc-cfg-editbroken-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        for broken in ["{\"default_model\":", "[1,2]", "{\"temperature\":\"warm\"}"] {
            std::fs::write(dir.join("config.json"), broken).unwrap();
            let err = edit_config(
                &dir,
                "set",
                "default_model",
                Some("acme/a1"),
                false,
                &|_| None,
            )
            .unwrap_err()
            .to_string();
            assert!(err.contains("nothing was changed"), "{broken}: {err}");
            assert_eq!(
                std::fs::read_to_string(dir.join("config.json")).unwrap(),
                broken
            );
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sampling_config_keys_set_unset_inspect_and_refuse() {
        let dir = std::env::temp_dir().join(format!("boc-cfg-sampling-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        for (key, value) in [
            ("temperature", "0.2"),
            ("top_p", "0.9"),
            ("top_k", "40"),
            ("min_p", "0.05"),
            ("frequency_penalty", "0.5"),
            ("presence_penalty", "-0.5"),
            ("max_output_tokens", "4096"),
            ("seed", "42"),
            ("reasoning_effort", "high"),
            ("parallel_tool_calls", "false"),
            ("response_format", "json"),
            ("tool_choice", "auto"),
        ] {
            let edit = edit_config(&dir, "set", key, Some(value), false, &no_env)
                .unwrap_or_else(|err| panic!("set {key}={value}: {err}"));
            assert!(edit.written, "set {key}");
            let got = get_config_value(&dir, key, &no_env).unwrap();
            assert!(got.set && got.present_in_file, "get {key}");
        }
        let edit = edit_config(
            &dir,
            "set",
            "stop_sequences",
            Some(r#"["END"]"#),
            false,
            &no_env,
        )
        .unwrap();
        assert!(edit.written);
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert!(report.ok, "{:?}", report.errors);
        // Out-of-range values refuse without echoing.
        for (key, value) in [
            ("temperature", "2.5"),
            ("top_k", "0"),
            ("max_output_tokens", "0"),
            ("reasoning_effort", "extreme-secret"),
            ("stop_sequences", "[]"),
            ("response_format", "yaml"),
        ] {
            let _err = edit_config(&dir, "set", key, Some(value), false, &no_env)
                .unwrap_err()
                .to_string();
        }
        // Unset removes the key.
        let edit = edit_config(&dir, "unset", "temperature", None, false, &no_env).unwrap();
        assert!(edit.written);
        let got = get_config_value(&dir, "temperature", &no_env).unwrap();
        assert!(!got.set && !got.present_in_file);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn native_v2_provider_entry_imports() {
        // Round 295: importing a native V2 provider
        // entry keeps its endpoint/key env/disabled
        // models instead of an endpoint-less shell.
        let config = import_opencode_str(
            r#"{"providers":{
              "acme":{"name":"Acme",
                "package":"@opencode/ai/providers/openai-compatible",
                "env":["ACME_API_KEY","ACME_FALLBACK"],
                "options":{"baseURL":"https://old.example/v1",
                           "timeout":111111,"headerTimeout":222222,
                           "setCacheKey":false},
                "settings":{"baseURL":"https://llm.acme.example/v1",
                            "timeout":600000,"chunkTimeout":false,
                            "setCacheKey":true},
                "body":{"provider":{"order":["acme"]},
                        "model":"sekrit-model"},
                "models":{"a1":{"modelID":"wire-a1","headers":{"X-Team":"blue","Host":"evil.example"},
                                "body":{"metadata":{"team":"a"},
                                        "messages":[]}},
                          "a-old":{"disabled":true},
                          "a-dep":{"status":"deprecated"}}},
              "beta":{"api":"https://beta.example/v1",
                "settings":{"apiKey":"{env:BETA_KEY}"},
                "models":{"b1":{}}}
            }}"#,
        )
        .unwrap();
        let acme = config.provider("acme").unwrap();
        assert_eq!(
            acme.base_url.as_deref(),
            Some("https://llm.acme.example/v1")
        );
        assert_eq!(acme.api_key_env.as_deref(), Some("ACME_API_KEY"));
        // Round 299: import carries the fallback chain.
        assert_eq!(
            acme.api_key_env_fallbacks,
            vec!["ACME_FALLBACK".to_string()]
        );
        assert_eq!(acme.models, vec!["a1"]);
        assert_eq!(acme.disabled_models, vec!["a-dep", "a-old"]);
        // Round 309: import carries timeouts, valid
        // V2 settings winning field-for-field.
        assert_eq!(
            acme.timeouts.timeout,
            Some(crate::provider::ProviderTimeout::Ms(600000))
        );
        assert_eq!(
            acme.timeouts.header_timeout,
            Some(crate::provider::ProviderTimeout::Ms(222222))
        );
        assert_eq!(
            acme.timeouts.chunk_timeout,
            Some(crate::provider::ProviderTimeout::Disabled)
        );
        // Round 310: import carries setCacheKey,
        // valid V2 settings winning over v1.
        assert_eq!(acme.set_cache_key, Some(true));
        // Round 311: import carries sanitized
        // `body` fields; the reserved model field
        // drops and its value never surfaces.
        assert_eq!(acme.body["provider"]["order"][0], "acme");
        assert!(!acme.body.contains_key("model"));
        assert!(!format!("{acme:?}").contains("sekrit-model"));
        let beta = config.provider("beta").unwrap();
        assert_eq!(beta.base_url.as_deref(), Some("https://beta.example/v1"));
        assert_eq!(beta.api_key, None);
        assert_eq!(beta.api_key_env.as_deref(), Some("BETA_KEY"));
        // Round-trip: disabled_models is a known key,
        // not an unknown-key warning.
        let raw = serde_json::to_value(&config).unwrap();
        let unknown = unknown_config_keys(&raw);
        assert!(
            unknown.iter().all(|k| k.key != "disabled_models"),
            "{unknown:?}"
        );
        // Round 309: timeouts is a known key too,
        // and the summary carries it.
        assert!(unknown.iter().all(|k| k.key != "timeouts"), "{unknown:?}");
        // Round 310: set_cache_key is a known key
        // too, and the summary carries it.
        assert!(
            unknown.iter().all(|k| k.key != "set_cache_key"),
            "{unknown:?}"
        );
        let (effective, _, _) = summarize(&config, &|_| None);
        let summary = effective.providers.iter().find(|p| p.id == "acme").unwrap();
        assert_eq!(summary.disabled_models, vec!["a-dep", "a-old"]);
        assert_eq!(summary.timeouts, acme.timeouts);
        assert_eq!(summary.set_cache_key, Some(true));
        // Round 311: body is a known key and the
        // summary carries field names only.
        assert!(unknown.iter().all(|k| k.key != "body"), "{unknown:?}");
        assert_eq!(summary.body_keys, vec!["provider".to_string()]);
        // Round 312: import carries per-model
        // headers/body sanitized (reserved Host /
        // messages drop), native round-trip is a
        // known key, summary labels names only.
        let a1 = &acme.model_request["a1"];
        assert_eq!(a1.headers.get("X-Team").map(String::as_str), Some("blue"));
        assert!(!a1.headers.contains_key("Host"));
        assert_eq!(a1.body["metadata"]["team"], "a");
        assert!(!a1.body.contains_key("messages"));
        assert!(
            unknown.iter().all(|k| k.key != "model_request"),
            "{unknown:?}"
        );
        assert_eq!(
            summary.model_request,
            vec!["a1 body metadata; headers X-Team".to_string()]
        );
        // Round 314: import carries `modelID` as a
        // native alias, round-trips as a known key,
        // and the summary labels alias -> wire.
        assert_eq!(
            acme.model_wire_ids.get("a1").map(String::as_str),
            Some("wire-a1")
        );
        assert!(
            unknown.iter().all(|k| k.key != "model_wire_ids"),
            "{unknown:?}"
        );
        assert_eq!(summary.model_wire_ids, vec!["a1 -> wire-a1".to_string()]);
        // A hand-edited unusable pair is an
        // inspection error and labels nothing.
        let mut bad = AppConfig::default();
        bad.providers.push(ProviderConfig {
            id: "acme".to_string(),
            model_wire_ids: [("a1".to_string(), "sekrit wire".to_string())]
                .into_iter()
                .collect(),
            ..Default::default()
        });
        let (bad_effective, bad_errors, _) = summarize(&bad, &|_| None);
        assert!(
            bad_errors
                .iter()
                .any(|error| error.contains("model_wire_ids")),
            "{bad_errors:?}"
        );
        assert!(!format!("{bad_errors:?}").contains("sekrit"));
        assert!(bad_effective.providers[0].model_wire_ids.is_empty());
    }

    #[test]
    fn provider_lists_and_mcp_headers_timeout_import_and_inspect() {
        // Round 227: disabled wins over allowlist.
        let mut config = AppConfig {
            disabled_providers: vec!["acme".into()],
            enabled_providers: Some(vec!["acme".into(), "inferway".into()]),
            ..Default::default()
        };
        assert!(!config.provider_enabled("acme"));
        assert!(config.provider_enabled("inferway"));
        assert!(!config.provider_enabled("openrouter"));
        config.enabled_providers = None;
        assert!(config.provider_enabled("openrouter"));

        // Import carries lists + MCP headers/timeout,
        // dropping unusable entries and reserved
        // headers, never echoing values in summaries.
        let imported = import_opencode_str(
            r#"{"disabled_providers":["openrouter","bad id!","openrouter"],
                "enabled_providers":["inferway","acme"],
                "mcp":{"docs":{"type":"remote","url":"https://mcp.example/docs",
                               "headers":{"X-Team":"blue","Host":"evil.example"},
                               "timeout":5000},
                       "slow":{"type":"local","command":["slow-server"],"timeout":50}}}"#,
        )
        .unwrap();
        assert_eq!(imported.disabled_providers, vec!["openrouter"]);
        assert_eq!(
            imported.enabled_providers.as_deref(),
            Some(&["inferway".to_string(), "acme".to_string()][..])
        );
        let docs = &imported.mcp["docs"];
        assert_eq!(docs.timeout_ms, Some(5000));
        assert_eq!(docs.headers.get("X-Team").map(String::as_str), Some("blue"));
        assert!(!docs.headers.contains_key("Host"));
        assert_eq!(imported.mcp["slow"].timeout_ms, None);

        // Inspection: known keys, names only.
        let dir = std::env::temp_dir().join(format!("boc-cfg227-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        imported.save(&dir).unwrap();
        let report = inspect_config(&dir, &|_| None);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let effective = report.config.unwrap();
        assert_eq!(effective.disabled_providers, vec!["openrouter"]);
        assert_eq!(effective.mcp[0].headers, vec!["X-Team"]);
        assert_eq!(effective.mcp[0].timeout_ms, Some(5000));
        let text = serde_json::to_string(&effective).unwrap();
        assert!(!text.contains("blue"), "{text}");
        let got = get_config_value(&dir, "disabled_providers", &|_| None).unwrap();
        assert_eq!(got.value, serde_json::json!(["openrouter"]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_v2_server_fields_load_import_inspect_round_trip() {
        // Round 261: `disabled`/`oauth: false`/
        // `cwd`/`environment`/`protocol`/
        // `codemode`/`pool` + command array in
        // user config.json load (oauth:false used
        // to fail the whole load), import carries
        // them, inspection knows the keys and
        // shows names/presence only, and a save
        // round-trips them.
        let dir = std::env::temp_dir().join(format!("boc-cfg261-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"mcp":{
              "off":{"type":"remote","url":"https://mcp.example/off",
                     "disabled":true,"oauth":false,
                     "headers":{"Authorization":"Bearer header-secret"},
                     "protocol":"legacy","codemode":false,"pool":true},
              "local":{"type":"local","command":["my-server","--flag"],
                       "cwd":"sub","environment":{"API_KEY":"env-secret"}}
            }}"#,
        )
        .unwrap();
        let config = AppConfig::load(&dir).unwrap();
        let off = &config.mcp["off"];
        assert!(!off.effective_enabled());
        assert!(off.oauth_disabled);
        assert_eq!(off.protocol.as_deref(), Some("legacy"));
        assert_eq!(off.pool, Some(true));
        let local = &config.mcp["local"];
        assert_eq!(local.command.as_deref(), Some("my-server"));
        assert_eq!(local.args, vec!["--flag"]);
        assert_eq!(local.cwd.as_deref(), Some("sub"));
        assert_eq!(
            local.env.get("API_KEY").map(String::as_str),
            Some("env-secret")
        );

        let report = inspect_config(&dir, &|_| None);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        assert!(report.ok, "{:?}", report.errors);
        let effective = report.config.unwrap();
        let off_summary = effective.mcp.iter().find(|m| m.id == "off").unwrap();
        assert!(!off_summary.enabled && off_summary.oauth_disabled);
        let local_summary = effective.mcp.iter().find(|m| m.id == "local").unwrap();
        assert_eq!(local_summary.cwd.as_deref(), Some("sub"));
        assert_eq!(local_summary.env, vec!["API_KEY"]);
        let text = serde_json::to_string(&effective).unwrap();
        assert!(!text.contains("header-secret"), "{text}");
        assert!(!text.contains("env-secret"), "{text}");

        // Save round-trips the v2 spellings.
        config.save(&dir).unwrap();
        let saved = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(saved.contains("\"oauth\": false"), "{saved}");
        assert!(saved.contains("\"disabled\": true"), "{saved}");
        assert_eq!(AppConfig::load(&dir).unwrap(), config);
        let _ = std::fs::remove_dir_all(&dir);

        // Import carries the same fields.
        let imported = import_opencode_str(
            r#"{"mcp":{"servers":{
              "off":{"type":"remote","url":"https://mcp.example/off",
                     "disabled":true,"oauth":false,"pool":true},
              "local":{"type":"local","command":["my-server"],
                       "cwd":"sub","environment":{"API_KEY":"env-secret"},
                       "protocol":"auto","codemode":true}
            }}}"#,
        )
        .unwrap();
        assert!(!imported.mcp["off"].effective_enabled());
        assert!(imported.mcp["off"].oauth_disabled);
        assert_eq!(imported.mcp["local"].cwd.as_deref(), Some("sub"));
        assert_eq!(imported.mcp["local"].codemode, Some(true));
        assert_eq!(
            imported.mcp["local"].env.get("API_KEY").map(String::as_str),
            Some("env-secret")
        );
    }

    #[test]
    fn update_known_get_inspect_set_import() {
        // Round 239: `update`/`autoupdate` are
        // known keys; get/inspect show a usable
        // mode and redact an unusable value to
        // "invalid"; set validates both spellings
        // (refused values are not echoed); import
        // carries both raw.
        let dir = std::env::temp_dir().join(format!("boc-cfg-update-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"update":"sekrit-mode","autoupdate":false}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let effective = report.config.unwrap();
        assert_eq!(effective.update, Some(serde_json::json!("invalid")));
        assert_eq!(effective.autoupdate, Some(serde_json::json!(false)));
        assert!(
            report.warnings.iter().any(|w| w.contains("update is not")),
            "{:?}",
            report.warnings
        );
        assert!(!report.warnings.join(" ").contains("sekrit"));
        let got = get_config_value(&dir, "autoupdate", &no_env).unwrap();
        assert!(got.set);
        assert_eq!(got.value, serde_json::json!(false));
        let edit = edit_config(&dir, "set", "update", Some("disable"), false, &no_env).unwrap();
        assert!(edit.written);
        assert_eq!(edit.previous_value, Some(serde_json::json!("invalid")));
        assert_eq!(edit.new_value, Some(serde_json::json!("disable")));
        let edit = edit_config(&dir, "set", "autoupdate", Some("notify"), false, &no_env).unwrap();
        assert_eq!(edit.new_value, Some(serde_json::json!("notify")));
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(raw["update"], serde_json::json!("disable"));
        assert_eq!(raw["autoupdate"], serde_json::json!("notify"));
        for (key, value) in [("update", "sekrit"), ("autoupdate", "sekrit")] {
            let err = edit_config(&dir, "set", key, Some(value), false, &no_env)
                .unwrap_err()
                .to_string();
            assert!(!err.contains("sekrit"), "{err}");
        }
        let imported = import_opencode_str(r#"{"update":"auto","autoupdate":true}"#).unwrap();
        assert_eq!(imported.update, Some(serde_json::json!("auto")));
        assert_eq!(imported.autoupdate, Some(serde_json::json!(true)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn policies_known_get_inspect_import_and_complex_refusal() {
        // Round 240: `policies`/`experimental` are
        // known keys; get/inspect show counts only
        // (resource patterns never shown);
        // wholesale set/unset refuses; import
        // carries both raw; a provider.use deny in
        // the file itself refuses that provider.
        let dir = std::env::temp_dir().join(format!("boc-cfg-policies-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let no_env = |_: &str| None;
        std::fs::write(
            dir.join("config.json"),
            r#"{"policies":[{"action":"provider.use","resource":"sekrit-provider","effect":"deny"}],"experimental":{"policies":[{"action":"mcp.use","resource":"docs","effect":"deny"}],"todo":true}}"#,
        )
        .unwrap();
        let report = inspect_config(&dir, &no_env);
        assert!(report.unknown_keys.is_empty(), "{:?}", report.unknown_keys);
        let effective = report.config.unwrap();
        let shown = serde_json::to_string(&effective.policies).unwrap();
        assert!(shown.contains("provider.use"), "{shown}");
        assert!(!shown.contains("sekrit"), "{shown}");
        let shown = serde_json::to_string(&effective.experimental).unwrap();
        assert!(shown.contains("todo"), "{shown}");
        // Round 293: a usable
        // experimental.subagent_depth shows as
        // itself, not an other key; an unusable
        // one shows "invalid" un-echoed.
        let mut warnings = Vec::new();
        let shown = policies_display_value(
            "experimental",
            &serde_json::json!({"subagent_depth": 0, "todo": true}),
            &mut warnings,
        );
        assert_eq!(shown["subagent_depth"], serde_json::json!(0));
        assert!(shown["other_keys"].to_string().contains("todo"));
        let shown = policies_display_value(
            "experimental",
            &serde_json::json!({"subagent_depth": "{env:SEKRET}"}),
            &mut warnings,
        );
        assert_eq!(shown["subagent_depth"], serde_json::json!("invalid"));
        assert!(!warnings.join(" ").contains("SEKRET"));
        let got = get_config_value(&dir, "policies", &no_env).unwrap();
        assert!(got.set);
        assert!(!serde_json::to_string(&got.value)
            .unwrap()
            .contains("sekrit"));
        for action in ["set", "unset"] {
            for key in ["policies", "experimental"] {
                let err = edit_config(&dir, action, key, Some("[]"), false, &no_env)
                    .unwrap_err()
                    .to_string();
                assert!(err.contains("structured"), "{err}");
            }
        }
        let imported = import_opencode_str(
            r#"{"policies":[{"action":"provider.use","resource":"openai","effect":"deny"}],"experimental":{"policies":[]}}"#,
        )
        .unwrap();
        assert!(imported.policies.is_some());
        assert!(imported.experimental.is_some());
        assert!(imported.provider_disabled_reason("openai").is_some());
        assert!(imported.provider_disabled_reason("anthropic").is_none());
        let imported = import_opencode_str(r#"{"policies":false,"experimental":[]}"#).unwrap();
        assert_eq!(imported.policies, None);
        assert_eq!(imported.experimental, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn provider_base_url_validation_matches_the_runtime_endpoint_rules() {
        // R10-02: config validation used a looser, duplicated URL validator
        // than the runtime provider client. `*.localhost` was rejected even
        // though the runtime allows it, while query strings were accepted
        // even though the runtime refuses them.
        let with_url = |url: &str| {
            let mut config = AppConfig::default();
            config.providers.push(ProviderConfig {
                id: "dev".to_string(),
                base_url: Some(url.to_string()),
                ..Default::default()
            });
            config
        };
        let (_, errors, _) = summarize(&with_url("http://dev.localhost:11434/v1"), &|_| None);
        assert!(
            errors.is_empty(),
            "dev.localhost must be accepted: {errors:?}"
        );
        let (_, errors, _) = summarize(
            &with_url("https://api.example.com/v1?token=SECRET-XYZ"),
            &|_| None,
        );
        assert!(
            errors.iter().any(|e| e.contains("query string")),
            "query URL must be refused: {errors:?}"
        );
        assert!(
            errors.iter().all(|e| !e.contains("SECRET-XYZ")),
            "the URL/query must not be echoed: {errors:?}"
        );
    }
}
