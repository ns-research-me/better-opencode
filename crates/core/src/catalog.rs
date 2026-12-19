//! Models.dev provider catalog (round 267, parity
//! rows 7/9): read-only browsing of the public
//! catalog OpenCode uses for its 75+ providers,
//! behind `boc models --catalog`.
//!
//! Honest scope: this fetches `https://models.dev/api.json`
//! only when the user explicitly asks (`--catalog`),
//! sends no API key and no config, and installs
//! nothing. A catalog entry is *discovery data* —
//! name, endpoint, env-var names, pricing, limits,
//! modalities, capability flags — not a configured
//! provider: chatting still needs a preset or a
//! config provider the user chose, so a catalog
//! endpoint can never silently receive conversation
//! content or a key. Round 268 adds the same
//! read-only browsing to the desktop (an explicit
//! Fetch button in the catalog modal; opening the
//! modal, typing a search or picking a slash
//! command fetches nothing).
//!
//! The document is remote input, so parsing is
//! defensive: provider/model counts and string
//! lengths are capped, control characters are
//! stripped from every displayed string (a catalog
//! name must not inject terminal escapes), `api` /
//! `doc` URLs survive only as credential-free
//! `https` URLs with query/fragment removed, and
//! `env` entries survive only as valid env-var
//! names. Unknown fields are ignored; a field of
//! the wrong type reads as absent, never guessed.
//! `free` means exactly "the catalog prices both
//! input and output at $0 per million" — a promo or
//! a provider-side limit can still apply, and the
//! listing says so.

use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

/// The public Models.dev v1 catalog (provider-keyed
/// object; specialized model types omitted).
pub const MODELS_DEV_API_URL: &str = "https://models.dev/api.json";
/// Hard cap on the fetched document. The live
/// catalog is a few MiB; anything far beyond that
/// is not the catalog.
pub const MAX_CATALOG_BYTES: usize = 16 * 1024 * 1024;
const MAX_PROVIDERS: usize = 1_000;
const MAX_MODELS_PER_PROVIDER: usize = 5_000;
const MAX_ENV_PER_PROVIDER: usize = 16;
const MAX_MODALITIES: usize = 16;
const MAX_STRING_CHARS: usize = 200;

/// One catalog model, as published (absent facts
/// stay `None`, never invented).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
    /// Canonical lab/model id when the provider
    /// entry derives from a base model.
    pub canonical_model_id: Option<String>,
    pub tool_call: Option<bool>,
    pub reasoning: Option<bool>,
    pub attachment: Option<bool>,
    pub structured_output: Option<bool>,
    pub temperature: Option<bool>,
    pub open_weights: Option<bool>,
    /// USD per million tokens, as published.
    pub cost_input: Option<f64>,
    pub cost_output: Option<f64>,
    pub cost_cache_read: Option<f64>,
    pub cost_cache_write: Option<f64>,
    /// Round 316: published context-tiered
    /// bands (`cost.tiers` /
    /// `cost.context_over_200k`), sorted by
    /// threshold. Display/discovery only here —
    /// a catalog entry prices nothing until the
    /// provider is configured, where the same
    /// bands in config price usage.
    pub cost_tiers: Vec<crate::types::ModelCostTier>,
    pub limit_context: Option<u64>,
    pub limit_input: Option<u64>,
    pub limit_output: Option<u64>,
    pub modalities_input: Vec<String>,
    pub modalities_output: Vec<String>,
    pub status: Option<String>,
    pub release_date: Option<String>,
    pub last_updated: Option<String>,
    pub knowledge: Option<String>,
    /// Round 278: published reasoning controls
    /// (`reasoning_options`: effort values, toggle,
    /// budget range), as declared. Display only —
    /// never applied to a turn (see `variants`).
    pub reasoning_options: Vec<CatalogReasoningOption>,
}

/// One Models.dev `reasoning_options` entry,
/// defensively parsed (unknown types dropped,
/// effort values cleaned/capped, budget bounds
/// finite and ordered or dropped).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CatalogReasoningOption {
    /// `effort`, `toggle`, or `budget_tokens`.
    pub kind: String,
    /// Effort values as published (`null` entries
    /// read as `default`, the provider-default
    /// marker); empty for toggle/budget.
    pub values: Vec<String>,
    pub budget_min: Option<u64>,
    pub budget_max: Option<u64>,
}

