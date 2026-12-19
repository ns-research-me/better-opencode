//! OpenCode `policies` (round 240, parity rows
//! 5/6/13): ordered binary statements
//! `{action, resource, effect}` that only ever
//! tighten — a policy `allow` never grants
//! anything, it only lifts an earlier broader
//! `deny`, after which the ordinary rules decide.
//! The legacy `experimental.policies` spelling
//! merges in (evaluated first within a layer, so
//! a top-level statement can lift it), as does a
//! pre-2.2.3 `integration.use` statement with an
//! `mcp:` / `skill:` resource prefix (converted
//! to `mcp.use` / `skill.use`, per OpenCode's
//! migration note).
//!
//! Actions enforced here: `provider.use` (the
//! provider is refused/marked disabled),
//! `tool.use` (hard-deny a permission check,
//! resource `<action>:<pattern>`), `mcp.use`
//! (the server is removed from the installed
//! list), `skill.use` (the skill leaves the
//! catalog/index) and `websearch.use` (the
//! current search backend — `searxng` when
//! `BOC_SEARXNG_URL` is set, else `duckduckgo` —
//! is refused in the agent tool). Actions with
//! no counterpart here (`integration.connect`,
//! `integration.use` without a legacy prefix,
//! `plugin.use`, `experimental.server.pair`)
//! warn by name as not applied and drop — never
//! silently pretend a block exists. There is no
//! Console/managed policy source here.
//!
//! Precedence is OpenCode's reverse of ordinary
//! settings: broader configuration evaluates
//! later, so it overrides narrower. Statements
//! are stored in evaluation order (project
//! `.opencode`, project root, global,
//! `OPENCODE_CONFIG`, user — assembled in
//! `crate::merged_config`); within the list the
//! last matching statement wins and no match
//! means allowed. A repository therefore cannot
//! re-enable a provider the user's global config
//! denies. Resource patterns are never echoed in
//! warnings or summaries (they can carry paths
//! or command fragments): counts, actions,
//! effects and sources only.

use serde::Serialize;
use serde_json::Value;

use crate::permissions::glob_match;

/// Most statements one config layer may name.
pub const MAX_POLICIES_PER_LAYER: usize = 256;
/// Most statements across all layers.
pub const MAX_POLICIES_TOTAL: usize = 512;
const MAX_RESOURCE_CHARS: usize = 512;

/// Actions this build enforces.
pub const APPLIED_ACTIONS: &[&str] = &[
    "provider.use",
    "tool.use",
    "mcp.use",
    "skill.use",
    "websearch.use",
];

/// Known OpenCode actions with no counterpart
/// here; they warn as not applied.
const UNAPPLIED_ACTIONS: &[&str] = &[
    "integration.connect",
    "integration.use",
    "plugin.use",
    "experimental.server.pair",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PolicyEffect {
    Allow,
    Deny,
}

impl PolicyEffect {
    pub fn as_str(&self) -> &'static str {
        match self {
            PolicyEffect::Allow => "allow",
            PolicyEffect::Deny => "deny",
        }
    }
}

/// One validated statement. `resource` is a
/// whole-value glob (`*` any run, `?` one char;
/// a pattern ending in ` *` also matches the
/// value without arguments).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyStatement {
    pub action: String,
    pub resource: String,
    pub effect: PolicyEffect,
    /// Layer label, e.g. `global (opencode)`.
    pub source: String,
}

/// Effective policies in evaluation order
/// (last match wins). In memory only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolicySettings {
    pub statements: Vec<PolicyStatement>,
}

