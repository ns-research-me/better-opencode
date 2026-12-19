//! Tool permission gate with persistent rules.
//!
//! Rules are stored as JSON (`{"rules": [...]}`) in a file the caller
//! chooses. The desktop shell and the CLI both use
//! `<config_dir>/better-opencode/permissions.json`, so an "allow
//! always" answer given in either place is the same rule, auditable
//! and revocable from Settings → Permission rules or
//! `boc permissions` (round 24).
//!
//! Matching: a rule matches when its `tool` equals the tool name
//! (case-insensitive, or `"*"` for any tool) and its optional `pattern`
//! is a substring of the call detail (command line, file path, …).
//! The **last** matching rule wins, so rules appended by
//! [`PermissionGate::allow_always`] override the built-in defaults.
//! If nothing matches, the decision is [`Decision::Ask`].

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// What to do with a tool call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Deny,
    Ask,
}

impl Decision {
    /// Lowercase name, as stored in the rules file and shown in the
    /// CLI / Settings rule list.
    pub fn as_str(&self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Deny => "deny",
            Decision::Ask => "ask",
        }
    }

    /// Parse a decision name (case-insensitive); `None` for anything
    /// else, so callers error instead of guessing.
    /// Strictness rank: allow < ask < deny. Used to
    /// combine a base decision with a per-agent overlay
    /// that may only tighten it.
    pub fn strictness(&self) -> u8 {
        match self {
            Decision::Allow => 0,
            Decision::Ask => 1,
            Decision::Deny => 2,
        }
    }

    /// The stricter of two decisions.
    pub fn stricter(self, other: Decision) -> Decision {
        if other.strictness() > self.strictness() {
            other
        } else {
            self
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "allow" => Some(Decision::Allow),
            "deny" => Some(Decision::Deny),
            "ask" => Some(Decision::Ask),
            _ => None,
        }
    }
}

/// One persisted permission rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// Tool name, or `"*"` to match every tool.
    pub tool: String,
    /// Optional substring the call detail must contain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    pub decision: Decision,
}

impl Rule {
    pub fn new(tool: impl Into<String>, pattern: Option<&str>, decision: Decision) -> Self {
        Self {
            tool: tool.into(),
            pattern: pattern.map(str::to_string),
            decision,
        }
    }

    /// True when this rule is identical to a built-in default. Note
    /// the defaults are written into the file on first save, so an
    /// identical rule may have been re-added by hand — this marks
    /// "same as the default", not proven origin.
    pub fn is_default(&self) -> bool {
        default_rules().iter().any(|d| {
            d.tool.eq_ignore_ascii_case(&self.tool)
                && d.pattern == self.pattern
                && d.decision == self.decision
        })
    }

    /// Overlay matching (per-agent rules, round 217):
    /// the tool name may be a glob (`mcp__github__*`,
    /// `*`) and the pattern is a glob over the whole
    /// detail (`git status*`, `*.env`) rather than the
    /// persisted rules' substring. A pattern with no
    /// `/` also matches the detail's last path segment,
    /// so `*.env` covers a nested path. A pattern with
    /// no wildcard still matches as a substring, so a
    /// plain command fragment keeps working.
    fn matches_overlay(&self, tool: &str, detail: Option<&str>) -> bool {
        // Round 294: a native V2 MCP action
        // (`<server>_<tool>`) is stored behind the
        // `mcp-v2:` marker and matches exactly the
        // flattened name of this app's
        // `mcp__<server>__<tool>` gate tool — no
        // guessed split of the action text.
        if let Some(action) = self.tool.strip_prefix("mcp-v2:") {
            let flattened = tool
                .to_ascii_lowercase()
                .strip_prefix("mcp__")
                .and_then(|rest| rest.split_once("__"))
                .map(|(server, name)| format!("{server}_{name}"));
            if !flattened.is_some_and(|name| glob_match(action, &name)) {
                return false;
            }
        } else if !glob_match(&self.tool.to_ascii_lowercase(), &tool.to_ascii_lowercase()) {
            return false;
        }
        match &self.pattern {
            None => true,
            Some(p) if p.is_empty() || p == "*" => true,
            Some(p) => detail.is_some_and(|d| {
                glob_match(p, d)
                    // Round 294: OpenCode's shell rule
                    // — a pattern ending in ` *` also
                    // matches the bare command
                    // (`git status *` covers
                    // `git status`).
                    || p.strip_suffix(" *")
                        .is_some_and(|bare| glob_match(bare, d))
                    || (!p.contains('/')
                        && d.rsplit('/').next().is_some_and(|base| glob_match(p, base)))
                    || (!p.contains('*') && !p.contains('?') && d.contains(p.as_str()))
            }),
        }
    }

    fn matches(&self, tool: &str, detail: Option<&str>) -> bool {
        if self.tool != "*" && !self.tool.eq_ignore_ascii_case(tool) {
            return false;
        }
        match &self.pattern {
            None => true,
            Some(p) if p.is_empty() => true,
            Some(p) => detail.is_some_and(|d| d.contains(p.as_str())),
        }
    }
}