impl CatalogReasoningOption {
    /// One-line display label, e.g.
    /// `effort: low/high/max`, `toggle`,
    /// `budget_tokens: 1024-32000`.
    pub fn label(&self) -> String {
        match self.kind.as_str() {
            "effort" => format!("effort: {}", self.values.join("/")),
            "budget_tokens" => match (self.budget_min, self.budget_max) {
                (Some(min), Some(max)) => format!("budget_tokens: {min}-{max}"),
                (Some(min), None) => format!("budget_tokens: >={min}"),
                (None, Some(max)) => format!("budget_tokens: <={max}"),
                (None, None) => "budget_tokens".to_string(),
            },
            other => other.to_string(),
        }
    }
}

fn parse_reasoning_options(value: Option<&Value>) -> Vec<CatalogReasoningOption> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items.iter().take(8) {
        let Some(kind) = item.get("type").and_then(Value::as_str) else {
            continue;
        };
        match kind {
            "effort" => {
                let mut values: Vec<String> = Vec::new();
                if let Some(raw) = item.get("values").and_then(Value::as_array) {
                    for entry in raw.iter().take(16) {
                        let value = match entry {
                            Value::Null => Some("default".to_string()),
                            other => clean_string(Some(other))
                                .map(|s| s.to_ascii_lowercase())
                                .filter(|s| {
                                    s.len() <= 40
                                        && s.chars().all(|c| {
                                            c.is_ascii_alphanumeric() || c == '-' || c == '_'
                                        })
                                }),
                        };
                        if let Some(value) = value {
                            if !values.contains(&value) {
                                values.push(value);
                            }
                        }
                    }
                }
                if !values.is_empty() {
                    out.push(CatalogReasoningOption {
                        kind: "effort".to_string(),
                        values,
                        budget_min: None,
                        budget_max: None,
                    });
                }
            }
            "toggle" => out.push(CatalogReasoningOption {
                kind: "toggle".to_string(),
                values: Vec::new(),
                budget_min: None,
                budget_max: None,
            }),
            "budget_tokens" => {
                let bound = |key: &str| {
                    item.get(key)
                        .and_then(Value::as_u64)
                        .filter(|n| *n > 0 && *n <= 10_000_000)
                };
                let (min, max) = (bound("min"), bound("max"));
                if min.is_some() || max.is_some() {
                    out.push(CatalogReasoningOption {
                        kind: "budget_tokens".to_string(),
                        values: Vec::new(),
                        budget_min: min,
                        budget_max: max.filter(|max| min.is_none_or(|min| *max >= min)),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

impl CatalogModel {
    /// Catalog-priced $0 both ways (both prices
    /// present and zero). Not a promise the
    /// provider serves it free forever.
    pub fn catalog_free(&self) -> bool {
        self.cost_input == Some(0.0)
            && self.cost_output == Some(0.0)
            && self.cost_tiers.iter().all(|tier| {
                tier.input_price_per_million == 0.0 && tier.output_price_per_million == 0.0
            })
    }
}

/// One catalog provider with its models, sorted by
/// model id.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CatalogProvider {
    pub id: String,
    pub name: String,
    /// OpenAI-compatible endpoint when published,
    /// validated `https`, query/fragment stripped.
    pub api: Option<String>,
    /// Documentation URL, same validation.
    pub doc: Option<String>,
    /// AI SDK package name, as published.
    pub npm: Option<String>,
    /// Env-var names the provider reads its key
    /// from (names only; values are never read).
    pub env: Vec<String>,
    pub models: Vec<CatalogModel>,
}

/// Strip control characters (terminal-escape
/// injection through a remote name) and cap the
/// length. `None` when nothing usable remains.
fn clean_string(value: Option<&Value>) -> Option<String> {
    let raw = value?.as_str()?;
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_STRING_CHARS)
        .collect();
    let trimmed = cleaned.trim().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn clean_bool(value: Option<&Value>) -> Option<bool> {
    value.and_then(Value::as_bool)
}

fn clean_price(value: Option<&Value>) -> Option<f64> {
    let price = value?.as_f64()?;
    (price.is_finite() && (0.0..=1_000_000.0).contains(&price)).then_some(price)
}

fn clean_limit(value: Option<&Value>) -> Option<u64> {
    let limit = value?.as_u64()?;
    (limit > 0 && limit <= 100_000_000).then_some(limit)
}

/// Credential-free `https` URL with query and
/// fragment removed, or `None`. A catalog URL is
/// displayed, never contacted by this module, but
/// it must still not smuggle credentials or a
/// token-bearing query into a listing a user might
/// paste into config.
fn clean_https_url(value: Option<&Value>) -> Option<String> {
    let raw = clean_string(value)?;
    if raw.chars().any(|c| c.is_whitespace()) {
        return None;
    }
    let mut parsed = url::Url::parse(&raw).ok()?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.host().is_none()
    {
        return None;
    }
    parsed.set_query(None);
    parsed.set_fragment(None);
    Some(parsed.to_string())
}

fn clean_string_list(value: Option<&Value>, cap: usize) -> Vec<String> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for item in items.iter().take(cap * 2) {
        if let Some(text) = clean_string(Some(item)) {
            if !out.contains(&text) {
                out.push(text);
            }
        }
        if out.len() >= cap {
            break;
        }
    }
    out
}

fn parse_cost_tiers(cost: Option<&Value>) -> Vec<crate::types::ModelCostTier> {
    let Some(cost) = cost else { return Vec::new() };
    let band = |value: &Value, threshold: u64| {
        let input = clean_price(value.get("input"))?;
        let output = clean_price(value.get("output"))?;
        Some(crate::types::ModelCostTier {
            context_over_tokens: threshold,
            input_price_per_million: input,
            output_price_per_million: output,
            cache_read_price_per_million: clean_price(value.get("cache_read")),
            cache_write_price_per_million: clean_price(value.get("cache_write")),
        })
    };
    let mut out: Vec<crate::types::ModelCostTier> = Vec::new();
    if let Some(tiers) = cost.get("tiers").and_then(Value::as_array) {
        for entry in tiers.iter().take(crate::provider::MAX_MODEL_COST_TIERS) {
            if entry.pointer("/tier/type").and_then(Value::as_str) != Some("context") {
                continue;
            }
            let Some(threshold) = entry
                .pointer("/tier/size")
                .and_then(Value::as_u64)
                .filter(|v| *v > 0 && *v <= 100_000_000)
            else {
                continue;
            };
            if let Some(parsed) = band(entry, threshold) {
                out.retain(|t| t.context_over_tokens != threshold);
                out.push(parsed);
            }
        }
    }
    if let Some(over) = cost.get("context_over_200k") {
        if let Some(parsed) = band(over, 200_000) {
            out.retain(|t| t.context_over_tokens != 200_000);
            out.push(parsed);
        }
    }
    out.sort_by_key(|t| t.context_over_tokens);
    out
}

fn parse_model(id: &str, value: &Value) -> Option<CatalogModel> {
    let obj = value.as_object()?;
    let cost = obj.get("cost");
    let limit = obj.get("limit");
    let modalities = obj.get("modalities");
    Some(CatalogModel {
        id: clean_string(Some(&Value::String(id.to_string())))?,
        name: clean_string(obj.get("name")).unwrap_or_else(|| id.to_string()),
        canonical_model_id: clean_string(obj.get("canonical_model_id")),
        tool_call: clean_bool(obj.get("tool_call")),
        reasoning: clean_bool(obj.get("reasoning")),
        attachment: clean_bool(obj.get("attachment")),
        structured_output: clean_bool(obj.get("structured_output")),
        temperature: clean_bool(obj.get("temperature")),
        open_weights: clean_bool(obj.get("open_weights")),
        cost_input: clean_price(cost.and_then(|c| c.get("input"))),
        cost_output: clean_price(cost.and_then(|c| c.get("output"))),
        cost_cache_read: clean_price(cost.and_then(|c| c.get("cache_read"))),
        cost_cache_write: clean_price(cost.and_then(|c| c.get("cache_write"))),
        cost_tiers: parse_cost_tiers(cost),
        limit_context: clean_limit(limit.and_then(|l| l.get("context"))),
        limit_input: clean_limit(limit.and_then(|l| l.get("input"))),
        limit_output: clean_limit(limit.and_then(|l| l.get("output"))),
        modalities_input: clean_string_list(
            modalities.and_then(|m| m.get("input")),
            MAX_MODALITIES,
        ),
        modalities_output: clean_string_list(
            modalities.and_then(|m| m.get("output")),
            MAX_MODALITIES,
        ),
        status: clean_string(obj.get("status")),
        release_date: clean_string(obj.get("release_date")),
        last_updated: clean_string(obj.get("last_updated")),
        knowledge: clean_string(obj.get("knowledge")),
        reasoning_options: parse_reasoning_options(obj.get("reasoning_options")),
    })
}

/// Parse a Models.dev `api.json` document.
/// Providers and models come back sorted by id.
/// A document that is not a provider-keyed object,
/// or that exceeds the caps, is refused by name
/// rather than partially trusted.
pub fn parse_catalog(bytes: &[u8]) -> Result<Vec<CatalogProvider>> {
    if bytes.len() > MAX_CATALOG_BYTES {
        return Err(anyhow!(
            "Models.dev catalog is {} bytes, over the {MAX_CATALOG_BYTES}-byte cap — refusing it",
            bytes.len()
        ));
    }
    let root: Value = serde_json::from_slice(bytes)
        .map_err(|_| anyhow!("Models.dev catalog is not valid JSON — refusing it"))?;
    let Some(providers) = root.as_object() else {
        return Err(anyhow!(
            "Models.dev catalog is not a provider-keyed object — refusing it"
        ));
    };
    if providers.len() > MAX_PROVIDERS {
        return Err(anyhow!(
            "Models.dev catalog names {} providers, over the {MAX_PROVIDERS} cap — refusing it",
            providers.len()
        ));
    }
    let mut out: Vec<CatalogProvider> = Vec::new();
    for (id, value) in providers {
        let Some(obj) = value.as_object() else {
            continue;
        };
        let Some(clean_id) = clean_string(Some(&Value::String(id.clone()))) else {
            continue;
        };
        let mut models: Vec<CatalogModel> = Vec::new();
        if let Some(model_map) = obj.get("models").and_then(Value::as_object) {
            if model_map.len() > MAX_MODELS_PER_PROVIDER {
                return Err(anyhow!(
                    "Models.dev provider {clean_id:?} names {} models, over the \
                     {MAX_MODELS_PER_PROVIDER} cap — refusing the catalog",
                    model_map.len()
                ));
            }
            for (model_id, model_value) in model_map {
                if let Some(model) = parse_model(model_id, model_value) {
                    models.push(model);
                }
            }
        }
        models.sort_by(|a, b| a.id.cmp(&b.id));
        let env = clean_string_list(obj.get("env"), MAX_ENV_PER_PROVIDER)
            .into_iter()
            .filter(|name| crate::provider::valid_api_key_env_name(name))
            .collect();
        out.push(CatalogProvider {
            name: clean_string(obj.get("name")).unwrap_or_else(|| clean_id.clone()),
            id: clean_id,
            api: clean_https_url(obj.get("api")),
            doc: clean_https_url(obj.get("doc")),
            npm: clean_string(obj.get("npm")),
            env,
            models,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    if out.is_empty() {
        return Err(anyhow!(
            "Models.dev catalog contains no usable providers — refusing it"
        ));
    }
    Ok(out)
}

/// Fetch and parse the live catalog. Explicit,
/// user-invoked network only: no key, no config,
/// no cookies; redirects are capped and the body
/// is size-capped while streaming.
pub async fn fetch_catalog() -> Result<Vec<CatalogProvider>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(3))
        .user_agent("better-opencode/0.1 (models catalog)")
        .build()
        .map_err(|_| anyhow!("could not build the catalog HTTP client"))?;
    let mut response = client
        .get(MODELS_DEV_API_URL)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|err| {
            anyhow!(
                "fetching the Models.dev catalog failed ({}) — check the connection and retry",
                if err.is_timeout() {
                    "timed out"
                } else if err.is_connect() {
                    "could not connect"
                } else {
                    "network error"
                }
            )
        })?;
    if !response.status().is_success() {
        return Err(anyhow!(
            "Models.dev catalog answered HTTP {} — nothing was installed or changed",
            response.status().as_u16()
        ));
    }
    if response.url().scheme() != "https" {
        return Err(anyhow!(
            "Models.dev catalog redirected off https — refusing it"
        ));
    }
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| anyhow!("reading the Models.dev catalog failed mid-download"))?
    {
        if body.len() + chunk.len() > MAX_CATALOG_BYTES {
            return Err(anyhow!(
                "Models.dev catalog exceeds the {MAX_CATALOG_BYTES}-byte cap — refusing it"
            ));
        }
        body.extend_from_slice(&chunk);
    }
    parse_catalog(&body)
}

/// Filtered view for listing: optional exact
/// provider, optional case-insensitive search over
/// provider/model id+name, optional catalog-free
/// only. Returns (providers with matching models,
/// total matching models before any display cap).
/// An unknown provider id is an error naming a
/// close match when one exists — never a silent
/// full listing.
pub fn filter_catalog(
    catalog: &[CatalogProvider],
    provider: Option<&str>,
    search: Option<&str>,
    free_only: bool,
) -> Result<(Vec<CatalogProvider>, usize)> {
    if let Some(id) = provider {
        if !catalog.iter().any(|p| p.id == id) {
            let needle = id.to_ascii_lowercase();
            let close = catalog
                .iter()
                .find(|p| {
                    p.id.to_ascii_lowercase().contains(&needle)
                        || needle.contains(&p.id.to_ascii_lowercase())
                })
                .map(|p| format!(" — did you mean {:?}?", p.id))
                .unwrap_or_default();
            return Err(anyhow!(
                "unknown catalog provider {id:?}{close} ({} providers in the catalog)",
                catalog.len()
            ));
        }
    }
    let needle = search.map(|s| s.trim().to_ascii_lowercase());
    let mut out: Vec<CatalogProvider> = Vec::new();
    let mut total_models = 0usize;
    for entry in catalog {
        if let Some(id) = provider {
            if entry.id != id {
                continue;
            }
        }
        let provider_matches = needle.as_ref().is_none_or(|n| {
            entry.id.to_ascii_lowercase().contains(n) || entry.name.to_ascii_lowercase().contains(n)
        });
        let mut models: Vec<CatalogModel> = entry
            .models
            .iter()
            .filter(|model| {
                if free_only && !model.catalog_free() {
                    return false;
                }
                match &needle {
                    None => true,
                    Some(n) => {
                        provider_matches
                            || model.id.to_ascii_lowercase().contains(n)
                            || model.name.to_ascii_lowercase().contains(n)
                    }
                }
            })
            .cloned()
            .collect();
        // A named provider (or a provider-name
        // search hit) stays listed even with no
        // matching models, so the empty result is
        // visible instead of the provider vanishing.
        if models.is_empty() && provider.is_none() && !provider_matches {
            continue;
        }
        if models.is_empty() && free_only && provider.is_none() && needle.is_none() {
            continue;
        }
        total_models += models.len();
        let mut kept = entry.clone();
        kept.models = std::mem::take(&mut models);
        out.push(kept);
    }
    Ok((out, total_models))
}

/// Round 268: most catalog models one desktop view
/// carries. The modal is a browser, not a dump of
/// 10k models over IPC; truncation is named in the
/// view (`truncated`, `total_models`).
pub const MAX_CATALOG_VIEW_MODELS: usize = 500;
/// Round 268: longest desktop catalog search /
/// provider text accepted before any fetch.
pub const MAX_CATALOG_QUERY_CHARS: usize = 100;

/// Round 268: one catalog model in a desktop view —
/// the published facts plus `catalog_free`, so the
/// UI never re-derives pricing rules.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CatalogModelView {
    #[serde(flatten)]
    pub model: CatalogModel,
    pub catalog_free: bool,
}

/// Round 268: one catalog provider in a desktop
/// view, marked against what is configured here.
/// `configured_here` is the only bridge to chat;
/// `enabled_here` mirrors the config allowlist /
/// disabled switch. `model_count` is the matching
/// count before the view cap, `models` what fits.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CatalogProviderView {
    pub id: String,
    pub name: String,
    pub api: Option<String>,
    pub doc: Option<String>,
    pub npm: Option<String>,
    pub env: Vec<String>,
    pub model_count: usize,
    pub configured_here: bool,
    pub enabled_here: bool,
    pub models: Vec<CatalogModelView>,
}

/// Round 268: the bounded desktop catalog view.
/// `shows_models` is false for the unfiltered
/// provider index (models expand only for a named
/// provider, a search, or free-only — the CLI's
/// round-267 rule, shared here so both surfaces
/// agree). `note` states the scope in the payload
/// itself, so no surface can present an entry as
/// configured or a $0 price as a promise.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CatalogView {
    pub source: &'static str,
    pub provider: Option<String>,
    pub search: Option<String>,
    pub free_only: bool,
    pub shows_models: bool,
    pub provider_count: usize,
    pub total_models: usize,
    pub shown_models: usize,
    pub truncated: bool,
    pub note: &'static str,
    pub providers: Vec<CatalogProviderView>,
}