/// Secret-free summary for Settings / dry-run /
/// doctor: counts by source/action/effect only,
/// never a resource pattern.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PolicySummary {
    pub statements: usize,
    pub layers: Vec<PolicyLayerSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PolicyLayerSummary {
    pub source: String,
    pub statements: usize,
    /// `"<action>:<effect>"` counts, e.g.
    /// `provider.use:deny×2` rendered by callers
    /// from these pairs.
    pub counts: Vec<PolicyCount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PolicyCount {
    pub action: String,
    pub effect: PolicyEffect,
    pub count: usize,
}

impl PolicySettings {
    pub fn is_empty(&self) -> bool {
        self.statements.is_empty()
    }

    pub fn summary(&self) -> PolicySummary {
        let mut layers: Vec<PolicyLayerSummary> = Vec::new();
        for statement in &self.statements {
            let layer = match layers.iter_mut().find(|l| l.source == statement.source) {
                Some(layer) => layer,
                None => {
                    layers.push(PolicyLayerSummary {
                        source: statement.source.clone(),
                        statements: 0,
                        counts: Vec::new(),
                    });
                    layers.last_mut().expect("just pushed")
                }
            };
            layer.statements += 1;
            match layer
                .counts
                .iter_mut()
                .find(|c| c.action == statement.action && c.effect == statement.effect)
            {
                Some(count) => count.count += 1,
                None => layer.counts.push(PolicyCount {
                    action: statement.action.clone(),
                    effect: statement.effect,
                    count: 1,
                }),
            }
        }
        PolicySummary {
            statements: self.statements.len(),
            layers,
        }
    }

    /// One-line counts text (`provider.use deny×1
    /// (from global (opencode)), …`), patterns
    /// never included.
    pub fn describe(&self) -> String {
        if self.statements.is_empty() {
            return "not configured".to_string();
        }
        self.summary()
            .layers
            .iter()
            .map(|layer| {
                let counts = layer
                    .counts
                    .iter()
                    .map(|c| format!("{} {}×{}", c.action, c.effect.as_str(), c.count))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{counts} (from {})", layer.source)
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Last matching statement's effect for
    /// `action` on `resource`, or `None` (allowed
    /// by default).
    pub fn effect_for(&self, action: &str, resource: &str) -> Option<PolicyEffect> {
        self.statements
            .iter()
            .rev()
            .find(|s| s.action == action && resource_matches(&s.resource, resource))
            .map(|s| s.effect)
    }

    pub fn denied(&self, action: &str, resource: &str) -> bool {
        self.effect_for(action, resource) == Some(PolicyEffect::Deny)
    }

    pub fn provider_denied(&self, id: &str) -> bool {
        self.denied("provider.use", id)
    }

    pub fn mcp_denied(&self, id: &str) -> bool {
        self.denied("mcp.use", id)
    }

    pub fn skill_denied(&self, id: &str) -> bool {
        self.denied("skill.use", id)
    }

    /// The web-search backend a turn would use
    /// (`crate::web::WebConfig::from_env` picks
    /// SearXNG when `BOC_SEARXNG_URL` is set).
    pub fn websearch_backend() -> &'static str {
        match std::env::var("BOC_SEARXNG_URL") {
            Ok(value) if !value.trim().is_empty() => "searxng",
            _ => "duckduckgo",
        }
    }

    pub fn websearch_denied(&self) -> bool {
        self.denied("websearch.use", Self::websearch_backend())
    }

    /// Round 342: `websearch.use` deny for a named
    /// effective provider (`exa` / `tavily` /
    /// `random` / `searxng` / `duckduckgo`).
    pub fn websearch_denied_for(&self, resource: &str) -> bool {
        self.denied("websearch.use", resource)
    }

    /// `tool.use` hard deny for a gate tool call.
    /// The resource is `*` (everything) or
    /// `<action>:<pattern>` where `<action>` is an
    /// OpenCode permission action (`shell`,
    /// `edit`, `read`, `webfetch`, `subagent`,
    /// `skill`, an MCP `<server>_<tool>`, …) or
    /// this app's gate name (`bash`, `web_fetch`,
    /// `task`, `mcp__<server>__<tool>`); the
    /// pattern globs over the call detail (the
    /// command, path, URL, query, `@agent` /
    /// agent name, skill name). A pattern of `*`
    /// matches even with no detail.
    pub fn tool_denied(&self, gate_tool: &str, detail: Option<&str>) -> bool {
        let candidates = tool_action_names(gate_tool);
        let detail = detail.map(|d| d.strip_prefix('@').unwrap_or(d));
        let mut effect = None;
        for statement in &self.statements {
            if statement.action != "tool.use" {
                continue;
            }
            let resource = statement.resource.as_str();
            let matched = if resource == "*" {
                true
            } else if let Some((action, pattern)) = resource.split_once(':') {
                candidates
                    .iter()
                    .any(|name| glob_match(&action.to_ascii_lowercase(), name))
                    && match detail {
                        Some(value) => resource_matches(pattern, value),
                        None => pattern == "*",
                    }
            } else {
                // A bare action name with no pattern
                // (`shell`) blocks that action whole.
                candidates
                    .iter()
                    .any(|name| glob_match(&resource.to_ascii_lowercase(), name))
            };
            if matched {
                effect = Some(statement.effect);
            }
        }
        effect == Some(PolicyEffect::Deny)
    }
}

/// Whole-value glob, plus OpenCode's rule that a
/// pattern ending in ` *` also matches the value
/// without arguments (`git push *` covers
/// `git push`).
fn resource_matches(pattern: &str, value: &str) -> bool {
    glob_match(pattern, value)
        || pattern
            .strip_suffix(" *")
            .is_some_and(|bare| glob_match(bare, value))
}

/// OpenCode action names + this app's gate name
/// for one gate tool, lowercased.
fn tool_action_names(gate_tool: &str) -> Vec<String> {
    let tool = gate_tool.to_ascii_lowercase();
    let mut names = vec![tool.clone()];
    let aliases: &[&str] = match tool.as_str() {
        "bash" => &["shell"],
        "read" => &["read_file"],
        "write" => &["edit", "write_file", "patch"],
        "edit" => &["write", "edit_file", "patch", "apply_patch"],
        "search" => &["grep", "glob", "list"],
        "web_fetch" => &["webfetch"],
        "web_search" => &["websearch"],
        "task" => &["subagent"],
        "load_skill" => &["skill"],
        "todo_write" => &["todowrite"],
        "todo_read" => &["todoread"],
        "lsp_diagnostics" => &["lsp"],
        "lsp" => &["lsp_diagnostics"],
        "memory_search" => &["memory"],
        _ => &[],
    };
    names.extend(aliases.iter().map(|a| a.to_string()));
    // MCP: OpenCode's action is `<server>_<tool>`
    // (hyphens kept); ours is `mcp__<server>__<tool>`.
    if let Some(rest) = tool.strip_prefix("mcp__") {
        if let Some((server, name)) = rest.split_once("__") {
            names.push(format!("{server}_{name}"));
        }
    }
    names
}

fn usable_resource(text: &str) -> bool {
    !text.is_empty()
        && text.chars().count() <= MAX_RESOURCE_CHARS
        && !text.chars().any(char::is_control)
        && !text.contains("{env:")
        && !text.contains("{file:")
}

/// Parse one layer's `policies` array (or
/// `experimental.policies` when `legacy`).
/// Invalid statements drop with a warning naming
/// the action/key only — never the resource.
pub fn parse_policies_value(
    value: &Value,
    source: &str,
    warnings: &mut Vec<String>,
) -> Vec<PolicyStatement> {
    let Some(entries) = value.as_array() else {
        warnings.push(format!(
            "{source}: policies is not an array and was ignored"
        ));
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut invalid = 0usize;
    let mut unapplied: Vec<String> = Vec::new();
    for entry in entries {
        if out.len() >= MAX_POLICIES_PER_LAYER {
            warnings.push(format!(
                "{source}: more than {MAX_POLICIES_PER_LAYER} policy statements; the rest were ignored"
            ));
            break;
        }
        let Some(map) = entry.as_object() else {
            invalid += 1;
            continue;
        };
        let action = map.get("action").and_then(Value::as_str).map(str::trim);
        let resource = map.get("resource").and_then(Value::as_str).map(str::trim);
        let effect = match map
            .get("effect")
            .and_then(Value::as_str)
            .map(|e| e.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("allow") => Some(PolicyEffect::Allow),
            Some("deny") => Some(PolicyEffect::Deny),
            _ => None,
        };
        let (Some(action), Some(resource), Some(effect)) = (action, resource, effect) else {
            invalid += 1;
            continue;
        };
        if !usable_resource(resource) || action.is_empty() || action.chars().count() > 64 {
            invalid += 1;
            continue;
        }
        // Legacy `integration.use` prefixes convert
        // (OpenCode pre-2.2.3 spelling).
        let (action, resource) = if action == "integration.use" {
            if let Some(rest) = resource.strip_prefix("mcp:") {
                ("mcp.use".to_string(), rest.to_string())
            } else if let Some(rest) = resource.strip_prefix("skill:") {
                ("skill.use".to_string(), rest.to_string())
            } else {
                (action.to_string(), resource.to_string())
            }
        } else {
            (action.to_string(), resource.to_string())
        };
        if !usable_resource(&resource) {
            invalid += 1;
            continue;
        }
        if UNAPPLIED_ACTIONS.contains(&action.as_str()) {
            if !unapplied.contains(&action) {
                unapplied.push(action);
            }
            continue;
        }
        if !APPLIED_ACTIONS.contains(&action.as_str()) {
            invalid += 1;
            continue;
        }
        out.push(PolicyStatement {
            action,
            resource,
            effect,
            source: source.to_string(),
        });
    }
    if invalid > 0 {
        warnings.push(format!(
            "{source}: {invalid} policy statement(s) were invalid and dropped \
             (each needs action/resource/effect with effect allow or deny; \
             resources are not shown)"
        ));
    }
    for action in unapplied {
        warnings.push(format!(
            "{source}: policies action {action} is not applied here \
             (no such surface in this build) and was ignored"
        ));
    }
    out
}

/// Parse one config root's policies:
/// `experimental.policies` first, then top-level
/// `policies` (a top-level statement can lift a
/// legacy deny). Other `experimental.*` keys are
/// not read here and are not warned about (they
/// may belong to OpenCode features this build
/// does not claim).
pub fn parse_policies_root(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> Vec<PolicyStatement> {
    let mut out = Vec::new();
    if let Some(legacy) = root
        .get("experimental")
        .and_then(Value::as_object)
        .and_then(|map| map.get("policies"))
    {
        out.extend(parse_policies_value(legacy, source, warnings));
    } else if root
        .get("experimental")
        .is_some_and(|value| !value.is_object())
    {
        warnings.push(format!(
            "{source}: experimental is not an object and was ignored"
        ));
    }
    if let Some(value) = root.get("policies") {
        out.extend(parse_policies_value(value, source, warnings));
    }
    out.truncate(MAX_POLICIES_PER_LAYER);
    out
}

/// Redacted display form for config inspection /
/// `boc config get policies|experimental`:
/// counts by action/effect, never resources; a
/// non-array/non-object shape displays
/// `"invalid"`.
pub fn policies_display_value(key: &str, value: &Value, warnings: &mut Vec<String>) -> Value {
    let mut root = serde_json::Map::new();
    root.insert(key.to_string(), value.clone());
    let mut local = Vec::new();
    let statements = parse_policies_root(&root, "user", &mut local);
    warnings.extend(local);
    if statements.is_empty()
        && ((key == "policies" && !value.is_array())
            || (key == "experimental" && !value.is_object()))
    {
        return Value::String("invalid".to_string());
    }
    let settings = PolicySettings { statements };
    let mut out = serde_json::Map::new();
    out.insert(
        "statements".to_string(),
        Value::from(settings.statements.len()),
    );
    let counts: Vec<Value> = settings
        .summary()
        .layers
        .into_iter()
        .flat_map(|layer| layer.counts)
        .map(|count| {
            serde_json::json!({
                "action": count.action,
                "effect": count.effect.as_str(),
                "count": count.count,
            })
        })
        .collect();
    out.insert("counts".to_string(), Value::Array(counts));
    if key == "experimental" {
        // Round 293: the native V2 depth cap is
        // applied here, so show its usable value
        // (or "invalid", warned by key only)
        // instead of listing it as an other key.
        if let Some(depth) = value.as_object().and_then(|map| map.get("subagent_depth")) {
            match crate::subagent::parse_subagent_depth_value(depth) {
                Ok(depth) => {
                    out.insert("subagent_depth".to_string(), Value::from(depth));
                }
                Err(problem) => {
                    warnings.push(format!("experimental.{} and is ignored", problem));
                    out.insert(
                        "subagent_depth".to_string(),
                        Value::String("invalid".to_string()),
                    );
                }
            }
        }
        let other: Vec<String> = value
            .as_object()
            .map(|map| {
                map.keys()
                    .filter(|k| k.as_str() != "policies" && k.as_str() != "subagent_depth")
                    .filter(|k| {
                        k.len() <= 64
                            && k.chars()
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
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(json: &str) -> (PolicySettings, Vec<String>) {
        let root: serde_json::Map<String, Value> = serde_json::from_str(json).unwrap();
        let mut warnings = Vec::new();
        let statements = parse_policies_root(&root, "user", &mut warnings);
        (PolicySettings { statements }, warnings)
    }

    #[test]
    fn last_match_wins_and_allow_only_lifts() {
        let (policies, warnings) = settings(
            r#"{"policies":[
                {"action":"provider.use","resource":"*","effect":"deny"},
                {"action":"provider.use","resource":"anthropic","effect":"allow"},
                {"action":"provider.use","resource":"company-*","effect":"deny"}
            ]}"#,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!policies.provider_denied("anthropic"));
        assert!(policies.provider_denied("openai"));
        assert!(policies.provider_denied("company-eu"));
        assert!(!policies.mcp_denied("github"));
    }

    #[test]
    fn tool_use_actions_patterns_and_bare_args() {
        let (policies, _) = settings(
            r#"{"policies":[
                {"action":"tool.use","resource":"shell:*","effect":"deny"},
                {"action":"tool.use","resource":"shell:git status *","effect":"allow"},
                {"action":"tool.use","resource":"edit:*.env","effect":"deny"},
                {"action":"tool.use","resource":"subagent:scout","effect":"deny"},
                {"action":"tool.use","resource":"github_delete_repository:*","effect":"deny"}
            ]}"#,
        );
        assert!(policies.tool_denied("bash", Some("git push")));
        assert!(!policies.tool_denied("bash", Some("git status")));
        assert!(!policies.tool_denied("bash", Some("git status --short")));
        assert!(policies.tool_denied("write", Some("app/.env")));
        assert!(policies.tool_denied("edit", Some(".env")));
        assert!(!policies.tool_denied("read", Some(".env")));
        assert!(policies.tool_denied("task", Some("@scout")));
        assert!(!policies.tool_denied("task", Some("@reviewer")));
        assert!(policies.tool_denied("mcp__github__delete_repository", Some("{}")));
        assert!(!policies.tool_denied("mcp__github__create_issue", Some("{}")));
    }

    #[test]
    fn legacy_spellings_convert_and_unapplied_warns() {
        let (policies, warnings) = settings(
            r#"{"experimental":{"policies":[
                    {"action":"provider.use","resource":"openai","effect":"deny"}]},
                "policies":[
                    {"action":"provider.use","resource":"openai","effect":"allow"},
                    {"action":"integration.use","resource":"mcp:github","effect":"deny"},
                    {"action":"integration.use","resource":"skill:review","effect":"deny"},
                    {"action":"plugin.use","resource":"sekrit-plugin","effect":"deny"},
                    {"action":"bogus.use","resource":"x","effect":"deny"},
                    {"action":"mcp.use","resource":"{env:SEKRET}","effect":"deny"},
                    {"action":"mcp.use","resource":"docs","effect":"ask"}
                ]}"#,
        );
        assert!(
            !policies.provider_denied("openai"),
            "top-level lifts legacy"
        );
        assert!(policies.mcp_denied("github"));
        assert!(policies.skill_denied("review"));
        assert!(
            warnings.iter().any(|w| w.contains("plugin.use")),
            "{warnings:?}"
        );
        assert!(
            warnings.iter().any(|w| w.contains("invalid")),
            "{warnings:?}"
        );
        assert!(
            !warnings
                .iter()
                .any(|w| w.contains("sekrit") || w.contains("SEKRET")),
            "resources never echoed: {warnings:?}"
        );
        let summary = serde_json::to_string(&policies.summary()).unwrap();
        assert!(!summary.contains("github"), "{summary}");
    }
}
