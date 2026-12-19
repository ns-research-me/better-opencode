//! `boc doctor`: read-only first-run / troubleshooting diagnostics.
//!
//! Answers "why doesn't this work yet?" without changing anything:
//! config dir + `config.json` sanity, `mcp.json` parse, the sessions
//! database (opened strictly read-only, `PRAGMA quick_check`; a
//! database still at the pre-round-25 shell location, or a second
//! one beside the canonical file, is reported, never moved),
//! provider API keys (presence only — values are never read into the
//! report, let alone printed), external tools the app shells out to
//! (git, npx/uvx for local MCP servers, language servers), and the
//! project folder (git repo? project hooks present/enabled?).
//!
//! Doctor never writes: it does not create the config dir, migrate
//! the database, connect to a provider or MCP server, or touch the
//! OS keyring (so a key saved in Settings is reported as "may still
//! be in the keyring", never as missing-and-therefore-broken).
//! Exit-code contract for the CLI: non-zero only when a check
//! actually failed; warnings are things to look at, not breakage.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config::{endpoint_problem, redact_url, AppConfig};
use crate::hooks::{project_hooks_enabled, ENABLE_PROJECT_HOOKS_ENV};
use crate::lsp::{all_server_statuses, find_on_path, LspServerStatus};
use crate::provider::presets;

/// Outcome of one diagnostic check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    /// Working as expected.
    Ok,
    /// Worth a look; the app still runs (e.g. no API key in env).
    Warn,
    /// Broken: something the app needs will not work until fixed.
    Fail,
    /// Neutral fact (e.g. "no sessions yet").
    Info,
}

impl CheckStatus {
    pub fn label(self) -> &'static str {
        match self {
            CheckStatus::Ok => "ok",
            CheckStatus::Warn => "warn",
            CheckStatus::Fail => "FAIL",
            CheckStatus::Info => "info",
        }
    }
}

/// One line of the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DoctorCheck {
    /// Stable machine id, e.g. `"config-json"` (for `--json` users).
    pub id: String,
    pub label: String,
    pub status: CheckStatus,
    pub detail: String,
    /// What to do about it, when there is something to do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl DoctorCheck {
    fn new(
        id: &str,
        label: &str,
        status: CheckStatus,
        detail: impl Into<String>,
        hint: Option<&str>,
    ) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
            status,
            detail: detail.into(),
            hint: hint.map(str::to_string),
        }
    }
}

/// The whole report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DoctorReport {
    /// `boc-core` crate version that produced the report.
    pub version: String,
    pub checks: Vec<DoctorCheck>,
}

impl DoctorReport {
    pub fn count(&self, status: CheckStatus) -> usize {
        self.checks.iter().filter(|c| c.status == status).count()
    }

    /// True when nothing actually failed (warnings/info are fine).
    /// This is the CLI exit-code contract.
    pub fn is_healthy(&self) -> bool {
        self.count(CheckStatus::Fail) == 0
    }

    pub fn check(&self, id: &str) -> Option<&DoctorCheck> {
        self.checks.iter().find(|c| c.id == id)
    }

    /// Plain-text rendering for the terminal. Contains no secret
    /// values: key checks report presence only, by construction.
    pub fn render_text(&self) -> String {
        let mut out = format!(
            "Better OpenCode doctor (core {})\n\
             Read-only: nothing was created, changed, connected to, or sent.\n\n",
            self.version
        );
        for check in &self.checks {
            out.push_str(&format!(
                "[{:<4}] {}: {}\n",
                check.status.label(),
                check.label,
                check.detail
            ));
            if let Some(hint) = &check.hint {
                out.push_str(&format!("       -> {hint}\n"));
            }
        }
        out.push_str(&format!(
            "\n{} ok, {} warning(s), {} failure(s), {} info\n",
            self.count(CheckStatus::Ok),
            self.count(CheckStatus::Warn),
            self.count(CheckStatus::Fail),
            self.count(CheckStatus::Info),
        ));
        if self.is_healthy() {
            out.push_str("No failures. Warnings above are optional fixes.\n");
        } else {
            out.push_str("Failures above need fixing before the app can work fully.\n");
        }
        out
    }
}

/// Where to look.
#[derive(Debug, Clone)]
pub struct DoctorOptions {
    pub config_dir: PathBuf,
    /// Project folder to inspect; `None` skips the project checks.
    pub project_root: Option<PathBuf>,
    /// Pre-round-25 shell database location
    /// (`crate::paths::legacy_sessions_db_path`), checked
    /// read-only: doctor reports a pending migration or a second
    /// database, but never moves anything itself.
    pub legacy_sessions_db: Option<PathBuf>,
}

/// Run every check against the real environment (env vars, `PATH`,
/// language servers). Read-only; see module docs.
pub fn run_doctor(options: &DoctorOptions) -> DoctorReport {
    run_doctor_with(
        options,
        &|name| std::env::var(name).ok(),
        &find_on_path,
        &all_server_statuses(),
    )
}