/// A per-turn permission overlay (round 217): the
/// `permission:` map of the custom agent selected for
/// this turn, applied on top of the persisted rules
/// and never persisted itself.
///
/// `can_loosen` is the trust boundary. An agent file
/// in the user's own config dir may loosen (its
/// `allow` beats a base `ask`, as OpenCode applies
/// it); an agent file inside a project checkout may
/// only tighten — the stricter of base and overlay
/// wins — so cloning a repo cannot ship an agent that
/// auto-allows `bash`. Either way a base `deny` from
/// the user's own persisted rules is never loosened
/// by a project agent, and an overlay `deny` always
/// refuses, including under `--yes` (which only
/// answers `ask`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionOverlay {
    /// One layer per source whose `permission:` map
    /// applies (round 220: a mentioned/delegated
    /// subagent runs under its own overlay *and* the
    /// primary agent's; round 228: top-level config
    /// `permission` layers — trusted global/custom/
    /// user may loosen, project tightens only — ride
    /// under the agent's). Neither layer may loosen
    /// another's restriction. Each layer keeps its
    /// own trust flag.
    layers: Vec<(Vec<Rule>, bool)>,
}

impl PermissionOverlay {
    /// No layers; layering onto it yields the other
    /// overlay unchanged in effect (round 228, for
    /// folding config + agent overlays).
    pub fn empty() -> Self {
        Self { layers: Vec::new() }
    }

    pub fn new(rules: Vec<Rule>, can_loosen: bool) -> Self {
        Self {
            layers: vec![(rules, can_loosen)],
        }
    }

    /// Layer another agent's overlay over this one
    /// (round 220). Combination is fail-safe across
    /// layers: any layer's `deny` denies, any
    /// layer's `ask` asks (a sibling layer's `allow`
    /// never erases it), and an `allow` loosens the
    /// base only when it comes from a layer that may
    /// loosen. Delegating to a subagent therefore
    /// cannot widen the primary agent's restrictions,
    /// and the subagent's own restrictions hold too.
    pub fn layered(mut self, other: PermissionOverlay) -> Self {
        self.layers.extend(other.layers);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.layers.iter().all(|(rules, _)| rules.is_empty())
    }

    /// True when every layer may loosen (a single
    /// user-config agent, the round-217 case).
    pub fn can_loosen(&self) -> bool {
        self.layers.iter().all(|(_, can_loosen)| *can_loosen)
    }

    /// All layers' rules, in layer order.
    pub fn rules(&self) -> Vec<&Rule> {
        self.layers
            .iter()
            .flat_map(|(rules, _)| rules.iter())
            .collect()
    }

    /// The overlay's own decision for a call: within
    /// a layer the last matching rule wins (file
    /// order); across layers the strictest present
    /// decision wins. `None` when no rule matches
    /// and the base decision stands.
    pub fn decision_for(&self, tool: &str, detail: Option<&str>) -> Option<Decision> {
        self.layer_decisions(tool, detail)
            .into_iter()
            .map(|(decision, _)| decision)
            .reduce(Decision::stricter)
    }

    fn layer_decisions(&self, tool: &str, detail: Option<&str>) -> Vec<(Decision, bool)> {
        self.layers
            .iter()
            .filter_map(|(rules, can_loosen)| {
                rules
                    .iter()
                    .rev()
                    .find(|r| r.matches_overlay(tool, detail))
                    .map(|r| (r.decision, *can_loosen))
            })
            .collect()
    }

    /// Combine with the base (persisted-rules)
    /// decision. Single-layer behaviour is exactly
    /// round 217's: a layer that may loosen replaces
    /// the base, a tighten-only layer takes the
    /// stricter of the two.
    pub fn combine(&self, base: Decision, tool: &str, detail: Option<&str>) -> Decision {
        let present = self.layer_decisions(tool, detail);
        if present.iter().any(|(d, _)| *d == Decision::Deny) {
            return Decision::Deny;
        }
        if present.iter().any(|(d, _)| *d == Decision::Ask) {
            // A tighten-only ask cannot loosen a base
            // deny; a may-loosen layer present can
            // bring it down to ask, never to allow
            // while another layer asks.
            if base == Decision::Deny && !present.iter().any(|(_, loosen)| *loosen) {
                return Decision::Deny;
            }
            return Decision::Ask;
        }
        if present
            .iter()
            .any(|(d, loosen)| *d == Decision::Allow && *loosen)
        {
            return Decision::Allow;
        }
        // Only tighten-only allows (or nothing): the
        // base stands.
        base
    }
}