/// Round 268: validate a desktop catalog query
/// *before* any fetch, so a refused query contacts
/// nothing. Empty search/provider read as absent;
/// over-long or control-bearing text refuses
/// without being echoed back.
pub fn validate_catalog_query(
    provider: Option<&str>,
    search: Option<&str>,
    limit: usize,
) -> Result<(Option<String>, Option<String>)> {
    let clean = |label: &str, value: Option<&str>| -> Result<Option<String>> {
        let Some(text) = value.map(str::trim).filter(|t| !t.is_empty()) else {
            return Ok(None);
        };
        if text.chars().count() > MAX_CATALOG_QUERY_CHARS || text.chars().any(|c| c.is_control()) {
            return Err(anyhow!(
                "catalog {label} must be at most {MAX_CATALOG_QUERY_CHARS} characters                  with no control characters — nothing was fetched"
            ));
        }
        Ok(Some(text.to_string()))
    };
    if limit == 0 || limit > MAX_CATALOG_VIEW_MODELS {
        return Err(anyhow!(
            "catalog limit must be 1-{MAX_CATALOG_VIEW_MODELS} — nothing was fetched"
        ));
    }
    Ok((clean("provider", provider)?, clean("search", search)?))
}

/// Round 268: build the bounded desktop view from
/// an already-fetched catalog. `configured_ids`
/// are the provider ids resolvable here and
/// `disabled_ids` the catalog ids config disables
/// (allowlist / `enabled: false`); both are read
/// locally by the caller and never sent anywhere —
/// the fetch itself already happened key-free in
/// `fetch_catalog`, and this function is pure.
pub fn catalog_view(
    catalog: &[CatalogProvider],
    provider: Option<&str>,
    search: Option<&str>,
    free_only: bool,
    limit: usize,
    configured_ids: &[String],
    disabled_ids: &[String],
) -> Result<CatalogView> {
    let (provider, search) = validate_catalog_query(provider, search, limit)?;
    let (filtered, total_models) =
        filter_catalog(catalog, provider.as_deref(), search.as_deref(), free_only)?;
    let shows_models = provider.is_some() || search.is_some() || free_only;
    let mut shown_models = 0usize;
    let providers = filtered
        .iter()
        .map(|entry| {
            let models: Vec<CatalogModelView> = if shows_models {
                entry
                    .models
                    .iter()
                    .take(limit.saturating_sub(shown_models))
                    .map(|model| {
                        shown_models += 1;
                        CatalogModelView {
                            catalog_free: model.catalog_free(),
                            model: model.clone(),
                        }
                    })
                    .collect()
            } else {
                Vec::new()
            };
            CatalogProviderView {
                id: entry.id.clone(),
                name: entry.name.clone(),
                api: entry.api.clone(),
                doc: entry.doc.clone(),
                npm: entry.npm.clone(),
                env: entry.env.clone(),
                model_count: entry.models.len(),
                configured_here: configured_ids.iter().any(|id| id == &entry.id),
                enabled_here: !disabled_ids.iter().any(|id| id == &entry.id),
                models,
            }
        })
        .collect::<Vec<_>>();
    Ok(CatalogView {
        source: MODELS_DEV_API_URL,
        provider,
        search,
        free_only,
        shows_models,
        provider_count: providers.len(),
        total_models,
        shown_models,
        truncated: shows_models && shown_models < total_models,
        note: "public Models.dev catalog, fetched read-only on request; no API key                or config was sent and nothing was installed or configured — a                catalog entry can chat only after the provider is configured here;                catalog_free means the catalog prices input and output at $0 per                million, which a provider promo or limit can still override",
        providers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{
      "acme": {
        "id": "acme", "name": "Acme AI", "npm": "@ai-sdk/openai-compatible",
        "api": "https://api.acme.example/v1?token=sekrit#frag",
        "doc": "https://acme.example/docs",
        "env": ["ACME_API_KEY", "not a name!", "ACME_API_KEY"],
        "models": {
          "acme-big": {
            "id": "acme-big", "name": "Acme Big", "tool_call": true,
            "reasoning": true, "attachment": true, "open_weights": false,
            "cost": {"input": 1.25, "output": 10, "cache_read": 0.125,
                     "tiers": [{"input": 2.5, "output": 20,
                                "tier": {"type": "context", "size": 180000}},
                               {"input": 9, "output": 9,
                                "tier": {"type": "speed", "size": 1000}}],
                     "context_over_200k": {"input": 5, "output": 40}},
            "limit": {"context": 200000, "input": 180000, "output": 32000},
            "modalities": {"input": ["text", "image"], "output": ["text"]},
            "release_date": "2026-01-15", "status": "beta"
          },
          "acme-free": {
            "id": "acme-free", "name": "Acme Free", "tool_call": false,
            "cost": {"input": 0, "output": 0},
            "limit": {"context": 32000, "output": 8000}
          },
          "acme-half": {
            "id": "acme-half", "name": "Acme Half",
            "cost": {"input": 0}
          }
        }
      },
      "evil": {
        "name": "Evil\u001b[31mName",
        "api": "https://user:pass@evil.example/v1",
        "doc": "http://evil.example/docs",
        "env": ["EVIL_KEY"],
        "models": {"m": {"name": "M\nInjected", "cost": {"input": -5, "output": "lots"}}}
      },
      "broken": "not an object"
    }"#;

    #[test]
    fn parse_catalog_validates_and_sanitizes() {
        let catalog = parse_catalog(FIXTURE.as_bytes()).unwrap();
        assert_eq!(catalog.len(), 2, "non-object provider skipped");
        let acme = &catalog[0];
        assert_eq!(acme.id, "acme");
        // Query/fragment stripped, env names validated + deduped.
        assert_eq!(acme.api.as_deref(), Some("https://api.acme.example/v1"));
        assert_eq!(acme.env, vec!["ACME_API_KEY".to_string()]);
        assert_eq!(acme.models.len(), 3);
        let big = acme.models.iter().find(|m| m.id == "acme-big").unwrap();
        assert_eq!(big.cost_input, Some(1.25));
        // Round 316: context bands parse sorted;
        // the non-context band is dropped.
        assert_eq!(big.cost_tiers.len(), 2);
        assert_eq!(big.cost_tiers[0].context_over_tokens, 180_000);
        assert_eq!(big.cost_tiers[1].input_price_per_million, 5.0);
        assert_eq!(big.limit_context, Some(200_000));
        assert_eq!(big.modalities_input, vec!["text", "image"]);
        assert!(!big.catalog_free());
        let free = acme.models.iter().find(|m| m.id == "acme-free").unwrap();
        assert!(free.catalog_free());
        // Half-priced (output absent) is not "free".
        let half = acme.models.iter().find(|m| m.id == "acme-half").unwrap();
        assert!(!half.catalog_free());
        assert_eq!(half.cost_output, None);
        let evil = &catalog[1];
        assert!(
            !evil.name.contains('\u{1b}'),
            "escape stripped: {:?}",
            evil.name
        );
        assert_eq!(evil.api, None, "credential URL refused");
        assert_eq!(evil.doc, None, "cleartext doc refused");
        assert!(!evil.models[0].name.contains('\n'));
        assert_eq!(evil.models[0].cost_input, None, "negative price absent");
        assert_eq!(evil.models[0].cost_output, None, "string price absent");
    }

    #[test]
    fn parse_catalog_refuses_junk_and_caps() {
        assert!(parse_catalog(b"not json").is_err());
        assert!(parse_catalog(b"[1,2]").is_err());
        assert!(parse_catalog(b"{}").is_err());
        let big = vec![b' '; MAX_CATALOG_BYTES + 1];
        assert!(parse_catalog(&big).is_err());
    }

    #[test]
    fn filter_catalog_provider_search_and_free() {
        let catalog = parse_catalog(FIXTURE.as_bytes()).unwrap();
        let (all, total) = filter_catalog(&catalog, None, None, false).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(total, 4);
        let (free, total) = filter_catalog(&catalog, None, None, true).unwrap();
        assert_eq!(total, 1);
        assert_eq!(free[0].models[0].id, "acme-free");
        let (found, total) = filter_catalog(&catalog, None, Some("BIG"), false).unwrap();
        assert_eq!(total, 1);
        assert_eq!(found[0].id, "acme");
        // Provider-name search keeps that provider's models.
        let (_, total) = filter_catalog(&catalog, None, Some("acme ai"), false).unwrap();
        assert_eq!(total, 3);
        // Unknown provider refuses with a did-you-mean.
        let err = filter_catalog(&catalog, Some("acm"), None, false).unwrap_err();
        assert!(err.to_string().contains("did you mean \"acme\""), "{err}");
        // Named provider with no free models stays visible.
        let (named, total) = filter_catalog(&catalog, Some("evil"), None, true).unwrap();
        assert_eq!(named.len(), 1);
        assert_eq!(total, 0);
    }
    #[test]
    fn catalog_view_index_marks_configured_and_disabled() {
        let catalog = parse_catalog(FIXTURE.as_bytes()).unwrap();
        let view = catalog_view(
            &catalog,
            None,
            None,
            false,
            200,
            &["acme".to_string()],
            &["evil".to_string()],
        )
        .unwrap();
        assert!(!view.shows_models, "unfiltered is a provider index");
        assert_eq!(view.provider_count, 2);
        assert_eq!(view.total_models, 4);
        assert_eq!(view.shown_models, 0);
        assert!(!view.truncated);
        let acme = &view.providers[0];
        assert!(acme.configured_here && acme.enabled_here);
        assert_eq!(acme.model_count, 3);
        assert!(acme.models.is_empty());
        let evil = &view.providers[1];
        assert!(!evil.configured_here && !evil.enabled_here);
        assert!(view.note.contains("nothing was installed"));
    }

    #[test]
    fn catalog_view_search_free_and_truncation() {
        let catalog = parse_catalog(FIXTURE.as_bytes()).unwrap();
        let view = catalog_view(&catalog, None, Some("acme"), false, 2, &[], &[]).unwrap();
        assert!(view.shows_models);
        assert_eq!(view.total_models, 3);
        assert_eq!(view.shown_models, 2);
        assert!(view.truncated);
        let free = catalog_view(&catalog, None, None, true, 200, &[], &[]).unwrap();
        assert_eq!(free.total_models, 1);
        assert!(free.providers[0].models[0].catalog_free);
        assert_eq!(free.providers[0].models[0].model.id, "acme-free");
    }

    #[test]
    fn catalog_query_refuses_before_fetch() {
        assert!(validate_catalog_query(None, Some(&"x".repeat(101)), 200).is_err());
        assert!(validate_catalog_query(Some("a\u{1b}b"), None, 200).is_err());
        assert!(validate_catalog_query(None, None, 0).is_err());
        assert!(validate_catalog_query(None, None, MAX_CATALOG_VIEW_MODELS + 1).is_err());
        let (provider, search) =
            validate_catalog_query(Some("  "), Some(" deepseek "), 200).unwrap();
        assert_eq!(provider, None);
        assert_eq!(search.as_deref(), Some("deepseek"));
        // Unknown provider still refuses by name in the view.
        let catalog = parse_catalog(FIXTURE.as_bytes()).unwrap();
        let err = catalog_view(&catalog, Some("acm"), None, false, 200, &[], &[]).unwrap_err();
        assert!(err.to_string().contains("did you mean \"acme\""), "{err}");
    }
    #[test]
    fn reasoning_options_parse_defensively_and_label() {
        let catalog = parse_catalog(
            br#"{"acme":{"name":"Acme","models":{"m1":{
              "name":"M1","reasoning":true,
              "reasoning_options":[
                {"type":"effort","values":[null,"low","HIGH","bad value!","low"]},
                {"type":"toggle"},
                {"type":"budget_tokens","min":1024,"max":32000},
                {"type":"mystery","values":["SECRET"]},
                {"type":"budget_tokens","min":5000,"max":100}
              ]}}}}"#,
        )
        .unwrap();
        let options = &catalog[0].models[0].reasoning_options;
        let labels: Vec<String> = options.iter().map(|o| o.label()).collect();
        assert_eq!(
            labels,
            [
                "effort: default/low/high",
                "toggle",
                "budget_tokens: 1024-32000",
                "budget_tokens: >=5000"
            ]
        );
        let shown = serde_json::to_string(&catalog[0].models[0]).unwrap();
        assert!(!shown.contains("SECRET"), "{shown}");
        assert!(shown.contains("reasoning_options"), "{shown}");
    }
}