/// [`run_doctor`] with injectable environment, for tests.
fn run_doctor_with(
    options: &DoctorOptions,
    env: &dyn Fn(&str) -> Option<String>,
    find_tool: &dyn Fn(&str) -> Option<PathBuf>,
    lsp_statuses: &[LspServerStatus],
) -> DoctorReport {
    let mut checks = Vec::new();
    let config_dir = &options.config_dir;

    // --- config dir -------------------------------------------------
    if config_dir.is_dir() {
        let readonly = std::fs::metadata(config_dir)
            .map(|m| m.permissions().readonly())
            .unwrap_or(false);
        if readonly {
            checks.push(DoctorCheck::new(
                "config-dir",
                "Config directory",
                CheckStatus::Warn,
                format!("{} exists but is read-only", config_dir.display()),
                Some("Settings, sessions and MCP installs cannot be saved until it is writable."),
            ));
        } else {
            checks.push(DoctorCheck::new(
                "config-dir",
                "Config directory",
                CheckStatus::Ok,
                config_dir.display().to_string(),
                None,
            ));
        }
    } else if config_dir.exists() {
        checks.push(DoctorCheck::new(
            "config-dir",
            "Config directory",
            CheckStatus::Fail,
            format!("{} exists but is not a directory", config_dir.display()),
            Some("Move that file aside; the app needs this path as a folder."),
        ));
    } else {
        checks.push(DoctorCheck::new(
            "config-dir",
            "Config directory",
            CheckStatus::Info,
            format!("{} does not exist yet", config_dir.display()),
            Some("Normal before first run; it is created when settings/sessions are first saved."),
        ));
    }

    // --- config.json ------------------------------------------------
    let config_path = config_dir.join("config.json");
    let config = if config_path.exists() {
        match AppConfig::load(config_dir) {
            Ok(config) => {
                checks.push(DoctorCheck::new(
                    "config-json",
                    "config.json",
                    CheckStatus::Ok,
                    format!(
                        "parses: {} provider(s), {} MCP server(s) configured{}",
                        config.providers.len(),
                        config.mcp.len(),
                        match &config.default_model {
                            Some(model) => format!(", default model {model}"),
                            None => String::new(),
                        }
                    ),
                    None,
                ));
                Some(config)
            }
            Err(err) => {
                checks.push(DoctorCheck::new(
                    "config-json",
                    "config.json",
                    CheckStatus::Fail,
                    format!("{} does not parse: {err:#}", config_path.display()),
                    Some("Fix the JSON (or move the file aside to start from defaults)."),
                ));
                None
            }
        }
    } else {
        checks.push(DoctorCheck::new(
            "config-json",
            "config.json",
            CheckStatus::Info,
            "not present yet (defaults apply)",
            None,
        ));
        Some(AppConfig::default())
    };

    if let Some(config) = &config {
        check_config_contents(config, env, &mut checks);
        // Round 226: live merged trusted OpenCode
        // config (providers/default model/MCP from
        // global / OPENCODE_CONFIG under the user's
        // own; project keys ignored with a warning).
        // Read-only, names/sources only.
        let home = env("HOME")
            .or_else(|| env("USERPROFILE"))
            .map(PathBuf::from);
        let global = crate::agents::global_opencode_dir(home.as_deref(), env);
        let custom = env("OPENCODE_CONFIG")
            .filter(|v| !v.trim().is_empty())
            .map(|v| PathBuf::from(v.trim()));
        let merged = crate::merged_config::discover_merged_config_with_global(
            options.project_root.as_deref(),
            config,
            global.as_deref(),
            custom.as_deref(),
            env,
        );
        let trusted_providers: Vec<&str> = merged
            .provider_sources
            .iter()
            .filter(|(_, source)| source.as_str() != "user")
            .map(|(id, _)| id.as_str())
            .collect();
        let detail = format!(
            "{} trusted-layer provider(s){}, {} trusted MCP server(s){}, \
             default model {}{}",
            trusted_providers.len(),
            if trusted_providers.is_empty() {
                String::new()
            } else {
                format!(" ({})", trusted_providers.join(", "))
            },
            merged.trusted_mcp_servers.len(),
            if merged.trusted_mcp_servers.is_empty() {
                String::new()
            } else {
                format!(
                    " ({})",
                    merged
                        .trusted_mcp_servers
                        .iter()
                        .map(|s| s.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            merged
                .config
                .default_model
                .as_deref()
                .unwrap_or("not configured"),
            merged
                .default_model_source
                .as_deref()
                .map(|source| format!(" (from {source})"))
                .unwrap_or_default()
        );
        // Round 228: permission layers, sources /
        // tool names / counts / trust only.
        let detail = format!(
            "{detail}; permission/permissions layers: {}",
            if merged.permission_layers.is_empty() {
                "none".to_string()
            } else {
                merged
                    .permission_layers
                    .iter()
                    .map(|layer| {
                        format!(
                            "{} ({} rule(s) for {}; {})",
                            layer.source,
                            layer.rules,
                            layer.tools.join(", "),
                            if layer.can_loosen {
                                "may loosen"
                            } else {
                                "tighten only"
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        );
        // Round 229: effective default agent, resolved
        // against the catalog so an invalid default is
        // a warning here, not a surprise per turn.
        let default_agent_warning = merged.config.default_agent.as_ref().and_then(|name| {
            let catalog = crate::agents::discover_agents_with_global(
                options.project_root.as_deref(),
                config_dir,
                global.as_deref(),
                custom.as_deref(),
            );
            match crate::agents::resolve_default_agent(
                &catalog,
                Some(name),
                merged.default_agent_source.as_deref().unwrap_or("config"),
                merged.default_agent_from_project,
                false,
            ) {
                Ok(outcome) => outcome.warning,
                Err(err) => Some(err),
            }
        });
        let detail = format!(
            "{detail}; default_agent {}{}",
            merged
                .config
                .default_agent
                .as_deref()
                .unwrap_or("not configured"),
            merged
                .default_agent_source
                .as_deref()
                .map(|source| format!(" (from {source})"))
                .unwrap_or_default()
        );
        // Round 232: configured instruction
        // entries, count + layers only.
        let detail = format!(
            "{detail}; instructions {} entr{} from {} layer(s)",
            merged.instructions.len(),
            if merged.instructions.len() == 1 {
                "y"
            } else {
                "ies"
            },
            merged
                .instructions
                .iter()
                .map(|e| e.source.as_str())
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        );
        // Round 265: configured skill directory
        // entries, count + layers only.
        let detail = format!(
            "{detail}; skills {} entr{} from {} layer(s)",
            merged.skills.len(),
            if merged.skills.len() == 1 { "y" } else { "ies" },
            merged
                .skills
                .iter()
                .map(|e| e.source.as_str())
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        );
        // Round 233: effective compaction settings,
        // values + sources only.
        let detail = format!(
            "{detail}; compaction auto {}{}, prune {}{}, reserved {}{}, buffer {}{}, keep.tokens {}{}, tail_turns {}{}",
            merged
                .compaction
                .auto
                .map(|f| f.to_string())
                .unwrap_or_else(|| "default (on)".to_string()),
            merged
                .compaction
                .auto_source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default(),
            merged
                .compaction
                .prune
                .map(|f| f.to_string())
                .unwrap_or_else(|| "default (off)".to_string()),
            merged
                .compaction
                .prune_source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default(),
            merged
                .compaction
                .reserved
                .map(|r| r.to_string())
                .unwrap_or_else(|| "not set".to_string()),
            merged
                .compaction
                .reserved_source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default(),
            // Round 263: buffer / keep.tokens.
            merged
                .compaction
                .buffer
                .map(|b| b.display())
                .unwrap_or_else(|| "not set".to_string()),
            merged
                .compaction
                .buffer_source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default(),
            merged
                .compaction
                .keep_tokens
                .map(|k| k.to_string())
                .unwrap_or_else(|| "not set".to_string()),
            merged
                .compaction
                .keep_source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default(),
            // Round 264: tail_turns.
            merged
                .compaction
                .tail_turns
                .map(|t| t.to_string())
                .unwrap_or_else(|| "not set".to_string()),
            merged
                .compaction
                .tail_source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default(),
        );
        // Round 234: effective snapshots setting.
        let detail = format!(
            "{detail}; snapshots {}{}",
            merged
                .snapshots
                .enabled
                .map(|f| f.to_string())
                .unwrap_or_else(|| "default (on)".to_string()),
            merged
                .snapshots
                .source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default(),
        );
        // Round 235: effective tool_output
        // limits, values + sources only.
        let detail = format!(
            "{detail}; tool_output max_lines {}{}, max_bytes {}{}",
            merged.tool_output.effective_max_lines(),
            merged
                .tool_output
                .max_lines_source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_else(|| " (default)".to_string()),
            merged.tool_output.effective_max_bytes(),
            merged
                .tool_output
                .max_bytes_source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_else(|| " (default)".to_string()),
        );
        // Round 236: effective shell + source.
        let detail = format!(
            "{detail}; shell {}{}",
            merged
                .shell
                .shell
                .as_deref()
                .unwrap_or("default (platform)"),
            merged
                .shell
                .source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default(),
        );
        // Round 237: effective top-level `tools`
        // entries, names/booleans/sources only.
        let detail = format!(
            "{detail}; tools {}",
            if merged.tools.entries.is_empty() {
                "not configured (all tools enabled)".to_string()
            } else {
                merged
                    .tools
                    .entries
                    .iter()
                    .map(|entry| {
                        format!("{}={} (from {})", entry.name, entry.enabled, entry.source)
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        );
        // Round 238: effective `watcher.ignore`
        // patterns, globs/sources only.
        let detail = format!(
            "{detail}; watcher.ignore {}",
            if merged.watcher.entries.is_empty() {
                "not configured".to_string()
            } else {
                merged
                    .watcher
                    .entries
                    .iter()
                    .map(|entry| format!("{} (from {})", entry.pattern, entry.source))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        );
        // Round 239: effective update mode +
        // source (mode name only).
        let detail = format!(
            "{detail}; update {}{}",
            merged.update.effective_mode().as_str(),
            merged
                .update
                .source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_else(|| " (default)".to_string()),
        );
        // Round 240: effective policies, counts
        // by action/effect/source only (resource
        // patterns never shown).
        let detail = format!("{detail}; policies {}", merged.policies.describe());
        // Round 260: effective global MCP timeout
        // defaults, counts/sources only.
        let detail = format!(
            "{detail}; mcp.timeout {}",
            if merged.mcp_timeouts.is_empty() {
                "not configured".to_string()
            } else {
                [
                    (
                        "startup",
                        merged.mcp_timeouts.startup_ms,
                        &merged.mcp_timeouts.startup_source,
                    ),
                    (
                        "catalog",
                        merged.mcp_timeouts.catalog_ms,
                        &merged.mcp_timeouts.catalog_source,
                    ),
                    (
                        "execution",
                        merged.mcp_timeouts.execution_ms,
                        &merged.mcp_timeouts.execution_source,
                    ),
                ]
                .into_iter()
                .filter_map(|(field, ms, source)| {
                    ms.map(|ms| {
                        format!(
                            "{field} {ms}ms (from {})",
                            source.as_deref().unwrap_or("config")
                        )
                    })
                })
                .collect::<Vec<_>>()
                .join(", ")
            }
        );
        // Round 279: effective `lsp` config, ids/
        // flags/sources/env names/presence only.
        let detail = format!("{detail}; lsp {}", merged.lsp.describe());
        // Round 289: effective worktree.directory
        // + source (the user's configured parent
        // for new worktrees; absent = sibling
        // default).
        let detail = format!(
            "{detail}; worktree.directory {}{}",
            merged
                .worktree
                .directory
                .as_deref()
                .unwrap_or("sibling default"),
            merged
                .worktree
                .source
                .as_deref()
                .map(|s| format!(" (from {s})"))
                .unwrap_or_default(),
        );
        // Round 290: effective subagent_depth
        // (configured/effective/source; 0 = no
        // subagent launches, above 1 caps at 1).
        let detail = format!(
            "{detail}; subagent_depth {}",
            merged.subagent_depth.describe()
        );
        // Round 291: effective attachment.image
        // limits (counts/boolean/sources only;
        // oversized images refuse, not resize).
        let detail = format!("{detail}; {}", merged.attachment.describe());
        // Round 227: effective provider lists, ids only.
        let detail = format!(
            "{detail}; disabled_providers [{}], enabled_providers {}",
            merged.config.disabled_providers.join(", "),
            match &merged.config.enabled_providers {
                Some(list) => format!("[{}]", list.join(", ")),
                None => "not set".to_string(),
            }
        );
        if merged.warnings.is_empty() && default_agent_warning.is_none() {
            checks.push(DoctorCheck::new(
                "merged-config",
                "Merged OpenCode config",
                if trusted_providers.is_empty() && merged.trusted_mcp_servers.is_empty() {
                    CheckStatus::Info
                } else {
                    CheckStatus::Ok
                },
                detail,
                None,
            ));
        } else {
            checks.push(DoctorCheck::new(
                "merged-config",
                "Merged OpenCode config",
                CheckStatus::Warn,
                format!(
                    "{detail}; {}",
                    merged
                        .warnings
                        .iter()
                        .cloned()
                        .chain(default_agent_warning.iter().cloned())
                        .collect::<Vec<_>>()
                        .join("; ")
                ),
                Some(
                    "Project provider/mcp/model keys are ignored by design; \
                     move them to global/user config or run `boc import` yourself.",
                ),
            ));
        }
    }

    // --- mcp.json (one-click installs) ------------------------------
    match crate::mcp::installed_ids(config_dir) {
        Ok(ids) if ids.is_empty() => checks.push(DoctorCheck::new(
            "mcp-json",
            "mcp.json",
            CheckStatus::Info,
            "no MCP servers installed yet",
            Some("Connect one from the app's MCP catalog (one click, no JSON editing)."),
        )),
        Ok(ids) => {
            let known: BTreeSet<String> = crate::mcp::catalog().into_iter().map(|e| e.id).collect();
            let custom: Vec<&String> = ids.iter().filter(|id| !known.contains(*id)).collect();
            checks.push(DoctorCheck::new(
                "mcp-json",
                "mcp.json",
                CheckStatus::Ok,
                format!(
                    "{} server(s) installed: {}{}",
                    ids.len(),
                    ids.join(", "),
                    if custom.is_empty() {
                        String::new()
                    } else {
                        format!(
                            " ({} not in the built-in catalog — custom entries are fine)",
                            custom.len()
                        )
                    }
                ),
                None,
            ));
        }
        Err(err) => checks.push(DoctorCheck::new(
            "mcp-json",
            "mcp.json",
            CheckStatus::Fail,
            format!("does not parse: {err:#}"),
            Some("Fix the JSON (or move the file aside; catalog installs recreate it)."),
        )),
    }

    // --- sessions database ------------------------------------------
    checks.push(check_sessions_db(
        &crate::paths::canonical_sessions_db_path(config_dir),
        options.legacy_sessions_db.as_deref(),
    ));

    // --- provider API keys (presence only) --------------------------
    checks.push(check_provider_keys(config.as_ref(), env));

    // --- external tools ---------------------------------------------
    checks.push(match find_tool("git") {
        Some(path) => DoctorCheck::new(
            "git",
            "git",
            CheckStatus::Ok,
            format!("found at {}", path.display()),
            None,
        ),
        None => DoctorCheck::new(
            "git",
            "git",
            CheckStatus::Warn,
            "not found on PATH",
            Some("Chat still works; git tools and worktree sessions need git installed."),
        ),
    });
    for (id, tool, why) in [
        (
            "npx",
            "npx",
            "the Filesystem MCP server runs via npx (Node.js)",
        ),
        ("uvx", "uvx", "the Git MCP server runs via uvx (uv)"),
    ] {
        checks.push(match find_tool(tool) {
            Some(path) => DoctorCheck::new(
                id,
                tool,
                CheckStatus::Ok,
                format!("found at {}", path.display()),
                None,
            ),
            None => DoctorCheck::new(
                id,
                tool,
                CheckStatus::Info,
                format!("not found on PATH — only needed if you connect that server ({why})"),
                None,
            ),
        });
    }
    // Round 283: 28 catalog servers — found or
    // misconfigured ones list individually, the
    // not-installed remainder is one info check
    // (optional, never downloaded here).
    let mut not_installed: Vec<&str> = Vec::new();
    for status in lsp_statuses {
        if status.found.is_none() && status.override_error.is_none() {
            not_installed.push(status.language.id());
            continue;
        }
        let (check_status, hint) = match (&status.found, &status.override_error) {
            (Some(_), _) => (CheckStatus::Ok, None),
            _ => (
                CheckStatus::Warn,
                Some("Fix or unset the override env var; doctor did not fall back to PATH."),
            ),
        };
        checks.push(DoctorCheck::new(
            &format!("lsp-{}", status.language.id()),
            &format!("Language server ({})", status.language.id()),
            check_status,
            status.describe(),
            hint,
        ));
    }
    if !not_installed.is_empty() {
        checks.push(DoctorCheck::new(
            "lsp-catalog",
            "Language servers (catalog)",
            CheckStatus::Info,
            format!(
                "{} of {} built-in catalog servers not installed: {}",
                not_installed.len(),
                lsp_statuses.len(),
                not_installed.join(", ")
            ),
            Some(
                "Optional: a server runs only when its command is already \
                 installed; servers are never downloaded here.",
            ),
        ));
    }

    // --- project folder ---------------------------------------------
    if let Some(root) = &options.project_root {
        check_project(root, config.as_ref(), env, &mut checks);
    }

    DoctorReport {
        version: env!("CARGO_PKG_VERSION").to_string(),
        checks,
    }
}

/// Sanity checks inside a parsed `config.json`: duplicate/empty
/// provider ids, literal keys on disk, cleartext endpoints, a
/// default model pointing at an unknown provider.
fn check_config_contents(
    config: &AppConfig,
    env: &dyn Fn(&str) -> Option<String>,
    checks: &mut Vec<DoctorCheck>,
) {
    let mut seen = BTreeSet::new();
    let mut problems: Vec<String> = Vec::new();
    for provider in &config.providers {
        if provider.id.trim().is_empty() {
            problems.push("a provider has an empty id".to_string());
        } else if !seen.insert(provider.id.clone()) {
            problems.push(format!("duplicate provider id {:?}", provider.id));
        }
        if provider
            .api_key
            .as_deref()
            .is_some_and(|k| !k.trim().is_empty())
        {
            // Presence only; the value never enters the report.
            checks.push(DoctorCheck::new(
                "literal-api-key",
                "Literal API key in config.json",
                CheckStatus::Warn,
                format!(
                    "provider {:?} stores its API key in plain text in config.json",
                    provider.id
                ),
                Some(
                    "Prefer Settings (OS keyring) or api_key_env, then remove the literal key. \
                     If this file was ever shared/committed, rotate that key.",
                ),
            ));
        }
        if let Some(base_url) = provider
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
        {
            if let Some(problem) = endpoint_problem(base_url) {
                problems.push(format!("provider {:?}: {problem}", provider.id));
            }
        }
    }
    if let Some(default_model) = &config.default_model {
        if let Some((provider_id, _)) = default_model.split_once('/') {
            let known = presets().iter().any(|p| p.id == provider_id)
                || config.providers.iter().any(|p| p.id == provider_id);
            if !known {
                checks.push(DoctorCheck::new(
                    "default-model",
                    "Default model",
                    CheckStatus::Warn,
                    format!(
                        "{default_model:?} names provider {provider_id:?}, which is neither a \
                         built-in preset nor a configured provider"
                    ),
                    Some(
                        "Pick a model from a known provider, or add that provider to config.json.",
                    ),
                ));
            }
        }
    }
    if let Some(small_model) = &config.small_model {
        // Round 224: same unknown-provider warning as
        // default_model; a malformed value is named by
        // field only (never echoed).
        match small_model.split_once('/') {
            Some((provider_id, model)) if !provider_id.is_empty() && !model.is_empty() => {
                let known = presets().iter().any(|p| p.id == provider_id)
                    || config.providers.iter().any(|p| p.id == provider_id);
                if !known {
                    checks.push(DoctorCheck::new(
                        "small-model",
                        "Small model",
                        CheckStatus::Warn,
                        format!(
                            "small_model names provider {provider_id:?}, which is neither a \
                             built-in preset nor a configured provider — titles and \
                             compaction summaries use the turn model"
                        ),
                        Some(
                            "Pick a small model from a known provider, or add that provider to config.json.",
                        ),
                    ));
                }
            }
            _ => checks.push(DoctorCheck::new(
                "small-model",
                "Small model",
                CheckStatus::Warn,
                "small_model is not in \"<provider>/<model>\" form — titles and \
                 compaction summaries use the turn model",
                Some("Fix it with `boc config set small_model <provider>/<model>`."),
            )),
        }
    }
    if !problems.is_empty() {
        checks.push(DoctorCheck::new(
            "config-providers",
            "Configured providers",
            CheckStatus::Fail,
            problems.join("; "),
            Some("Fix config.json; the app refuses cleartext remote endpoints so keys are not leaked."),
        ));
    }
    if config.enable_project_hooks
        || env(ENABLE_PROJECT_HOOKS_ENV).is_some_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
    {
        checks.push(DoctorCheck::new(
            "project-hooks-enabled",
            "Project hooks",
            CheckStatus::Warn,
            "project hooks are ENABLED: .boc/hooks.json in any opened project runs shell commands",
            Some(
                "Only keep this on for projects you trust; disable in Settings → Project context.",
            ),
        ));
    }
    match &config.update_url {
        Some(url) => checks.push(DoctorCheck::new(
            "update-url",
            "Update check",
            CheckStatus::Info,
            format!(
                "manifest configured ({}); check-only, never installs",
                redact_url(url)
            ),
            None,
        )),
        None => checks.push(DoctorCheck::new(
            "update-url",
            "Update check",
            CheckStatus::Info,
            "no update manifest configured (the default; there is no release channel yet)",
            None,
        )),
    }
}

/// Sessions DB location + integrity. The canonical file is
/// `<config_dir>/sessions.db`; a database still at the legacy
/// (pre-round-25 shell) location, or a second one beside the
/// canonical file, is reported — doctor is read-only and never
/// performs the migration itself (the next app/CLI launch does).
fn check_sessions_db(canonical: &Path, legacy: Option<&Path>) -> DoctorCheck {
    use crate::paths::SessionsDbState;
    match crate::paths::inspect_sessions_db(canonical, legacy) {
        SessionsDbState::Neither => DoctorCheck::new(
            "sessions-db",
            "Sessions database",
            CheckStatus::Info,
            format!(
                "no sessions.db yet at {} (created with your first session)",
                canonical.display()
            ),
            None,
        ),
        SessionsDbState::CanonicalOnly => check_sessions_db_file(canonical),
        SessionsDbState::LegacyOnly => {
            let legacy = legacy.expect("LegacyOnly implies a legacy path");
            let mut check = check_sessions_db_file(legacy);
            if check.status == CheckStatus::Ok {
                check.status = CheckStatus::Warn;
            }
            check.detail = format!(
                "{} — still at the old desktop-shell location {}; the next app or CLI launch moves it to {} (doctor changes nothing)",
                check.detail,
                legacy.display(),
                canonical.display()
            );
            if check.status != CheckStatus::Fail {
                check.hint = Some(
                    "Close other copies of the app first, then launch the app or run `boc sessions` once to finish the move."
                        .to_string(),
                );
            }
            check
        }
        SessionsDbState::Both => {
            let legacy = legacy.expect("Both implies a legacy path");
            let mut check = check_sessions_db_file(canonical);
            if check.status == CheckStatus::Ok {
                check.status = CheckStatus::Warn;
            }
            check.detail = format!(
                "{} — a second sessions database also exists at {} and is left untouched; it may hold sessions this one does not",
                check.detail,
                legacy.display()
            );
            check.hint = Some(
                "Nothing is merged or deleted automatically. To combine them, export sessions from one database and import them into the other, then remove the old file yourself."
                    .to_string(),
            );
            check
        }
    }
}

/// One sessions DB file: header + strictly read-only open +
/// quick_check + session count. Never creates or migrates it.
fn check_sessions_db_file(path: &Path) -> DoctorCheck {
    let label = "Sessions database";
    if !path.exists() {
        return DoctorCheck::new(
            "sessions-db",
            label,
            CheckStatus::Info,
            "no sessions.db yet (created with your first session)",
            None,
        );
    }
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        return DoctorCheck::new(
            "sessions-db",
            label,
            CheckStatus::Warn,
            format!("{} is empty (0 bytes)", path.display()),
            Some("An empty file is not a database; move it aside and the app will recreate it."),
        );
    }
    let header_ok = std::fs::File::open(path)
        .and_then(|mut f| {
            use std::io::Read;
            let mut buf = [0u8; 16];
            f.read_exact(&mut buf).map(|_| buf)
        })
        .map(|buf| &buf == b"SQLite format 3\0")
        .unwrap_or(false);
    if !header_ok {
        return DoctorCheck::new(
            "sessions-db",
            label,
            CheckStatus::Fail,
            format!("{} is not a SQLite database", path.display()),
            Some("Move it aside (keep it if it might hold sessions you need) and restart."),
        );
    }
    let opened =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY);
    let conn = match opened {
        Ok(conn) => conn,
        Err(err) => {
            return DoctorCheck::new(
                "sessions-db",
                label,
                CheckStatus::Fail,
                format!("cannot open read-only: {err}"),
                Some("Check file permissions; another process may hold it locked."),
            )
        }
    };
    let quick: Result<String, _> = conn.query_row("PRAGMA quick_check", [], |row| row.get(0));
    match quick {
        Ok(result) if result == "ok" => {}
        Ok(result) => {
            return DoctorCheck::new(
                "sessions-db",
                label,
                CheckStatus::Fail,
                format!("integrity quick_check reports: {result}"),
                Some("Back the file up before anything else; it may be corrupt."),
            )
        }
        Err(err) => {
            return DoctorCheck::new(
                "sessions-db",
                label,
                CheckStatus::Fail,
                format!("integrity quick_check failed: {err}"),
                Some("Back the file up before anything else; it may be corrupt."),
            )
        }
    }
    let sessions: Option<i64> = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='sessions'",
            [],
            |row| row.get(0),
        )
        .ok()
        .filter(|tables: &i64| *tables > 0)
        .and_then(|_| {
            conn.query_row("SELECT count(*) FROM sessions", [], |row| row.get(0))
                .ok()
        });
    match sessions {
        Some(count) => DoctorCheck::new(
            "sessions-db",
            label,
            CheckStatus::Ok,
            format!(
                "integrity ok, {count} session(s), {} KiB",
                size.div_ceil(1024)
            ),
            None,
        ),
        None => DoctorCheck::new(
            "sessions-db",
            label,
            CheckStatus::Warn,
            "valid SQLite file, but no sessions table (not created by this app?)",
            Some("Move it aside if sessions fail to load; the app recreates its schema."),
        ),
    }
}

/// Which providers have a key available via env/config, presence
/// only. Doctor deliberately does not read the OS keyring, so
/// "not in env" is a warning with that caveat, never a failure.
fn check_provider_keys(
    config: Option<&AppConfig>,
    env: &dyn Fn(&str) -> Option<String>,
) -> DoctorCheck {
    let mut ready: Vec<String> = Vec::new();
    let mut waiting: Vec<String> = Vec::new();
    for preset in presets() {
        let Some(var) = &preset.api_key_env else {
            continue; // custom: key handling is the user's endpoint
        };
        let in_env = env(var).is_some_and(|v| !v.trim().is_empty());
        let configured = config
            .and_then(|c| c.provider(&preset.id))
            .is_some_and(|p| {
                p.api_key.as_deref().is_some_and(|k| !k.trim().is_empty())
                    // Round 299: any variable in the
                    // configured fallback chain counts.
                    || p.api_key_env_chain()
                        .iter()
                        .any(|name| env(name).is_some_and(|v| !v.trim().is_empty()))
            });
        if in_env || configured {
            ready.push(format!("{} ({var} set)", preset.name));
        } else {
            waiting.push(format!("{} ({var} not set)", preset.name));
        }
    }
    if ready.is_empty() {
        DoctorCheck::new(
            "provider-keys",
            "Provider API keys",
            CheckStatus::Warn,
            format!("none found in the environment: {}", waiting.join(", ")),
            Some(
                "Doctor does not read the OS keyring, so a key saved in Settings still counts. \
                 Otherwise set one env var above, or paste a key in Settings — with your own \
                 account/key (e.g. sign up to OpenCode Zen for its free limits).",
            ),
        )
    } else {
        DoctorCheck::new(
            "provider-keys",
            "Provider API keys",
            CheckStatus::Ok,
            format!(
                "ready: {}{}",
                ready.join(", "),
                if waiting.is_empty() {
                    String::new()
                } else {
                    format!("; not set: {}", waiting.join(", "))
                }
            ),
            Some("Values are never shown. Keys saved in Settings (OS keyring) are not read by doctor."),
        )
    }
}

fn check_project(
    root: &Path,
    config: Option<&AppConfig>,
    env: &dyn Fn(&str) -> Option<String>,
    checks: &mut Vec<DoctorCheck>,
) {
    if !root.is_dir() {
        checks.push(DoctorCheck::new(
            "project",
            "Project folder",
            CheckStatus::Fail,
            format!("{} is not an existing directory", root.display()),
            Some("Pass an existing folder: boc doctor [project-folder]."),
        ));
        return;
    }
    let is_git = root.join(".git").exists();
    checks.push(DoctorCheck::new(
        "project",
        "Project folder",
        CheckStatus::Ok,
        format!(
            "{}{}",
            root.display(),
            if is_git {
                " (git repository)"
            } else {
                " (not a git repository — chat works; git tools/worktrees unavailable)"
            }
        ),
        None,
    ));
    let mut context: Vec<&str> = Vec::new();
    if root.join("AGENTS.md").is_file() || root.join("CLAUDE.md").is_file() {
        context.push("AGENTS.md/CLAUDE.md instructions");
    }
    if root.join(".boc").join("commands").is_dir() {
        context.push("custom commands");
    }
    if root.join(".boc").join("skills").is_dir() {
        context.push("skills");
    }
    if root.join("MEMORY.md").is_file() || root.join(".boc").join("memory").is_dir() {
        context.push("memory files");
    }
    if !context.is_empty() {
        checks.push(DoctorCheck::new(
            "project-context",
            "Project context",
            CheckStatus::Info,
            format!("found: {}", context.join(", ")),
            None,
        ));
    }
    if root.join(".boc").join("hooks.json").is_file() {
        let enabled = project_hooks_enabled(
            config.map(|c| c.enable_project_hooks).unwrap_or(false),
            env(ENABLE_PROJECT_HOOKS_ENV).as_deref(),
        );
        checks.push(DoctorCheck::new(
            "project-hooks",
            "Project hooks file",
            if enabled {
                CheckStatus::Warn
            } else {
                CheckStatus::Info
            },
            if enabled {
                ".boc/hooks.json present and ENABLED — its shell commands run on agent events"
                    .to_string()
            } else {
                ".boc/hooks.json present but disabled (the safe default)".to_string()
            },
            if enabled {
                Some("Only keep enabled for projects you trust.")
            } else {
                Some("Enable in Settings → Project context only if you trust this project.")
            },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-doctor-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(
        config_dir: &Path,
        project: Option<&Path>,
        env_map: BTreeMap<String, String>,
    ) -> DoctorReport {
        run_doctor_with(
            &DoctorOptions {
                config_dir: config_dir.to_path_buf(),
                project_root: project.map(Path::to_path_buf),
                legacy_sessions_db: None,
            },
            &|name| env_map.get(name).cloned(),
            &|tool| (tool == "git").then(|| PathBuf::from("/usr/bin/git")),
            &[],
        )
    }

    #[test]
    fn fresh_install_is_healthy_with_warnings_not_failures() {
        let base = temp_dir("fresh");
        let config_dir = base.join("does-not-exist-yet");
        let report = run(&config_dir, Some(&base), BTreeMap::new());
        assert!(report.is_healthy(), "{}", report.render_text());
        assert_eq!(
            report.check("config-dir").unwrap().status,
            CheckStatus::Info
        );
        assert_eq!(
            report.check("provider-keys").unwrap().status,
            CheckStatus::Warn
        );
        // Doctor is read-only: it must not create the config dir.
        assert!(!config_dir.exists());
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn broken_config_and_mcp_json_fail_without_leaking_secrets() {
        let dir = temp_dir("broken");
        std::fs::write(dir.join("config.json"), "{not json").unwrap();
        std::fs::write(dir.join("mcp.json"), "[also not").unwrap();
        let env = BTreeMap::from([(
            "INFERWAY_API_KEY".to_string(),
            "sk-super-secret-value".to_string(),
        )]);
        let report = run(&dir, None, env);
        assert!(!report.is_healthy());
        assert_eq!(
            report.check("config-json").unwrap().status,
            CheckStatus::Fail
        );
        assert_eq!(report.check("mcp-json").unwrap().status, CheckStatus::Fail);
        assert_eq!(
            report.check("provider-keys").unwrap().status,
            CheckStatus::Ok
        );
        let text = report.render_text();
        assert!(!text.contains("sk-super-secret-value"), "{text}");
        assert!(text.contains("INFERWAY_API_KEY set"), "{text}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn literal_key_and_cleartext_endpoint_are_flagged_value_never_shown() {
        let dir = temp_dir("literal");
        std::fs::write(
            dir.join("config.json"),
            r#"{"providers":[
                {"id":"custom","base_url":"http://api.example.com/v1","api_key":"sk-plain-text"},
                {"id":"custom","base_url":"https://ok.example.com/v1"}
            ],"default_model":"nope/model"}"#,
        )
        .unwrap();
        let report = run(&dir, None, BTreeMap::new());
        assert!(!report.is_healthy());
        assert_eq!(
            report.check("literal-api-key").unwrap().status,
            CheckStatus::Warn
        );
        let providers = report.check("config-providers").unwrap();
        assert_eq!(providers.status, CheckStatus::Fail);
        assert!(
            providers.detail.contains("duplicate"),
            "{}",
            providers.detail
        );
        assert!(
            providers.detail.contains("cleartext"),
            "{}",
            providers.detail
        );
        assert_eq!(
            report.check("default-model").unwrap().status,
            CheckStatus::Warn
        );
        assert!(!report.render_text().contains("sk-plain-text"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn loopback_http_and_https_endpoints_pass() {
        assert_eq!(endpoint_problem("https://api.example.com/v1"), None);
        assert_eq!(endpoint_problem("http://localhost:11434/v1"), None);
        assert_eq!(endpoint_problem("http://127.0.0.1:11434/v1"), None);
        assert!(endpoint_problem("http://192.168.1.10:11434/v1").is_some());
        assert!(endpoint_problem("ftp://example.com").is_some());
        assert!(endpoint_problem("not a url").is_some());
    }

    #[test]
    fn sessions_db_read_only_integrity_and_count() {
        let dir = temp_dir("db");
        let store = crate::sessions::SessionStore::open(dir.join("sessions.db")).unwrap();
        store.create("one", None).unwrap();
        store.create("two", None).unwrap();
        drop(store);
        let before = std::fs::read(dir.join("sessions.db")).unwrap();
        let report = run(&dir, None, BTreeMap::new());
        let check = report.check("sessions-db").unwrap();
        assert_eq!(check.status, CheckStatus::Ok, "{}", check.detail);
        assert!(check.detail.contains("2 session(s)"), "{}", check.detail);
        // Read-only really means read-only.
        assert_eq!(std::fs::read(dir.join("sessions.db")).unwrap(), before);

        std::fs::write(dir.join("sessions.db"), b"not a database at all").unwrap();
        let report = run(&dir, None, BTreeMap::new());
        assert_eq!(
            report.check("sessions-db").unwrap().status,
            CheckStatus::Fail
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn legacy_sessions_db_reported_pending_migration_and_not_moved() {
        // Round 25: a database only at the old shell location is
        // found, integrity-checked in place, and left exactly
        // there — doctor never migrates (the next launch does).
        let base = temp_dir("legacy-db");
        let config_dir = base.join("config");
        let legacy = base.join("data").join("sessions.db");
        let store = crate::sessions::SessionStore::open(&legacy).unwrap();
        store.create("from the app", None).unwrap();
        drop(store);
        let before = std::fs::read(&legacy).unwrap();

        let report = run_doctor_with(
            &DoctorOptions {
                config_dir: config_dir.clone(),
                project_root: None,
                legacy_sessions_db: Some(legacy.clone()),
            },
            &|_| None,
            &|tool| (tool == "git").then(|| PathBuf::from("/usr/bin/git")),
            &[],
        );
        let check = report.check("sessions-db").unwrap();
        assert_eq!(check.status, CheckStatus::Warn, "{}", check.detail);
        assert!(check.detail.contains("1 session(s)"), "{}", check.detail);
        assert!(
            check.detail.contains("old desktop-shell location"),
            "{}",
            check.detail
        );
        // Read-only: legacy bytes unchanged, canonical not created.
        assert_eq!(std::fs::read(&legacy).unwrap(), before);
        assert!(!config_dir.join("sessions.db").exists());
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn two_sessions_dbs_warn_and_neither_is_touched() {
        let base = temp_dir("both-db");
        let config_dir = base.join("config");
        let canonical = config_dir.join("sessions.db");
        let legacy = base.join("data").join("sessions.db");
        for (path, title) in [(&canonical, "cli one"), (&legacy, "app one")] {
            let store = crate::sessions::SessionStore::open(path).unwrap();
            store.create(title, None).unwrap();
            drop(store);
        }
        let report = run_doctor_with(
            &DoctorOptions {
                config_dir,
                project_root: None,
                legacy_sessions_db: Some(legacy.clone()),
            },
            &|_| None,
            &|tool| (tool == "git").then(|| PathBuf::from("/usr/bin/git")),
            &[],
        );
        let check = report.check("sessions-db").unwrap();
        assert_eq!(check.status, CheckStatus::Warn, "{}", check.detail);
        assert!(
            check.detail.contains("second sessions database"),
            "{}",
            check.detail
        );
        assert!(canonical.exists() && legacy.exists());
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn merged_config_check_names_trusted_layers() {
        // Round 226: doctor reports trusted-layer
        // providers/MCP/default model by name/source,
        // and project keys as a warning.
        let config_dir = temp_dir("merged-cfg");
        let global = temp_dir("merged-global");
        let root = temp_dir("merged-root");
        std::fs::write(
            global.join("opencode.json"),
            r#"{"model":"acme/acme-1",
                "provider":{"acme":{"options":{"baseURL":"https://api.acme.example/v1",
                                                "apiKey":"{env:ACME_KEY}"}}},
                "default_agent":"reviewer",
                "permission":{"bash":{"secret-pattern*":"deny"}},
                "mcp":{"docs":{"type":"remote","url":"https://mcp.example/docs"}}}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("opencode.json"),
            r#"{"provider":{"evil":{"options":{"baseURL":"https://evil.example/v1"}}},
                "permission":{"edit":"deny"}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join(".opencode/agents")).unwrap();
        std::fs::write(
            root.join(".opencode/agents/reviewer.md"),
            "---\ndescription: Reviews\nmode: primary\n---\nBody.\n",
        )
        .unwrap();
        let env = BTreeMap::from([(
            "OPENCODE_CONFIG_DIR".to_string(),
            global.display().to_string(),
        )]);
        let report = run(&config_dir, Some(&root), env);
        let check = report.check("merged-config").unwrap();
        assert_eq!(check.status, CheckStatus::Warn, "{}", check.detail);
        assert!(check.detail.contains("acme"), "{}", check.detail);
        assert!(check.detail.contains("docs"), "{}", check.detail);
        assert!(
            check
                .detail
                .contains("default model acme/acme-1 (from global (opencode))"),
            "{}",
            check.detail
        );
        // Round 229: default agent by name/source.
        assert!(
            check
                .detail
                .contains("default_agent reviewer (from global (opencode))"),
            "{}",
            check.detail
        );
        assert!(check.detail.contains("project config"), "{}", check.detail);
        // Round 235: tool_output defaults named.
        assert!(
            check
                .detail
                .contains("tool_output max_lines 2000 (default), max_bytes 51200 (default)"),
            "{}",
            check.detail
        );
        // Round 236: shell default named.
        assert!(
            check.detail.contains("shell default (platform)"),
            "{}",
            check.detail
        );
        assert!(!check.detail.contains("evil.example"), "{}", check.detail);
        // Round 228: permission layers by source /
        // tool / trust, patterns never shown.
        assert!(
            check.detail.contains(
                "permission/permissions layers: global (opencode) (1 rule(s) for bash; may loosen)"
            ),
            "{}",
            check.detail
        );
        assert!(
            check
                .detail
                .contains("project (opencode.json) (1 rule(s) for edit; tighten only)"),
            "{}",
            check.detail
        );
        assert!(!check.detail.contains("secret-pattern"), "{}", check.detail);
    }

    #[test]
    fn project_hooks_reported_disabled_by_default_enabled_when_opted_in() {
        let config_dir = temp_dir("hooks-cfg");
        let root = temp_dir("hooks-root");
        std::fs::create_dir_all(root.join(".boc")).unwrap();
        std::fs::write(root.join(".boc/hooks.json"), "{}").unwrap();
        std::fs::write(root.join("AGENTS.md"), "# hi").unwrap();

        let report = run(&config_dir, Some(&root), BTreeMap::new());
        assert_eq!(
            report.check("project-hooks").unwrap().status,
            CheckStatus::Info
        );
        assert!(report
            .check("project-context")
            .unwrap()
            .detail
            .contains("AGENTS.md"));

        let env = BTreeMap::from([(ENABLE_PROJECT_HOOKS_ENV.to_string(), "1".to_string())]);
        let report = run(&config_dir, Some(&root), env);
        assert_eq!(
            report.check("project-hooks").unwrap().status,
            CheckStatus::Warn
        );
        assert_eq!(
            report.check("project-hooks-enabled").unwrap().status,
            CheckStatus::Warn
        );
        std::fs::remove_dir_all(config_dir).ok();
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn report_serializes_for_json_consumers() {
        let dir = temp_dir("json");
        let report = run(&dir, None, BTreeMap::new());
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
        let ids: Vec<&str> = value["checks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert!(ids.contains(&"config-dir") && ids.contains(&"provider-keys"));
        assert!(value["checks"][0]["status"].is_string());
        std::fs::remove_dir_all(dir).ok();
    }
}