/// Glob match: `*` matches any run (including `/`),
/// `?` one character, everything else literal.
/// Iterative two-pointer with star backtracking; no
/// recursion, so a hostile pattern cannot blow the
/// stack.
pub fn glob_match(pattern: &str, value: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let value: Vec<char> = value.chars().collect();
    let (mut p, mut v) = (0usize, 0usize);
    let (mut star, mut star_value) = (None::<usize>, 0usize);
    while v < value.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == value[v]) {
            p += 1;
            v += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            star_value = v;
            p += 1;
        } else if let Some(star_pos) = star {
            p = star_pos + 1;
            star_value += 1;
            v = star_value;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

/// Built-in defaults: reads/searches/read-only git, the task list and
/// skill loading are free (the list mutates only in-memory checklist state);
/// anything that mutates the workspace or runs code asks first —
/// including `task`, whose read-only subagent still spends real model
/// calls, so the first delegation asks and "always allow" persists.
pub fn default_rules() -> Vec<Rule> {
    vec![
        Rule::new("read", None, Decision::Allow),
        Rule::new("search", None, Decision::Allow),
        Rule::new("git_status", None, Decision::Allow),
        Rule::new("git_diff", None, Decision::Allow),
        Rule::new("todo_write", None, Decision::Allow),
        Rule::new("todo_read", None, Decision::Allow),
        // Round 218: the `question` tool's prompt *is* the
        // user interaction, so it runs without a permission
        // prompt of its own (OpenCode's default). A persisted
        // deny/ask rule, or a custom agent's
        // `permission: { question: deny }`, still refuses it.
        Rule::new("question", None, Decision::Allow),
        // Loading a skill returns instruction text only.
        Rule::new("load_skill", None, Decision::Allow),
        // Searching loaded memory returns text already in the
        // prompt; writing memory (`remember`) is a file mutation
        // (possibly user-scope, outside the project) and asks.
        Rule::new("memory_search", None, Decision::Allow),
        Rule::new("remember", None, Decision::Ask),
        Rule::new("task", None, Decision::Ask),
        // Spawning a language server can execute project code
        // (build scripts/proc macros); web tools are network
        // egress. Both ask before first use.
        Rule::new("lsp_diagnostics", None, Decision::Ask),
        // Round 280: same spawn/code-exec gate.
        Rule::new("lsp", None, Decision::Ask),
        Rule::new("web_fetch", None, Decision::Ask),
        Rule::new("web_search", None, Decision::Ask),
        Rule::new("write", None, Decision::Ask),
        Rule::new("edit", None, Decision::Ask),
        Rule::new("bash", None, Decision::Ask),
        // Round 241: the doom-loop guard — not a
        // tool, a gate the agent loop consults
        // before a third identical consecutive
        // call runs. OpenCode's default is ask;
        // an older rule file without this rule
        // still asks (the no-match fallback).
        Rule::new("doom_loop", None, Decision::Ask),
    ]
}

#[derive(Debug, Serialize, Deserialize)]
struct RulesFile {
    rules: Vec<Rule>,
}

/// Permission checker for one project.
#[derive(Debug, Clone)]
pub struct PermissionGate {
    path: Option<PathBuf>,
    rules: Vec<Rule>,
    /// Per-turn overlay (custom agent `permission:`),
    /// in memory only — `save` writes `rules` alone,
    /// so an agent's restrictions never leak into the
    /// persisted rule file.
    overlay: Option<PermissionOverlay>,
    /// Round 240: effective `policies` for this
    /// turn, in memory only — a `tool.use` deny
    /// hard-denies after persisted rules and
    /// overlays, and a `websearch.use` deny
    /// refuses the current search backend.
    /// `save` writes `rules` alone.
    policies: Option<crate::policies::PolicySettings>,
    /// Round 342: effective websearch provider
    /// resource for `websearch.use` policies.
    websearch_resource: Option<String>,
}

impl Default for PermissionGate {
    fn default() -> Self {
        Self::new()
    }
}

impl PermissionGate {
    /// Gate with built-in defaults and no backing file
    /// (mutations stay in memory until [`Self::save_to`] is called).
    pub fn new() -> Self {
        Self {
            path: None,
            rules: default_rules(),
            overlay: None,
            policies: None,
            websearch_resource: None,
        }
    }

    /// Gate with built-in defaults, persisting mutations to `path`.
    pub fn with_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
            rules: default_rules(),
            overlay: None,
            policies: None,
            websearch_resource: None,
        }
    }

    /// Load rules from `path`. A missing file yields the defaults
    /// (bound to `path` for later saves); an existing file's rules
    /// replace the defaults entirely, since defaults are written into
    /// the file on first save. A bare JSON array of rules is also
    /// accepted.
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if !path.exists() {
            return Ok(Self::with_path(path));
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading permissions {}", path.display()))?;
        let rules = parse_rules(&text)
            .with_context(|| format!("parsing permissions {}", path.display()))?;
        Ok(Self {
            path: Some(path),
            rules,
            overlay: None,
            policies: None,
            websearch_resource: None,
        })
    }

    /// Persist rules to the backing file, if one is set.
    /// No-op (Ok) for an in-memory gate.
    pub fn save(&self) -> Result<()> {
        match &self.path {
            Some(path) => self.save_to(path),
            None => Ok(()),
        }
    }

    /// Persist rules to `path` (parent dirs created, pretty JSON).
    pub fn save_to(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = RulesFile {
            rules: self.rules.clone(),
        };
        let text = serde_json::to_string_pretty(&file)?;
        std::fs::write(path, format!("{text}\n"))
            .with_context(|| format!("writing permissions {}", path.display()))?;
        Ok(())
    }

    /// Decide on a tool call. `detail` is the human-meaningful target:
    /// the shell command for `bash`, the path for `write`/`edit`, etc.
    pub fn check(&self, tool: &str, detail: Option<&str>) -> Decision {
        // Round 240: policy hard-deny wins over
        // persisted rules, overlays and any ask
        // answer (`--yes` only answers `ask`).
        if self.policy_denies(tool, detail) {
            return Decision::Deny;
        }
        let base = self.explain(tool, detail).0;
        match &self.overlay {
            Some(overlay) => overlay.combine(base, tool, detail),
            None => base,
        }
    }

    /// Round 240: whether a `tool.use` policy
    /// (or, for `web_search`, a `websearch.use`
    /// policy on the current backend) hard-denies
    /// this call.
    pub fn policy_denies(&self, tool: &str, detail: Option<&str>) -> bool {
        match &self.policies {
            Some(policies) => {
                policies.tool_denied(tool, detail)
                    || (tool.eq_ignore_ascii_case("web_search") && policies.websearch_denied())
            }
            None => false,
        }
    }

    /// Attach effective policies for one turn
    /// (round 240). Empty policies are dropped.
    pub fn with_policies(mut self, policies: crate::policies::PolicySettings) -> Self {
        if !policies.is_empty() {
            self.policies = Some(policies);
        }
        self
    }

    pub fn policies(&self) -> Option<&crate::policies::PolicySettings> {
        self.policies.as_ref()
    }

    /// Drop per-turn policies (desktop gate
    /// restore, like `without_overlay`).
    pub fn without_policies(mut self) -> Self {
        self.policies = None;
        self.websearch_resource = None;
        self
    }

    /// Round 342: name the effective websearch
    /// provider so a `websearch.use` policy matches
    /// the backend that would actually answer.
    pub fn with_websearch(mut self, settings: &crate::web::WebSearchSettings) -> Self {
        self.websearch_resource = Some(settings.policy_resource());
        self
    }

    /// Attach a per-turn overlay (round 217). An empty
    /// overlay is dropped, so `overlay()` reports
    /// whether anything is actually applied. Round
    /// 228: attaching a second overlay layers it over
    /// the first instead of replacing it, so a turn
    /// can carry the config `permission` layers and
    /// the selected agent's map at once — neither
    /// loosens the other's restriction (see
    /// [`PermissionOverlay::layered`]).
    pub fn with_overlay(mut self, overlay: PermissionOverlay) -> Self {
        if !overlay.is_empty() {
            self.overlay = Some(match self.overlay.take() {
                Some(existing) => existing.layered(overlay),
                None => overlay,
            });
        }
        self
    }

    pub fn overlay(&self) -> Option<&PermissionOverlay> {
        self.overlay.as_ref()
    }

    /// Drop any per-turn overlay (round 219). The
    /// desktop shell keeps one gate in app state and
    /// puts the turn's gate back afterwards; without
    /// this, a custom agent's overlay would leak into
    /// every later turn even though it is never
    /// persisted to the rule file.
    pub fn without_overlay(mut self) -> Self {
        self.overlay = None;
        self
    }

    /// Like [`Self::check`], but also returns the rule that decided
    /// it (the last matching rule), or `None` when no rule matched
    /// and the fallback is [`Decision::Ask`]. Powers
    /// `boc permissions check` so a user can see *why* a call would
    /// run, ask, or be refused before it happens. This
    /// reports the persisted-rules decision only; a
    /// per-turn overlay (see [`Self::with_overlay`]) is
    /// combined in [`Self::check`], not here.
    pub fn explain(&self, tool: &str, detail: Option<&str>) -> (Decision, Option<&Rule>) {
        match self.rules.iter().rev().find(|r| r.matches(tool, detail)) {
            Some(rule) => (rule.decision, Some(rule)),
            // Round 218: rule files written before the
            // `question` tool existed carry no rule for it;
            // its default is allow (see `default_rules`), so
            // an old file must not turn every question into a
            // permission prompt. An explicit rule above still
            // wins either way.
            None if tool.eq_ignore_ascii_case("question") => (Decision::Allow, None),
            None => (Decision::Ask, None),
        }
    }

    /// Add or replace a rule (same tool + pattern) and persist.
    pub fn set_rule(
        &mut self,
        tool: &str,
        pattern: Option<&str>,
        decision: Decision,
    ) -> Result<()> {
        let rule = Rule::new(tool, pattern, decision);
        self.rules
            .retain(|r| !(r.tool.eq_ignore_ascii_case(tool) && r.pattern == rule.pattern));
        self.rules.push(rule);
        self.save()
    }

    /// "Allow always": remember an Allow for this tool (optionally only
    /// when the detail contains `pattern`) and persist it.
    pub fn allow_always(&mut self, tool: &str, pattern: Option<&str>) -> Result<()> {
        self.set_rule(tool, pattern, Decision::Allow)
    }

    /// "Deny always": remember a Deny for this tool / pattern and persist.
    pub fn deny_always(&mut self, tool: &str, pattern: Option<&str>) -> Result<()> {
        self.set_rule(tool, pattern, Decision::Deny)
    }

    /// Remove the rule for exactly this tool + pattern (tool match is
    /// case-insensitive, pattern must match exactly — removing
    /// `bash` with no pattern does not remove a pattern-scoped
    /// `bash` rule). Returns whether a rule was removed; persists
    /// only when something changed. This is the revoke path for an
    /// "allow always" / "deny always" answer: afterwards the
    /// earlier rules (or the Ask fallback) decide again.
    pub fn remove_rule(&mut self, tool: &str, pattern: Option<&str>) -> Result<bool> {
        let before = self.rules.len();
        self.rules
            .retain(|r| !(r.tool.eq_ignore_ascii_case(tool) && r.pattern.as_deref() == pattern));
        if self.rules.len() == before {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    /// Restore the built-in defaults, dropping every custom rule
    /// (including "allow always" answers and custom denies), and
    /// persist. Returns how many non-default rules were dropped.
    pub fn reset_to_defaults(&mut self) -> Result<usize> {
        let dropped = self.rules.iter().filter(|r| !r.is_default()).count();
        self.rules = default_rules();
        self.save()?;
        Ok(dropped)
    }

    /// Rules that are not identical to a built-in default — i.e.
    /// what "allow always" answers and manual edits added.
    pub fn custom_rules(&self) -> Vec<&Rule> {
        self.rules.iter().filter(|r| !r.is_default()).collect()
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

/// Validate user-entered rule input (CLI / Settings form) before it
/// is stored. Tool names are single tokens (`bash`, `read`,
/// `mcp__github__create_issue`, or `*` for every tool); a pattern is
/// a plain substring of the call detail. Returns the trimmed tool
/// and pattern (`None` for an absent/blank pattern, which matches
/// every call of the tool).
pub fn validate_rule_input(
    tool: &str,
    pattern: Option<&str>,
) -> std::result::Result<(String, Option<String>), String> {
    let tool = tool.trim();
    if tool.is_empty() {
        return Err("tool name is required (e.g. bash, write, mcp__server__tool, or *)".into());
    }
    if tool.chars().count() > 128 {
        return Err("tool name is too long (max 128 characters)".into());
    }
    if tool.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(
            "tool name must be one token with no spaces (use --pattern to scope by detail)".into(),
        );
    }
    let pattern = pattern.map(str::trim).filter(|p| !p.is_empty());
    if let Some(p) = pattern {
        if p.chars().count() > 512 {
            return Err("pattern is too long (max 512 characters)".into());
        }
        if p.chars().any(|c| c.is_control()) {
            return Err("pattern must not contain control characters".into());
        }
    }
    Ok((tool.to_string(), pattern.map(str::to_string)))
}

fn parse_rules(text: &str) -> Result<Vec<Rule>> {
    if let Ok(file) = serde_json::from_str::<RulesFile>(text) {
        return Ok(file.rules);
    }
    Ok(serde_json::from_str::<Vec<Rule>>(text)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file() -> PathBuf {
        std::env::temp_dir().join(format!("boc-perms-test-{}.json", uuid::Uuid::new_v4()))
    }

    #[test]
    fn defaults() {
        let gate = PermissionGate::new();
        assert_eq!(gate.check("read", Some("src/main.rs")), Decision::Allow);
        assert_eq!(gate.check("search", Some("TODO")), Decision::Allow);
        assert_eq!(gate.check("git_status", None), Decision::Allow);
        assert_eq!(gate.check("git_diff", Some("src/main.rs")), Decision::Allow);
        assert_eq!(gate.check("write", Some("src/main.rs")), Decision::Ask);
        assert_eq!(gate.check("edit", Some("src/main.rs")), Decision::Ask);
        assert_eq!(gate.check("bash", Some("ls")), Decision::Ask);
        assert_eq!(gate.check("todo_write", None), Decision::Allow);
        assert_eq!(gate.check("todo_read", None), Decision::Allow);
        assert_eq!(gate.check("load_skill", Some("review")), Decision::Allow);
        // Subagent delegation spends model calls: asks first.
        assert_eq!(gate.check("task", Some("inspect parser")), Decision::Ask);
        // LSP (code execution via build scripts) and web (egress) ask.
        assert_eq!(
            gate.check("lsp_diagnostics", Some("src/main.rs")),
            Decision::Ask
        );
        assert_eq!(
            gate.check("web_fetch", Some("https://example.com")),
            Decision::Ask
        );
        assert_eq!(gate.check("web_search", Some("rust lsp")), Decision::Ask);
        assert_eq!(gate.check("unknown-tool", None), Decision::Ask);
        // Round 218: asking the user needs no permission
        // prompt of its own, even with a pre-218 rule file
        // that has no question rule; an explicit deny wins.
        assert_eq!(gate.check("question", None), Decision::Allow);
        let mut old_file = PermissionGate::new();
        old_file.rules.retain(|r| r.tool != "question");
        assert_eq!(old_file.check("question", None), Decision::Allow);
        old_file.set_rule("question", None, Decision::Deny).unwrap();
        assert_eq!(old_file.check("question", None), Decision::Deny);
        // Round 241: doom_loop defaults to ask, and
        // an older rule file without the rule still
        // asks (no-match fallback, never allow).
        assert_eq!(gate.check("doom_loop", None), Decision::Ask);
        let mut old_file = PermissionGate::new();
        old_file.rules.retain(|r| r.tool != "doom_loop");
        assert_eq!(old_file.check("doom_loop", None), Decision::Ask);
        // Tool names match case-insensitively.
        assert_eq!(gate.check("READ", None), Decision::Allow);
    }

    #[test]
    fn pattern_rules_are_substring_scoped() {
        let mut gate = PermissionGate::new();
        gate.allow_always("bash", Some("cargo test")).unwrap();
        assert_eq!(
            gate.check("bash", Some("cargo test --lib")),
            Decision::Allow
        );
        assert_eq!(gate.check("bash", Some("rm -rf /")), Decision::Ask);
        assert_eq!(gate.check("bash", None), Decision::Ask);
        // A bash rule does not leak into other tools.
        assert_eq!(gate.check("write", Some("cargo test")), Decision::Ask);
    }

    #[test]
    fn allow_always_persists_and_reloads() {
        let path = temp_file();
        {
            let mut gate = PermissionGate::load(&path).unwrap();
            assert_eq!(gate.check("bash", Some("git status")), Decision::Ask);
            gate.allow_always("bash", Some("git status")).unwrap();
            gate.allow_always("edit", None).unwrap();
        }
        assert!(path.exists());
        let gate = PermissionGate::load(&path).unwrap();
        assert_eq!(
            gate.check("bash", Some("git status --short")),
            Decision::Allow
        );
        assert_eq!(gate.check("bash", Some("git push")), Decision::Ask);
        assert_eq!(gate.check("edit", Some("anything.rs")), Decision::Allow);
        // Defaults survived the round trip too.
        assert_eq!(gate.check("read", None), Decision::Allow);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn later_rules_override_earlier_and_deny_works() {
        let mut gate = PermissionGate::new();
        gate.allow_always("bash", None).unwrap();
        assert_eq!(gate.check("bash", Some("ls")), Decision::Allow);
        gate.deny_always("bash", Some("rm ")).unwrap();
        assert_eq!(gate.check("bash", Some("rm file")), Decision::Deny);
        assert_eq!(gate.check("bash", Some("ls")), Decision::Allow);
        // Re-setting the same tool+pattern replaces rather than stacks.
        let before = gate.rules().len();
        gate.allow_always("bash", Some("rm ")).unwrap();
        assert_eq!(gate.rules().len(), before);
        assert_eq!(gate.check("bash", Some("rm file")), Decision::Allow);
    }

    #[test]
    fn wildcard_and_bare_array_file() {
        let path = temp_file();
        std::fs::write(
            &path,
            r#"[{"tool":"*","decision":"deny"},{"tool":"read","decision":"allow"}]"#,
        )
        .unwrap();
        let gate = PermissionGate::load(&path).unwrap();
        assert_eq!(gate.check("read", None), Decision::Allow);
        assert_eq!(gate.check("bash", Some("ls")), Decision::Deny);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_to_creates_parent_dirs() {
        let dir = std::env::temp_dir().join(format!("boc-perms-{}", uuid::Uuid::new_v4()));
        let path = dir.join("nested/permissions.json");
        PermissionGate::new().save_to(&path).unwrap();
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_rule_revokes_allow_always_and_persists() {
        let path = temp_file();
        {
            let mut gate = PermissionGate::load(&path).unwrap();
            gate.allow_always("bash", None).unwrap();
            gate.allow_always("bash", Some("cargo test")).unwrap();
            assert_eq!(gate.check("bash", Some("ls")), Decision::Allow);
            // Removing the unscoped rule keeps the scoped one.
            assert!(gate.remove_rule("BASH", None).unwrap());
            assert_eq!(gate.check("bash", Some("ls")), Decision::Ask);
            assert_eq!(
                gate.check("bash", Some("cargo test --lib")),
                Decision::Allow
            );
            // Removing again is a no-op, not an error.
            assert!(!gate.remove_rule("bash", None).unwrap());
            assert!(gate.remove_rule("bash", Some("cargo test")).unwrap());
        }
        let gate = PermissionGate::load(&path).unwrap();
        assert_eq!(gate.check("bash", Some("cargo test")), Decision::Ask);
        assert!(gate.custom_rules().is_empty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn reset_to_defaults_drops_custom_rules_only() {
        let mut gate = PermissionGate::new();
        gate.allow_always("bash", None).unwrap();
        gate.deny_always("web_fetch", None).unwrap();
        // Overriding a default is a custom rule too.
        gate.set_rule("read", None, Decision::Ask).unwrap();
        assert_eq!(gate.custom_rules().len(), 3);
        assert_eq!(gate.reset_to_defaults().unwrap(), 3);
        assert_eq!(gate.rules(), default_rules().as_slice());
        assert_eq!(gate.check("bash", Some("ls")), Decision::Ask);
        assert_eq!(gate.check("read", None), Decision::Allow);
    }

    #[test]
    fn explain_names_the_deciding_rule() {
        let mut gate = PermissionGate::new();
        gate.allow_always("bash", Some("cargo test")).unwrap();
        let (decision, rule) = gate.explain("bash", Some("cargo test --lib"));
        assert_eq!(decision, Decision::Allow);
        let rule = rule.expect("scoped rule decided");
        assert_eq!(rule.pattern.as_deref(), Some("cargo test"));
        assert!(!rule.is_default());
        // A default decides reads; nothing decides an unknown tool.
        let (decision, rule) = gate.explain("read", Some("src/main.rs"));
        assert_eq!(decision, Decision::Allow);
        assert!(rule.expect("default decided").is_default());
        let (decision, rule) = gate.explain("mcp__github__create_issue", None);
        assert_eq!(decision, Decision::Ask);
        assert!(rule.is_none());
    }

    #[test]
    fn validate_rule_input_rejects_bad_tokens() {
        assert_eq!(
            validate_rule_input(" bash ", Some(" cargo test ")).unwrap(),
            ("bash".to_string(), Some("cargo test".to_string()))
        );
        assert_eq!(
            validate_rule_input("*", Some("  ")).unwrap(),
            ("*".to_string(), None)
        );
        assert!(validate_rule_input("", None).is_err());
        assert!(validate_rule_input("bash -c", None).is_err());
        assert!(validate_rule_input(&"x".repeat(129), None).is_err());
        assert!(validate_rule_input("bash", Some(&"x".repeat(513))).is_err());
        assert_eq!(Decision::parse(" ALLOW "), Some(Decision::Allow));
        assert_eq!(Decision::parse("sometimes"), None);
        assert_eq!(Decision::Deny.as_str(), "deny");
    }

    #[test]
    fn overlay_tightens_only_unless_it_may_loosen() {
        // Project agent (can_loosen = false): deny/ask
        // tighten, allow never loosens a base ask, and
        // a base deny stands.
        let overlay = PermissionOverlay::new(
            vec![
                Rule::new("edit", None, Decision::Deny),
                Rule::new("bash", None, Decision::Allow),
                Rule::new("read", None, Decision::Ask),
            ],
            false,
        );
        let gate = PermissionGate::new().with_overlay(overlay);
        assert_eq!(gate.check("edit", Some("src/main.rs")), Decision::Deny);
        assert_eq!(gate.check("bash", Some("ls")), Decision::Ask);
        assert_eq!(gate.check("read", Some("src/main.rs")), Decision::Ask);
        assert_eq!(gate.check("search", Some("TODO")), Decision::Allow);
        // explain() still reports the persisted base.
        assert_eq!(gate.explain("edit", None).0, Decision::Ask);

        // User-config agent (can_loosen = true): its
        // allow beats the base ask, as OpenCode does.
        let overlay = PermissionOverlay::new(vec![Rule::new("bash", None, Decision::Allow)], true);
        let gate = PermissionGate::new().with_overlay(overlay);
        assert_eq!(gate.check("bash", Some("ls")), Decision::Allow);
    }

    #[test]
    fn overlay_patterns_are_globs_and_last_match_wins() {
        let overlay = PermissionOverlay::new(
            vec![
                Rule::new("bash", Some("*"), Decision::Deny),
                Rule::new("bash", Some("git status*"), Decision::Ask),
                Rule::new("edit", Some("*.env"), Decision::Deny),
                Rule::new("mcp__github__*", None, Decision::Deny),
            ],
            false,
        );
        // Last matching rule wins: git status asks,
        // every other command is denied.
        assert_eq!(
            overlay.decision_for("bash", Some("git status --short")),
            Some(Decision::Ask)
        );
        assert_eq!(
            overlay.decision_for("bash", Some("rm file")),
            Some(Decision::Deny)
        );
        // No-slash pattern matches the basename.
        assert_eq!(
            overlay.decision_for("edit", Some("config/.env")),
            Some(Decision::Deny)
        );
        assert_eq!(overlay.decision_for("edit", Some("src/main.rs")), None);
        // Tool-name globs cover MCP namespaces.
        assert_eq!(
            overlay.decision_for("mcp__github__create_issue", None),
            Some(Decision::Deny)
        );
        assert_eq!(overlay.decision_for("mcp__drive__list", None), None);
        assert!(glob_match("a*c", "abbbc"));
        assert!(glob_match("a?c", "abc"));
        assert!(!glob_match("a?c", "ac"));
        assert!(!glob_match("*.rs", "src/main.rs.bak"));
        assert!(glob_match("*", ""));
    }

    #[test]
    fn overlay_is_never_persisted() {
        let path = temp_file();
        let gate = PermissionGate::load(&path)
            .unwrap()
            .with_overlay(PermissionOverlay::new(
                vec![Rule::new("bash", None, Decision::Deny)],
                false,
            ));
        gate.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("deny"), "{text}");
        let reloaded = PermissionGate::load(&path).unwrap();
        assert!(reloaded.overlay().is_none());
        assert_eq!(reloaded.check("bash", Some("ls")), Decision::Ask);
        // An empty overlay attaches nothing.
        let gate = PermissionGate::new().with_overlay(PermissionOverlay::new(vec![], true));
        assert!(gate.overlay().is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn layered_overlays_neither_loosens_the_other() {
        // Round 220: primary + subagent overlays. Any
        // deny denies, any ask asks, and an allow
        // loosens only from a may-loosen layer when
        // no sibling layer asks/denies.
        let rule = |decision| Rule::new("read", None, decision);
        let project_deny = PermissionOverlay::new(vec![rule(Decision::Deny)], false);
        let user_allow = PermissionOverlay::new(vec![rule(Decision::Allow)], true);
        let layered = project_deny.clone().layered(user_allow.clone());
        assert_eq!(
            layered.combine(Decision::Ask, "read", Some("x")),
            Decision::Deny,
            "user subagent allow cannot erase primary deny"
        );
        let layered = user_allow
            .clone()
            .layered(PermissionOverlay::new(vec![rule(Decision::Ask)], false));
        assert_eq!(
            layered.combine(Decision::Allow, "read", Some("x")),
            Decision::Ask,
            "sibling ask is not erased by allow"
        );
        // Single-layer round-217 behaviour preserved.
        assert_eq!(
            user_allow.combine(Decision::Deny, "read", Some("x")),
            Decision::Allow
        );
        let project_ask = PermissionOverlay::new(vec![rule(Decision::Ask)], false);
        assert_eq!(
            project_ask.combine(Decision::Deny, "read", Some("x")),
            Decision::Deny
        );
        assert_eq!(
            project_ask.combine(Decision::Allow, "read", Some("x")),
            Decision::Ask
        );
        let project_allow = PermissionOverlay::new(vec![rule(Decision::Allow)], false);
        assert_eq!(
            project_allow.combine(Decision::Ask, "read", Some("x")),
            Decision::Ask,
            "tighten-only allow never loosens the base"
        );
    }

    #[test]
    fn without_overlay_stops_the_leak_into_later_turns() {
        // Round 219: the desktop shell puts the turn's
        // gate back into app state; stripping the
        // overlay there is what keeps a custom agent's
        // restrictions scoped to its own turn.
        let gate = PermissionGate::new().with_overlay(PermissionOverlay::new(
            vec![Rule::new("bash", None, Decision::Deny)],
            false,
        ));
        assert_eq!(gate.check("bash", Some("ls")), Decision::Deny);
        let gate = gate.without_overlay();
        assert!(gate.overlay().is_none());
        assert_eq!(gate.check("bash", Some("ls")), Decision::Ask);
    }

    #[test]
    fn with_overlay_layers_config_and_agent_overlays() {
        // Round 228: config layers first, agent map
        // second — a project config deny survives a
        // user agent allow, a trusted config allow
        // loosens the base, and an agent ask is not
        // erased by that allow.
        let gate = PermissionGate::new()
            .with_overlay(PermissionOverlay::new(
                vec![Rule::new("bash", None, Decision::Deny)],
                false,
            ))
            .with_overlay(PermissionOverlay::new(
                vec![Rule::new("bash", None, Decision::Allow)],
                true,
            ));
        assert_eq!(gate.check("bash", Some("ls")), Decision::Deny);
        let gate = PermissionGate::new()
            .with_overlay(PermissionOverlay::new(
                vec![Rule::new("bash", None, Decision::Allow)],
                true,
            ))
            .with_overlay(PermissionOverlay::new(
                vec![Rule::new("bash", None, Decision::Ask)],
                false,
            ));
        assert_eq!(gate.check("bash", Some("ls")), Decision::Ask);
        // Empty overlays attach nothing, even layered.
        let gate = PermissionGate::new()
            .with_overlay(PermissionOverlay::empty())
            .with_overlay(PermissionOverlay::new(vec![], true));
        assert!(gate.overlay().is_none());
        assert!(PermissionOverlay::empty().is_empty());
    }

    #[test]
    fn policy_hard_deny_beats_allow_and_overlay() {
        // Round 240: a tool.use deny refuses even
        // where persisted rules + a may-loosen
        // overlay allow; without_policies restores.
        let mut warnings = Vec::new();
        let root: serde_json::Map<String, serde_json::Value> = serde_json::from_str(
            r#"{"policies":[{"action":"tool.use","resource":"shell:git push *","effect":"deny"}]}"#,
        )
        .unwrap();
        let policies = crate::policies::PolicySettings {
            statements: crate::policies::parse_policies_root(&root, "user", &mut warnings),
        };
        let mut gate = PermissionGate::new();
        gate.set_rule("bash", None, Decision::Allow).unwrap();
        let gate = gate
            .with_overlay(PermissionOverlay::new(
                vec![Rule::new("bash", None, Decision::Allow)],
                true,
            ))
            .with_policies(policies);
        assert_eq!(gate.check("bash", Some("git push")), Decision::Deny);
        assert_eq!(gate.check("bash", Some("git status")), Decision::Allow);
        let gate = gate.without_policies();
        assert!(gate.policies().is_none());
        assert_eq!(gate.check("bash", Some("git push")), Decision::Allow);
    }
}
