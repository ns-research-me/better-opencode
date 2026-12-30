//! MCP (Model Context Protocol) one-click catalog + minimal stdio client.
//!
//! The catalog is plain data: known remote servers (streamable HTTP +
//! OAuth) and local servers (stdio child processes). [`install`] merges
//! an entry into `<config_dir>/mcp.json` under `mcpServers` **without
//! any secrets** — OAuth servers sign in through the browser, local
//! servers need no token — and returns the steps the user still has to
//! do (usually just "sign in").
//!
//! [`McpStdioClient`] speaks newline-delimited JSON-RPC 2.0 to a local
//! server process: `initialize`, `tools/list`, `tools/call`.
//!
//! Round 260: global MCP timeouts — OpenCode's
//! `mcp.timeout` object (`startup` / `catalog` /
//! `execution`, ms) and the v1
//! `experimental.mcp_timeout` integer (which
//! OpenCode migrates to the catalog + execution
//! defaults) merge live from trusted/user layers
//! in `crate::merged_config`; a per-server
//! `timeout` object overrides matching fields and
//! a per-server scalar `timeout` (round 227)
//! overrides every purpose. The transport picks
//! the purpose from the JSON-RPC method
//! (`initialize` → startup, list/completion calls
//! → catalog, everything else → execution).
//!
//! Round 261: OpenCode v2 per-server fields —
//! `disabled: true` (the v2 do-not-connect
//! switch; it was ignored, so a server the user
//! disabled in OpenCode connected here),
//! `oauth: false` (header/API-key servers; it
//! was a load problem), local `cwd`, and
//! `protocol` / `codemode` / `pool` validated
//! with the unapplied halves named in
//! [`InstalledMcpServer::notes`] (a required
//! `2026-07-28` protocol refuses).
//!
//! The client adapter that exposes a connected server's tools to the
//! agent loop — stdio and streamable-HTTP transports, namespaced
//! `mcp__<server>__<tool>`, permission-gated like built-in tools —
//! lives in [`client`] (`mcp_client.rs`).

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// MCP client adapter: connected-server tools as agent tools
/// (stdio + streamable HTTP). Kept in `mcp_client.rs`; declared
/// here so the public path is `boc_core::mcp::client`.
#[path = "mcp_client.rs"]
pub mod client;

pub use client::{
    format_prompt_result, format_resource_result, format_tool_result, is_mcp_tool_name,
    map_prompt_arguments, matching_resource_template, namespaced_tool_name,
    parse_completion_result, render_prompt_invocation, render_resource_attach,
    resource_template_variables, uri_matches_resource_template, ConnectedMcpServer, HttpTransport,
    McpAgentTool, McpCatalogRefresh, McpCatalogTool, McpClient, McpCompletion, McpCompletionRef,
    McpListChangedPlan, McpPromptArgumentInfo, McpPromptCommand, McpPromptInfo, McpResourceInfo,
    McpResourceTemplateInfo, McpToolInfo, McpTransport, RenderedResourceAttach, StdioTransport,
};

/// MCP protocol revision this client announces in `initialize`.
pub const PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Transport {
    /// Remote server over streamable HTTP.
    StreamableHttp,
    /// Remote server over Server-Sent Events (legacy).
    Sse,
    /// Local child process over stdin/stdout.
    Stdio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuthKind {
    /// Browser OAuth 2.1 + PKCE sign-in (see [`crate::oauth`]);
    /// resulting tokens live in the OS keyring
    /// ([`crate::keyring_store`]), never in config files.
    OAuth,
    /// User supplies a token via environment variable.
    TokenEnv,
    None,
}

/// One installable MCP server in the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub transport: Transport,
    /// Remote endpoint (streamable-http / sse entries).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Local executable (stdio entries).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    pub auth: AuthKind,
    /// Human setup notes shown after install.
    pub setup: String,
}

impl CatalogEntry {
    fn remote(
        id: &str,
        name: &str,
        description: &str,
        url: &str,
        auth: AuthKind,
        setup: &str,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            transport: Transport::StreamableHttp,
            url: Some(url.into()),
            command: None,
            args: Vec::new(),
            auth,
            setup: setup.into(),
        }
    }

    fn local(
        id: &str,
        name: &str,
        description: &str,
        command: &str,
        args: &[&str],
        setup: &str,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            transport: Transport::Stdio,
            url: None,
            command: Some(command.into()),
            args: args.iter().map(|s| s.to_string()).collect(),
            auth: AuthKind::None,
            setup: setup.into(),
        }
    }

    pub fn requires_oauth(&self) -> bool {
        self.auth == AuthKind::OAuth
    }

    /// RFC 8707 resource identifier for OAuth discovery/token
    /// requests: the server URL, for OAuth entries only.
    pub fn oauth_resource_url(&self) -> Option<&str> {
        if self.requires_oauth() {
            self.url.as_deref()
        } else {
            None
        }
    }

    /// RFC 9728 Protected Resource Metadata URL to start OAuth
    /// discovery from, for OAuth entries only.
    pub fn oauth_discovery_url(&self) -> Result<Option<String>> {
        match self.oauth_resource_url() {
            Some(resource) => Ok(Some(crate::oauth::protected_resource_metadata_url(
                resource,
            )?)),
            None => Ok(None),
        }
    }

    /// The `mcp.json` object for this entry. Contains no secrets:
    /// OAuth entries record only that auth is OAuth.
    pub fn config_value(&self) -> Value {
        match self.transport {
            Transport::StreamableHttp | Transport::Sse => {
                let mut obj = json!({
                    "type": match self.transport {
                        Transport::StreamableHttp => "streamable-http",
                        _ => "sse",
                    },
                    "url": self.url,
                });
                if self.auth == AuthKind::OAuth {
                    obj["auth"] = json!("oauth");
                }
                obj
            }
            Transport::Stdio => json!({
                "type": "stdio",
                "command": self.command,
                "args": self.args,
            }),
        }
    }
}

/// The built-in one-click catalog.
pub fn catalog() -> Vec<CatalogEntry> {
    vec![
        CatalogEntry::remote(
            "google-drive",
            "Google Drive",
            "Search and read files in your Google Drive.",
            "https://drivemcp.googleapis.com/mcp/v1",
            AuthKind::OAuth,
            "Sign in with your Google account in the browser when prompted. \
             No API key or token to paste.",
        ),
        CatalogEntry::remote(
            "github",
            "GitHub",
            "Repositories, issues, pull requests and code search on GitHub.",
            "https://api.githubcopilot.com/mcp/",
            AuthKind::OAuth,
            "Sign in with GitHub in the browser when prompted and approve \
             access. No personal access token needed.",
        ),
        CatalogEntry::remote(
            "notion",
            "Notion",
            "Search, read and update pages in your Notion workspace.",
            "https://mcp.notion.com/mcp",
            AuthKind::OAuth,
            "Sign in to Notion in the browser and pick the workspace to share.",
        ),
        CatalogEntry::remote(
            "linear",
            "Linear",
            "Issues, projects and cycles from Linear.",
            "https://mcp.linear.app/mcp",
            AuthKind::OAuth,
            "Sign in to Linear in the browser and approve access.",
        ),
        CatalogEntry::remote(
            "sentry",
            "Sentry",
            "Errors, issues and performance data from Sentry.",
            "https://mcp.sentry.dev/mcp",
            AuthKind::OAuth,
            "Sign in to Sentry in the browser and choose your organization.",
        ),
        CatalogEntry::local(
            "filesystem",
            "Filesystem",
            "Read and write files in one allowed directory (local).",
            "npx",
            &["-y", "@modelcontextprotocol/server-filesystem", "."],
            "Runs locally via npx (Node.js required). The last argument is \
             the allowed directory — edit it in mcp.json to the folder the \
             agent may access.",
        ),
        CatalogEntry::local(
            "git",
            "Git",
            "Inspect and operate on a local Git repository.",
            "uvx",
            &["mcp-server-git", "--repository", "."],
            "Runs locally via uvx (uv required). The --repository argument \
             is the repo path — edit it in mcp.json if needed.",
        ),
    ]
}

/// Look up a catalog entry by id.
pub fn get_entry(id: &str) -> Option<CatalogEntry> {
    catalog().into_iter().find(|e| e.id == id)
}

/// Ordered human steps to connect this entry (what the UI shows).
pub fn connect_plan(entry: &CatalogEntry) -> Vec<String> {
    let mut steps = vec![format!("Add \"{}\" to mcp.json (one click).", entry.name)];
    match entry.transport {
        Transport::StreamableHttp | Transport::Sse => {
            if let Some(url) = &entry.url {
                steps.push(format!("Connect to {url}."));
            }
            if entry.auth == AuthKind::OAuth {
                steps.push(
                    "Sign in in your browser when it opens and approve access — \
                     no API key to copy or paste. Tokens are stored in your \
                     OS keyring, not in config files."
                        .into(),
                );
            }
        }
        Transport::Stdio => {
            let cmd = entry.command.as_deref().unwrap_or("");
            steps.push(format!(
                "Start the local server: {} {}",
                cmd,
                entry.args.join(" ")
            ));
            steps.push("Make sure the runtime it needs is installed (see setup notes).".into());
        }
    }
    steps.push(entry.setup.clone());
    steps.push(format!(
        "Restart the agent session so {} tools are loaded.",
        entry.name
    ));
    steps
}

/// Result of [`install`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallResult {
    pub entry_id: String,
    /// Path of the `mcp.json` that was written.
    pub config_path: PathBuf,
    /// Remaining steps for the user (sign-in etc.).
    pub instructions: Vec<String>,
    /// The entry was disabled (`"enabled": false`, round 54)
    /// before this reinstall and stays disabled: reinstalling /
    /// clicking connect must not silently re-enable automatic
    /// connection in headless chat. An explicit live connect in
    /// the app still connects for that session.
    pub preserved_disabled: bool,
}

/// Merge `entry` into `<config_dir>/mcp.json` under `mcpServers`,
/// preserving any servers already configured. Writes no secrets.
/// Returns the file path and the remaining user instructions.
pub fn install(entry: &CatalogEntry, config_dir: impl AsRef<Path>) -> Result<InstallResult> {
    let config_dir = config_dir.as_ref();
    std::fs::create_dir_all(config_dir)
        .with_context(|| format!("creating config dir {}", config_dir.display()))?;
    let config_path = config_dir.join("mcp.json");

    let mut root: Value = if config_path.exists() {
        let text = std::fs::read_to_string(&config_path)
            .with_context(|| format!("reading {}", config_path.display()))?;
        if text.trim().is_empty() {
            json!({})
        } else {
            // Refuse to clobber a file we cannot parse.
            serde_json::from_str(&text).with_context(|| {
                format!(
                    "{} is not valid JSON; not overwriting",
                    config_path.display()
                )
            })?
        }
    } else {
        json!({})
    };
    if !root.is_object() {
        bail!(
            "{} does not contain a JSON object; not overwriting",
            config_path.display()
        );
    }
    let servers = root
        .as_object_mut()
        .expect("checked object")
        .entry("mcpServers")
        .or_insert_with(|| json!({}));
    if !servers.is_object() {
        bail!(
            "mcpServers in {} is not an object; not overwriting",
            config_path.display()
        );
    }
    let servers = servers.as_object_mut().expect("checked object");
    // A disable is the user's standing "do not auto-connect"
    // (round 54); reinstalling the catalog entry refreshes its
    // transport fields but must not silently undo it.
    let preserved_disabled = servers
        .get(&entry.id)
        .and_then(|existing| existing.get("enabled"))
        .and_then(Value::as_bool)
        == Some(false);
    let mut value = entry.config_value();
    if preserved_disabled {
        value["enabled"] = json!(false);
    }
    servers.insert(entry.id.clone(), value);

    let text = serde_json::to_string_pretty(&root)?;
    std::fs::write(&config_path, format!("{text}\n"))
        .with_context(|| format!("writing {}", config_path.display()))?;

    Ok(InstallResult {
        entry_id: entry.id.clone(),
        config_path,
        instructions: connect_plan(entry),
        preserved_disabled,
    })
}

/// Ids of servers currently present in `<config_dir>/mcp.json`.
pub fn installed_ids(config_dir: impl AsRef<Path>) -> Result<Vec<String>> {
    let path = config_dir.as_ref().join("mcp.json");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path)?;
    let root: Value =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    Ok(root
        .get("mcpServers")
        .and_then(Value::as_object)
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Installed servers (round 53): what `boc chat` connects and
// `boc mcp installed` lists.
//
// Two files can name a server, and until now only the desktop
// shell's click-to-connect ever used either of them headlessly:
// `mcp.json` (`mcpServers`, where one-click catalog installs
// land) and `config.json`'s `mcp` map (where `boc import` puts
// OpenCode servers, and where OAuth registration identifiers are
// recorded). A headless turn therefore had no MCP tools at all,
// even for a server the user had installed and signed into in
// the app. [`installed_servers`] merges both sources into one
// list a caller can connect: `mcp.json` wins field-for-field
// for a duplicated id (the `config.json` twin of a catalog
// install is often just the OAuth registration stub — transport
// + auth, no URL — and must not shadow the real entry), except
// `enabled`, where a `false` in either file disables the
// server. Nothing here connects, spawns or writes; a broken
// entry is carried with its [`InstalledMcpServer::problem`]
// named so one bad server cannot hide the rest.
// ---------------------------------------------------------------------------

/// Which file(s) named an installed server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InstalledSource {
    /// Only `<config_dir>/mcp.json` (`mcpServers`).
    McpJson,
    /// Only `config.json`'s `mcp` map.
    ConfigJson,
    /// Both files; the `mcp.json` entry is the one used.
    Both,
    /// Round 226: only the global OpenCode config
    /// (`~/.config/opencode/opencode.json(c)`).
    GlobalOpencode,
    /// Round 226: only an `OPENCODE_CONFIG` file.
    CustomConfig,
}

impl InstalledSource {
    pub fn label(&self) -> &'static str {
        match self {
            InstalledSource::McpJson => "mcp.json",
            InstalledSource::ConfigJson => "config.json",
            InstalledSource::Both => "mcp.json + config.json",
            InstalledSource::GlobalOpencode => "global (opencode)",
            InstalledSource::CustomConfig => "custom config (OPENCODE_CONFIG)",
        }
    }
}

/// Round 260: per-purpose MCP timeout overrides
/// (OpenCode's per-server `timeout` object).
/// Milliseconds; each field, when set and in
/// range, overrides the global default for that
/// purpose. A scalar per-server `timeout`
/// (`timeout_ms`, round 227) still wins over
/// every field here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct McpTimeoutOverrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub startup_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execution_ms: Option<u64>,
}

impl McpTimeoutOverrides {
    pub fn is_empty(&self) -> bool {
        self.startup_ms.is_none() && self.catalog_ms.is_none() && self.execution_ms.is_none()
    }
    /// Overlay `over` field-for-field (later layer
    /// wins per purpose).
    pub fn overlay(&mut self, over: McpTimeoutOverrides) {
        if over.startup_ms.is_some() {
            self.startup_ms = over.startup_ms;
        }
        if over.catalog_ms.is_some() {
            self.catalog_ms = over.catalog_ms;
        }
        if over.execution_ms.is_some() {
            self.execution_ms = over.execution_ms;
        }
    }
}

/// Round 260: effective global MCP timeout
/// defaults (OpenCode `mcp.timeout` /
/// `experimental.mcp_timeout`) with the layer
/// that set each field, for summaries. Values
/// are counts — safe to report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct McpTimeoutSettings {
    pub startup_ms: Option<u64>,
    pub startup_source: Option<String>,
    pub catalog_ms: Option<u64>,
    pub catalog_source: Option<String>,
    pub execution_ms: Option<u64>,
    pub execution_source: Option<String>,
}

impl McpTimeoutSettings {
    pub fn is_empty(&self) -> bool {
        self.startup_ms.is_none() && self.catalog_ms.is_none() && self.execution_ms.is_none()
    }
    /// Overlay one layer's fields (later layer
    /// wins per purpose, source follows).
    pub fn apply(&mut self, layer: McpTimeoutSettings) {
        if layer.startup_ms.is_some() {
            self.startup_ms = layer.startup_ms;
            self.startup_source = layer.startup_source;
        }
        if layer.catalog_ms.is_some() {
            self.catalog_ms = layer.catalog_ms;
            self.catalog_source = layer.catalog_source;
        }
        if layer.execution_ms.is_some() {
            self.execution_ms = layer.execution_ms;
            self.execution_source = layer.execution_source;
        }
    }
    fn set(&mut self, field: &str, ms: u64, source: &str) {
        match field {
            "startup" => {
                self.startup_ms = Some(ms);
                self.startup_source = Some(source.to_string());
            }
            "catalog" => {
                self.catalog_ms = Some(ms);
                self.catalog_source = Some(source.to_string());
            }
            _ => {
                self.execution_ms = Some(ms);
                self.execution_source = Some(source.to_string());
            }
        }
    }
}

/// Round 260: resolved per-purpose timeouts for
/// one connection. The transport picks by
/// JSON-RPC method (see [`Self::for_method`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpTimeouts {
    pub startup: Duration,
    pub catalog: Duration,
    pub execution: Duration,
}

impl McpTimeouts {
    pub fn uniform(timeout: Duration) -> Self {
        Self {
            startup: timeout,
            catalog: timeout,
            execution: timeout,
        }
    }
    /// `initialize` is startup; the list calls and
    /// `completion/complete` are catalog (OpenCode:
    /// listing tools/prompts/resources/templates);
    /// everything else — tool calls, prompt
    /// retrieval, resource reads, subscribe — is
    /// execution.
    pub fn for_method(&self, method: &str) -> Duration {
        match method {
            "initialize" => self.startup,
            "tools/list"
            | "resources/list"
            | "resources/templates/list"
            | "prompts/list"
            | "completion/complete" => self.catalog,
            _ => self.execution,
        }
    }
}

/// Parse one `timeout` object value (round 260)
/// into per-purpose overrides. Strict: a
/// non-object, a wrong-typed/out-of-range field
/// and any other key warn by field name only —
/// values are never echoed — and contribute
/// nothing. Bounds are the round-227 per-server
/// bounds (100–600000ms); OpenCode's 12-hour
/// execution default is deliberately not
/// honoured here, a hung server must not stall
/// a turn past ten minutes.
pub fn parse_mcp_timeout_object(
    value: &Value,
    label: &str,
    warnings: &mut Vec<String>,
) -> McpTimeoutOverrides {
    let mut out = McpTimeoutOverrides::default();
    let Some(map) = value.as_object() else {
        warnings.push(format!("{label} is not an object and was ignored"));
        return out;
    };
    for (key, field) in map {
        let slot = match key.as_str() {
            "startup" => Some(&mut out.startup_ms),
            "catalog" => Some(&mut out.catalog_ms),
            "execution" => Some(&mut out.execution_ms),
            _ => None,
        };
        match slot {
            Some(slot) => match field.as_u64() {
                Some(ms) if crate::config::mcp_timeout_problem(ms).is_none() => {
                    *slot = Some(ms);
                }
                _ => warnings.push(format!(
                    "{label}.{key} is not an integer from {} to {} and was ignored",
                    crate::config::MCP_TIMEOUT_MIN_MS,
                    crate::config::MCP_TIMEOUT_MAX_MS
                )),
            },
            None => {
                if key.len() <= 64
                    && key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    warnings.push(format!("{label}.{key} is not applied here and was ignored"));
                } else {
                    warnings.push(format!(
                        "{label} has a key that is not applied here and was ignored"
                    ));
                }
            }
        }
    }
    out
}

/// Parse one config layer's global MCP timeouts
/// (round 260): the v1
/// `experimental.mcp_timeout` integer first
/// (OpenCode migrates it to the catalog +
/// execution defaults), then the v2
/// `mcp.timeout` object overlaying per field —
/// the native spelling wins within a layer.
/// `user_mcp_timeout` is our own user-config
/// top-level `mcp_timeout` (object or integer),
/// applied last for the user layer. Warnings
/// name the layer and field only.
pub fn parse_mcp_timeouts_root(
    root: &serde_json::Map<String, Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> McpTimeoutSettings {
    let mut settings = McpTimeoutSettings::default();
    if let Some(value) = root
        .get("experimental")
        .and_then(Value::as_object)
        .and_then(|exp| exp.get("mcp_timeout"))
    {
        match value.as_u64() {
            Some(ms) if crate::config::mcp_timeout_problem(ms).is_none() => {
                settings.set("catalog", ms, source);
                settings.set("execution", ms, source);
            }
            _ => warnings.push(format!(
                "{source}: experimental.mcp_timeout is not an integer from {} to {} and was ignored",
                crate::config::MCP_TIMEOUT_MIN_MS,
                crate::config::MCP_TIMEOUT_MAX_MS
            )),
        }
    }
    if let Some(value) = root
        .get("mcp")
        .and_then(Value::as_object)
        .and_then(|mcp| mcp.get("timeout"))
        .filter(|value| value.is_object())
    {
        let mut local = Vec::new();
        let parsed = parse_mcp_timeout_object(value, "mcp.timeout", &mut local);
        for warning in local {
            warnings.push(format!("{source}: {warning}"));
        }
        for (field, ms) in [
            ("startup", parsed.startup_ms),
            ("catalog", parsed.catalog_ms),
            ("execution", parsed.execution_ms),
        ] {
            if let Some(ms) = ms {
                settings.set(field, ms, source);
            }
        }
    }
    if let Some(value) = root.get("mcp_timeout") {
        match value {
            Value::Object(_) => {
                let mut local = Vec::new();
                let parsed = parse_mcp_timeout_object(value, "mcp_timeout", &mut local);
                for warning in local {
                    warnings.push(format!("{source}: {warning}"));
                }
                for (field, ms) in [
                    ("startup", parsed.startup_ms),
                    ("catalog", parsed.catalog_ms),
                    ("execution", parsed.execution_ms),
                ] {
                    if let Some(ms) = ms {
                        settings.set(field, ms, source);
                    }
                }
            }
            _ => match value.as_u64() {
                Some(ms) if crate::config::mcp_timeout_problem(ms).is_none() => {
                    settings.set("catalog", ms, source);
                    settings.set("execution", ms, source);
                }
                _ => warnings.push(format!(
                    "{source}: mcp_timeout is not an object or an integer from {} to {} and was ignored",
                    crate::config::MCP_TIMEOUT_MIN_MS,
                    crate::config::MCP_TIMEOUT_MAX_MS
                )),
            },
        }
    }
    settings
}

/// One installed MCP server, ready for a caller to connect.
///
/// `env`/`headers` values can be secrets (a stdio server's API
/// key, an `Authorization` header), so they are carried only
/// for the connect call itself: the manual `Debug` impl shows
/// counts, never values, and display code must do the same
/// (args are counted, not shown, for the same reason — an arg
/// can be a token).
#[derive(Clone, PartialEq, Eq)]
pub struct InstalledMcpServer {
    pub id: String,
    /// Normalized: `streamable-http` | `sse` | `stdio`, or the
    /// unrecognized value as written (see [`Self::problem`]).
    pub transport: String,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    /// `"oauth"` for browser sign-in servers; never a token.
    pub auth: Option<String>,
    /// Round 255: OAuth registration identifiers the
    /// entry declares (`oauth: {client_id/clientId,
    /// scope(s), resource, issuer}` — OpenCode's
    /// shape or ours), so desktop browser sign-in
    /// for an installed/custom server can use a
    /// pre-registered client instead of only
    /// dynamic registration. Round 262 adds the v2
    /// sign-in fields (`callback_port`,
    /// `redirect_uri`, `auth_server_metadata_url`,
    /// `client_secret`/`clientSecret`): the secret
    /// is carried **in memory only** (redacted in
    /// Debug, presence-only on listings, never
    /// serialized to any file — see
    /// `McpOAuthConfig`); token fields are still
    /// dropped at parse. Never shown on a listing
    /// surface beyond presence/port.
    pub oauth: Option<crate::config::McpOAuthConfig>,
    pub enabled: bool,
    pub source: InstalledSource,
    /// Round 226: a trusted OpenCode layer (global /
    /// `OPENCODE_CONFIG`) also names this server.
    /// `source` then names the user file that won;
    /// this flag keeps the trusted origin visible —
    /// a disable there still sticks, and removing the
    /// user entry leaves the trusted one behind.
    pub also_trusted: bool,
    /// True when `id` is a built-in catalog entry.
    pub catalog: bool,
    /// Extra environment for a stdio child (values secret).
    pub env: Vec<(String, String)>,
    /// Extra HTTP headers (round 227: all of them
    /// are sent to a remote server; `Authorization:
    /// Bearer …` is the bearer token, reserved
    /// transport names refuse connect). Values
    /// secret, names only on listings.
    pub headers: Vec<(String, String)>,
    /// Per-request timeout in ms (round 227,
    /// OpenCode `timeout`); absent keeps the
    /// caller's default.
    pub timeout_ms: Option<u64>,
    /// Round 260: per-purpose `timeout` object
    /// overrides (startup/catalog/execution).
    pub timeouts: McpTimeoutOverrides,
    /// Round 260: effective global timeout
    /// defaults stamped by
    /// [`installed_servers_with_trusted`] from the
    /// merged config, so every connect site sees
    /// them without re-discovering config. Empty
    /// on the raw [`installed_servers`] list.
    pub global_timeouts: McpTimeoutSettings,
    /// Round 261: OpenCode local-server `cwd` as
    /// written (relative resolves from the
    /// workspace, `~/` from home). `None` keeps
    /// the workspace root. A path the user
    /// configured — listings may name its
    /// presence; the desktop DTO carries only
    /// `has_cwd` + notes.
    pub cwd: Option<String>,
    /// Round 261: OpenCode `oauth: false` — the
    /// server uses a header/API-key credential
    /// and must never start OAuth sign-in (the
    /// pre-261 parse called it a load problem
    /// and marked the entry OAuth).
    pub oauth_disabled: bool,
    /// Round 261: OpenCode `protocol`
    /// (`auto` | `legacy` | `2026-07-28`) as
    /// written when usable. `legacy` is exactly
    /// what this client speaks; `auto` gets the
    /// legacy fallback without the
    /// `server/discover` probe (a note, not a
    /// claim); `2026-07-28` refuses in
    /// [`Self::problem`] rather than silently
    /// speaking an older revision.
    pub protocol: Option<String>,
    /// Round 261: OpenCode `codemode` as
    /// written. `false` is this app's behaviour
    /// (tools on the native list); `true` is
    /// not applied (no Code Mode `execute`
    /// tool) and is named in [`Self::notes`]
    /// instead of silently ignored.
    pub codemode: Option<bool>,
    /// Round 261: OpenCode `pool` as written.
    /// `false` is this app's behaviour (one
    /// connection per connect site, never
    /// shared across directories); `true` is
    /// not applied and is named in
    /// [`Self::notes`].
    pub pool: Option<bool>,
    /// A structural problem found while loading (entry not an
    /// object, wrong-typed field, …). The server is listed but
    /// must not be connected.
    pub load_problem: Option<String>,
}

impl std::fmt::Debug for InstalledMcpServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstalledMcpServer")
            .field("id", &self.id)
            .field("transport", &self.transport)
            .field("url", &self.url.as_deref().map(crate::config::redact_url))
            .field("command", &self.command)
            .field("args_count", &self.args.len())
            .field("auth", &self.auth)
            .field("has_oauth_registration", &self.oauth.is_some())
            .field("enabled", &self.enabled)
            .field("source", &self.source)
            .field("catalog", &self.catalog)
            .field("env_count", &self.env.len())
            .field("headers_count", &self.headers.len())
            .field("timeout_ms", &self.timeout_ms)
            .field("timeouts", &self.timeouts)
            .field("has_cwd", &self.cwd.is_some())
            .field("oauth_disabled", &self.oauth_disabled)
            .field("protocol", &self.protocol)
            .field("codemode", &self.codemode)
            .field("pool", &self.pool)
            .field("load_problem", &self.load_problem)
            .finish()
    }
}

impl InstalledMcpServer {
    /// Why this server cannot be connected, if it cannot —
    /// checked without contacting anything. `None` means the
    /// entry is structurally connectable (the server itself
    /// may still be down, or an OAuth sign-in may be missing;
    /// those are connect-time facts, not entry problems).
    /// A disabled server is not a problem; callers skip it by
    /// `enabled` and say so.
    pub fn problem(&self) -> Option<String> {
        if let Some(problem) = &self.load_problem {
            return Some(problem.clone());
        }
        if let Some(timeout) = self.timeout_ms {
            if let Some(problem) = crate::config::mcp_timeout_problem(timeout) {
                return Some(problem);
            }
        }
        // Round 261: a required protocol revision
        // this client does not speak refuses by
        // name instead of silently downgrading;
        // `oauth: false` beside an OAuth
        // declaration is a contradiction, not a
        // guess; an unusable `cwd` shape refuses
        // before anything spawns.
        if self.protocol.as_deref() == Some("2026-07-28") {
            return Some(
                "protocol 2026-07-28 requires the 2026-07-28 MCP revision, \
                 which this client does not speak (it uses the legacy \
                 initialize handshake) — set protocol to legacy or auto, \
                 or remove it"
                    .to_string(),
            );
        }
        if self.oauth_disabled && self.auth.as_deref() == Some("oauth") {
            return Some(
                "oauth is false but auth declares OAuth sign-in — remove \
                 one of them where the server is defined"
                    .to_string(),
            );
        }
        // Round 262: unusable OAuth sign-in fields
        // refuse before anything is contacted or
        // spawned (values never echoed). Only for
        // an OAuth-declaring entry — a header
        // server with stray fields still connects.
        if self.auth.as_deref() == Some("oauth") && !self.oauth_disabled {
            if let Some(problem) = self.oauth.as_ref().and_then(|oauth| oauth.signin_problem()) {
                return Some(problem);
            }
        }
        if let Some(cwd) = &self.cwd {
            if cwd.trim().is_empty()
                || cwd.chars().count() > 4096
                || cwd.chars().any(|c| c.is_control())
            {
                return Some(
                    "cwd is not a usable directory path (non-empty, no \
                     control characters)"
                        .to_string(),
                );
            }
        }
        match self.transport.as_str() {
            "stdio" => match self.command.as_deref().map(str::trim) {
                Some(command) if !command.is_empty() => None,
                _ => Some("stdio server has no command".to_string()),
            },
            "streamable-http" => {
                let Some(url) = self.url.as_deref().map(str::trim).filter(|u| !u.is_empty()) else {
                    return Some("remote server has no url".to_string());
                };
                if let Some(problem) = crate::provider::endpoint_problem(url) {
                    // endpoint_problem's wording is provider-
                    // flavoured; the checks (https or loopback
                    // http, no embedded credentials/query) are
                    // exactly the ones a bearer token needs.
                    return Some(format!(
                        "url is not safe to connect to ({}) — use https (http only \
                         for loopback) with no credentials or query string; put \
                         tokens in headers/OAuth, not the URL",
                        problem
                            .split(" — ")
                            .next()
                            .unwrap_or("invalid endpoint")
                            .trim_end_matches(" for this provider")
                    ));
                }
                // Round 227: extra headers are sent;
                // a reserved/unusable one refuses by
                // name rather than being dropped
                // silently. A non-Bearer Authorization
                // also refuses: OAuth or a Bearer
                // token are the supported spellings.
                for (name, value) in &self.headers {
                    if name.eq_ignore_ascii_case("authorization") {
                        if self.bearer_token().is_none() {
                            return Some(
                                "Authorization header is not a Bearer token — \
                                 use Bearer or OAuth sign-in"
                                    .to_string(),
                            );
                        }
                        continue;
                    }
                    if let Some(problem) = crate::config::mcp_header_problem(name, value) {
                        return Some(problem);
                    }
                }
                if self.headers.len() > 32 {
                    return Some("entry has more than 32 headers".to_string());
                }
                None
            }
            "sse" => Some(
                "legacy SSE transport is not supported; use the server's \
                 streamable-HTTP endpoint if it has one"
                    .to_string(),
            ),
            other => Some(format!(
                "unknown transport {other:?} (expected stdio or streamable-http)"
            )),
        }
    }

    /// Round 261: configured OpenCode server
    /// fields this app does not apply (plus,
    /// round 262, the OAuth sign-in fields it
    /// does apply, by presence/port), named
    /// plainly for every listing surface —
    /// never silently ignored, never dressed
    /// as applied. Only explicit values note:
    /// OpenCode's defaults (`codemode: true`,
    /// remote `pool: true`, `protocol: auto`)
    /// are stated in the docs, not repeated on
    /// every server that never wrote them.
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if self.codemode == Some(true) {
            notes.push(
                "codemode:true is not applied — tools are exposed \
                 directly (codemode:false behaviour); there is no \
                 Code Mode execute tool here"
                    .to_string(),
            );
        }
        if self.pool == Some(true) {
            notes.push(
                "pool:true is not applied — connections are not \
                 shared across directories here"
                    .to_string(),
            );
        }
        if self.protocol.as_deref() == Some("auto") {
            notes.push(
                "protocol:auto — no server/discover probe is sent; \
                 the legacy initialize handshake is used (the \
                 fallback half only)"
                    .to_string(),
            );
        }
        // Round 262: configured OAuth sign-in
        // fields are applied in the desktop
        // browser flow; name their presence (and
        // the port, a number the user configured)
        // so a listing proves they were read —
        // never the redirect path, metadata URL,
        // or any secret value.
        if let Some(oauth) = &self.oauth {
            if let Some(port) = oauth.callback_port {
                notes.push(format!(
                    "oauth callback_port {port} — desktop sign-in binds \
                     that loopback port (no ephemeral fallback)"
                ));
            }
            if oauth.redirect_uri.is_some() {
                notes.push(
                    "oauth redirect_uri configured — desktop sign-in \
                     serves that pre-registered loopback redirect"
                        .to_string(),
                );
            }
            if oauth.auth_server_metadata_url.is_some() {
                notes.push(
                    "oauth auth_server_metadata_url configured — desktop \
                     sign-in fetches that metadata document instead of \
                     protected-resource discovery"
                        .to_string(),
                );
            }
            if oauth.has_client_secret() {
                notes.push(
                    "oauth client_secret configured (value never shown) — \
                     sent only in the token request body at desktop \
                     sign-in/refresh"
                        .to_string(),
                );
            }
        }
        if self.cwd.is_some() && self.transport != "stdio" {
            notes.push(
                "cwd applies to local servers only and is ignored \
                 for this remote server"
                    .to_string(),
            );
        }
        notes
    }

    /// Round 261: the directory a local server
    /// spawns in — its configured `cwd`
    /// (relative to the workspace `root`, `~` /
    /// `~/…` from home, absolute as written)
    /// or `root` itself. A configured directory
    /// that does not exist refuses by name
    /// before anything spawns; the path is the
    /// user's own config value.
    pub fn resolve_cwd(&self, root: &Path) -> Result<PathBuf, String> {
        let Some(raw) = self.cwd.as_deref().map(str::trim).filter(|c| !c.is_empty()) else {
            return Ok(root.to_path_buf());
        };
        let expanded = if raw == "~" {
            dirs::home_dir().ok_or_else(|| {
                format!(
                    "MCP server {}: cwd ~ cannot be resolved (no home \
                     directory is known)",
                    self.id
                )
            })?
        } else if let Some(rest) = raw.strip_prefix("~/") {
            dirs::home_dir()
                .ok_or_else(|| {
                    format!(
                        "MCP server {}: cwd ~/… cannot be resolved (no \
                         home directory is known)",
                        self.id
                    )
                })?
                .join(rest)
        } else {
            PathBuf::from(raw)
        };
        let resolved = if expanded.is_absolute() {
            expanded
        } else {
            root.join(expanded)
        };
        if !resolved.is_dir() {
            return Err(format!(
                "MCP server {}: cwd {raw:?} does not resolve to an \
                 existing directory ({}) — fix it where the server \
                 is defined; nothing was spawned",
                self.id,
                resolved.display()
            ));
        }
        Ok(resolved)
    }

    /// The `Authorization: Bearer …` token from `headers`, if
    /// one is configured. Secret: hand it to the transport,
    /// never print it.
    pub fn bearer_token(&self) -> Option<String> {
        self.headers.iter().find_map(|(name, value)| {
            if !name.eq_ignore_ascii_case("authorization") {
                return None;
            }
            value
                .trim()
                .strip_prefix("Bearer ")
                .map(str::trim)
                .filter(|token| !token.is_empty())
                .map(str::to_string)
        })
    }

    /// Headers to send besides `Authorization`
    /// (round 227), in configured order. Secret
    /// values: hand to the transport only.
    pub fn extra_headers(&self) -> Vec<(String, String)> {
        self.headers
            .iter()
            .filter(|(name, _)| !name.eq_ignore_ascii_case("authorization"))
            .cloned()
            .collect()
    }

    /// Header names only, for listings.
    pub fn header_names(&self) -> Vec<String> {
        self.headers.iter().map(|(name, _)| name.clone()).collect()
    }

    /// Effective per-request timeout: the
    /// configured `timeout` (ms) when present and
    /// in range, else the caller's default. An
    /// explicit caller override (e.g. `boc mcp
    /// check --timeout`) is the caller's to apply
    /// instead of calling this.
    pub fn effective_timeout(&self, default: std::time::Duration) -> std::time::Duration {
        match self.timeout_ms {
            Some(timeout) if crate::config::mcp_timeout_problem(timeout).is_none() => {
                std::time::Duration::from_millis(timeout)
            }
            _ => default,
        }
    }

    /// Round 260: resolved per-purpose timeouts.
    /// Precedence per purpose: scalar `timeout`
    /// (round 227, wins every purpose) >
    /// per-server `timeout` object field > global
    /// `mcp.timeout` / `experimental.mcp_timeout`
    /// default > the caller's default. An
    /// out-of-range configured value never reaches
    /// here as usable (parse/problem refuse it);
    /// the range re-check keeps a hand-built entry
    /// honest.
    pub fn effective_timeouts(&self, default: Duration) -> McpTimeouts {
        if let Some(timeout) = self.timeout_ms {
            if crate::config::mcp_timeout_problem(timeout).is_none() {
                return McpTimeouts::uniform(Duration::from_millis(timeout));
            }
        }
        let pick = |own: Option<u64>, global: Option<u64>| match own.or(global) {
            Some(ms) if crate::config::mcp_timeout_problem(ms).is_none() => {
                Duration::from_millis(ms)
            }
            _ => default,
        };
        McpTimeouts {
            startup: pick(self.timeouts.startup_ms, self.global_timeouts.startup_ms),
            catalog: pick(self.timeouts.catalog_ms, self.global_timeouts.catalog_ms),
            execution: pick(
                self.timeouts.execution_ms,
                self.global_timeouts.execution_ms,
            ),
        }
    }

    /// Round 255: the OAuth registration to sign in
    /// with — the entry's declared identifiers under
    /// the registration this app already saved in
    /// its own config (`saved`, written after a
    /// discovery/dynamic-registration run; it wins
    /// field-for-field, the catalog flow's rule).
    /// Identifiers only, never a secret.
    pub fn effective_oauth_registration(
        &self,
        saved: Option<&crate::config::McpOAuthConfig>,
    ) -> crate::config::McpOAuthConfig {
        merge_oauth_registration(self.oauth.as_ref(), saved).unwrap_or_default()
    }

    /// Round 255: whether a desktop Connect click on
    /// this installed server should run browser
    /// OAuth sign-in, and the RFC 8707 resource to
    /// sign in for. `Ok(None)` means no sign-in is
    /// needed (not an OAuth entry, or a configured
    /// Bearer header wins — the standing rule).
    /// Refusals contact nothing and never echo the
    /// URL/resource/client_id: OAuth on a non-remote
    /// transport, an unsafe server URL, an unsafe
    /// declared `oauth.resource`, or an unusable
    /// declared client_id/scope. The caller must
    /// still have run the installed-connect
    /// validation (policy/disabled/problem) first —
    /// this decides sign-in, not connectability.
    pub fn desktop_oauth_resource(
        &self,
        saved: Option<&crate::config::McpOAuthConfig>,
    ) -> Result<Option<String>, String> {
        if self.oauth_disabled
            || self.auth.as_deref() != Some("oauth")
            || self.bearer_token().is_some()
        {
            return Ok(None);
        }
        if self.transport != "streamable-http" {
            return Err(format!(
                "MCP server {} declares OAuth sign-in, which only applies                  to a remote streamable-HTTP server — fix its entry                  (remove the oauth/auth declaration, or give it a remote url)",
                self.id
            ));
        }
        let url = self
            .url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .ok_or_else(|| {
                format!(
                    "MCP server {} declares OAuth sign-in but has no url to sign in for",
                    self.id
                )
            })?;
        if crate::provider::endpoint_problem(url).is_some() {
            return Err(format!(
                "MCP server {}: its url is not safe to sign in to — use                  https (http only for loopback) with no credentials or                  query string",
                self.id
            ));
        }
        let registration = self.effective_oauth_registration(saved);
        if let Some(client_id) = registration.client_id.as_deref() {
            if client_id.trim().is_empty()
                || client_id.chars().count() > 512
                || client_id
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace())
            {
                return Err(format!(
                    "MCP server {}: its declared oauth client_id is not                      usable (one token, at most 512 characters) — fix it                      where the server is defined",
                    self.id
                ));
            }
        }
        if registration.scopes.len() > 32
            || registration.scopes.iter().any(|scope| {
                scope.trim().is_empty()
                    || scope.chars().count() > 256
                    || scope.chars().any(|c| c.is_control() || c.is_whitespace())
            })
        {
            return Err(format!(
                "MCP server {}: its declared oauth scopes are not usable                  (at most 32 one-token scopes) — fix them where the                  server is defined",
                self.id
            ));
        }
        // Round 262: callback/redirect/metadata/
        // secret shapes refuse before discovery or
        // a browser opens, values never echoed.
        if let Some(problem) = registration.signin_problem() {
            return Err(format!("MCP server {}: {problem}", self.id));
        }
        let resource = registration
            .resource
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .unwrap_or(url);
        if crate::provider::endpoint_problem(resource).is_some() {
            return Err(format!(
                "MCP server {}: its declared oauth resource is not safe                  to sign in for — use https (http only for loopback)                  with no credentials or query string, or remove it so                  the server url is the resource",
                self.id
            ));
        }
        Ok(Some(resource.to_string()))
    }
}

/// Round 255: field-wise OAuth-registration merge —
/// `overlay` wins where it actually sets a field
/// (scopes: a non-empty list wins), `base` fills
/// the rest. `None` only when neither layer
/// declares a registration at all.
pub(crate) fn merge_oauth_registration(
    base: Option<&crate::config::McpOAuthConfig>,
    overlay: Option<&crate::config::McpOAuthConfig>,
) -> Option<crate::config::McpOAuthConfig> {
    match (base, overlay) {
        (None, None) => None,
        (Some(only), None) | (None, Some(only)) => Some(only.clone()),
        (Some(base), Some(overlay)) => Some(crate::config::McpOAuthConfig {
            client_id: overlay.client_id.clone().or_else(|| base.client_id.clone()),
            issuer: overlay.issuer.clone().or_else(|| base.issuer.clone()),
            resource: overlay.resource.clone().or_else(|| base.resource.clone()),
            scopes: if overlay.scopes.is_empty() {
                base.scopes.clone()
            } else {
                overlay.scopes.clone()
            },
            // Round 262: sign-in fields merge the
            // same way. The secret pair moves
            // together: an overlay that sets either
            // spelling replaces both, so a stale
            // env name cannot shadow a newer
            // literal (or vice versa).
            callback_port: overlay.callback_port.or(base.callback_port),
            redirect_uri: overlay
                .redirect_uri
                .clone()
                .or_else(|| base.redirect_uri.clone()),
            auth_server_metadata_url: overlay
                .auth_server_metadata_url
                .clone()
                .or_else(|| base.auth_server_metadata_url.clone()),
            client_secret_env: if overlay.has_client_secret() {
                overlay.client_secret_env.clone()
            } else {
                base.client_secret_env.clone()
            },
            client_secret: if overlay.has_client_secret() {
                overlay.client_secret.clone()
            } else {
                base.client_secret.clone()
            },
        }),
    }
}

/// Normalize a transport spelling the way config import does:
/// OpenCode's `remote`/`local` and bare `http` become our
/// names; anything else is preserved so [`InstalledMcpServer::
/// problem`] can name it.
fn normalize_transport(raw: Option<&str>, url: Option<&str>) -> String {
    match raw.map(str::trim) {
        Some("remote") | Some("http") | Some("streamable-http") => "streamable-http".into(),
        Some("sse") => "sse".into(),
        Some("local") | Some("stdio") => "stdio".into(),
        Some(other) if !other.is_empty() => other.to_string(),
        _ if url.is_some() => "streamable-http".into(),
        _ => "stdio".into(),
    }
}

/// String field of a JSON object; a present-but-wrong-typed
/// value is a load problem, not a silent absence.
fn installed_str_field(
    obj: &serde_json::Map<String, Value>,
    keys: &[&str],
    problems: &mut Vec<String>,
) -> Option<String> {
    for key in keys {
        match obj.get(*key) {
            None | Some(Value::Null) => continue,
            Some(Value::String(value)) => return Some(value.clone()),
            Some(_) => {
                problems.push(format!("{key} is not a string"));
                return None;
            }
        }
    }
    None
}

/// Parse one `mcp.json` entry. Loose about shapes other tools
/// write (command as an array, `environment` for `env`), strict
/// about never guessing past a wrong-typed field.
pub(crate) fn parse_installed_entry(id: &str, value: &Value) -> InstalledMcpServer {
    let mut problems: Vec<String> = Vec::new();
    let empty = serde_json::Map::new();
    let obj = match value.as_object() {
        Some(obj) => obj,
        None => {
            problems.push("entry is not a JSON object".to_string());
            &empty
        }
    };
    let url = installed_str_field(obj, &["url"], &mut problems);
    // Round 255: carry the declared OAuth
    // registration identifiers (either spelling)
    // so desktop sign-in can use a pre-registered
    // client. Round 262 also carries the v2
    // sign-in fields; a declared
    // `client_secret`/`clientSecret` is carried
    // in memory only (never serialized/shown —
    // see McpOAuthConfig), unlike config import,
    // which must not copy a literal secret into
    // another file. Token fields are dropped. A
    // wrong-typed field is a load problem naming
    // the key only, never the value.
    let mut oauth = None;
    // Round 261: `oauth: false` is OpenCode's
    // header/API-key spelling — no sign-in, not
    // a load problem (and never OAuth-marked).
    let mut oauth_disabled = false;
    match obj.get("oauth") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(false)) => oauth_disabled = true,
        Some(Value::Object(oauth_obj)) => {
            let mut registration = crate::config::McpOAuthConfig::default();
            let mut oauth_str = |keys: &[&str], label: &str| -> Option<String> {
                for key in keys {
                    match oauth_obj.get(*key) {
                        None | Some(Value::Null) => continue,
                        Some(Value::String(value)) => {
                            let value = value.trim();
                            return (!value.is_empty()).then(|| value.to_string());
                        }
                        Some(_) => {
                            problems.push(format!("oauth.{label} is not a string"));
                            return None;
                        }
                    }
                }
                None
            };
            registration.client_id = oauth_str(&["client_id", "clientId"], "client_id");
            registration.issuer = oauth_str(&["issuer", "authorization_server"], "issuer");
            registration.resource = oauth_str(&["resource"], "resource");
            // Round 262: v2 sign-in fields. Shapes
            // are validated in problem()/
            // signin_problem(); wrong types are
            // load problems here, values unrepeated.
            registration.redirect_uri = oauth_str(&["redirect_uri"], "redirect_uri");
            registration.auth_server_metadata_url =
                oauth_str(&["auth_server_metadata_url"], "auth_server_metadata_url");
            registration.client_secret_env = oauth_str(&["client_secret_env"], "client_secret_env");
            registration.client_secret =
                oauth_str(&["client_secret", "clientSecret"], "client_secret");
            match oauth_obj.get("scopes") {
                None | Some(Value::Null) => {
                    if let Some(scope) = oauth_str(&["scope"], "scope") {
                        registration.scopes =
                            scope.split_whitespace().map(str::to_string).collect();
                    }
                }
                Some(Value::Array(scopes)) => {
                    for scope in scopes {
                        match scope.as_str() {
                            Some(scope) if !scope.trim().is_empty() => {
                                registration.scopes.push(scope.trim().to_string());
                            }
                            _ => problems.push("oauth.scopes contains a non-string".to_string()),
                        }
                    }
                }
                Some(_) => problems.push("oauth.scopes is not an array".to_string()),
            }
            match oauth_obj.get("callback_port") {
                None | Some(Value::Null) => {}
                Some(value) => match value
                    .as_u64()
                    .and_then(|port| u16::try_from(port).ok())
                    .filter(|port| *port != 0)
                {
                    Some(port) => registration.callback_port = Some(port),
                    None => problems
                        .push("oauth.callback_port is not a port from 1 through 65535".to_string()),
                },
            }
            oauth = Some(registration);
        }
        Some(_) => {
            problems.push("oauth is not an object or false".to_string());
            oauth = Some(crate::config::McpOAuthConfig::default());
        }
    }
    let auth = installed_str_field(obj, &["auth"], &mut problems).or_else(|| {
        if oauth_disabled {
            None
        } else {
            oauth.as_ref().map(|_| "oauth".to_string())
        }
    });
    // Command: string + args, or the OpenCode array form.
    let (mut command, mut args) = (None, Vec::new());
    match obj.get("command") {
        None | Some(Value::Null) => {}
        Some(Value::String(cmd)) => command = Some(cmd.clone()),
        Some(Value::Array(parts)) => {
            let mut strings = Vec::new();
            for part in parts {
                match part.as_str() {
                    Some(part) => strings.push(part.to_string()),
                    None => problems.push("command array contains a non-string".to_string()),
                }
            }
            if let Some((first, rest)) = strings.split_first() {
                command = Some(first.clone());
                args = rest.to_vec();
            }
        }
        Some(_) => problems.push("command is not a string or string array".to_string()),
    }
    if args.is_empty() {
        match obj.get("args") {
            None | Some(Value::Null) => {}
            Some(Value::Array(items)) => {
                for item in items {
                    match item.as_str() {
                        Some(item) => args.push(item.to_string()),
                        None => problems.push("args contains a non-string".to_string()),
                    }
                }
            }
            Some(_) => problems.push("args is not an array".to_string()),
        }
    }
    let mut string_map = |keys: &[&str], label: &str| -> Vec<(String, String)> {
        for key in keys {
            match obj.get(*key) {
                None | Some(Value::Null) => continue,
                Some(Value::Object(map)) => {
                    let mut out = Vec::new();
                    for (name, value) in map {
                        match value.as_str() {
                            Some(value) => out.push((name.clone(), value.to_string())),
                            None => problems.push(format!("{label}.{name} is not a string")),
                        }
                    }
                    out.sort();
                    return out;
                }
                Some(_) => {
                    problems.push(format!("{key} is not an object"));
                    return Vec::new();
                }
            }
        }
        Vec::new()
    };
    let env = string_map(&["env", "environment"], "env");
    let headers = string_map(&["headers"], "headers");
    let mut enabled = match obj.get("enabled") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(enabled)) => *enabled,
        Some(_) => {
            problems.push("enabled is not true/false".to_string());
            false
        }
    };
    // Round 261: OpenCode v2 `disabled` — either
    // spelling's disable sticks (tighten-only:
    // `enabled: true` beside `disabled: true`
    // stays disabled). A wrong-typed value is a
    // load problem and disables, never guesses
    // the server back on.
    match obj.get("disabled") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(true)) => enabled = false,
        Some(Value::Bool(false)) => {}
        Some(_) => {
            problems.push("disabled is not true/false".to_string());
            enabled = false;
        }
    }
    // Round 261: `cwd` (local), `protocol`,
    // `codemode`, `pool` — validated shapes;
    // semantics in `problem()` / `notes()`.
    let cwd = installed_str_field(obj, &["cwd"], &mut problems);
    let protocol = match obj.get("protocol") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => match value.trim() {
            "auto" | "legacy" | "2026-07-28" => Some(value.trim().to_string()),
            _ => {
                problems.push("protocol is not auto, legacy or 2026-07-28".to_string());
                None
            }
        },
        Some(_) => {
            problems.push("protocol is not a string".to_string());
            None
        }
    };
    let mut bool_field = |key: &str| -> Option<bool> {
        match obj.get(key) {
            None | Some(Value::Null) => None,
            Some(Value::Bool(value)) => Some(*value),
            Some(_) => {
                problems.push(format!("{key} is not true/false"));
                None
            }
        }
    };
    let codemode = bool_field("codemode");
    let pool = bool_field("pool");
    // Round 227: scalar `timeout` (OpenCode, ms)
    // or our `timeout_ms`; range checked in
    // `problem()` so the entry lists with the
    // reason instead of vanishing. Round 260: a
    // `timeout` object is the per-purpose
    // override form; bad fields are load
    // problems (listed, never connected
    // half-configured), values never echoed.
    let mut timeouts = McpTimeoutOverrides::default();
    let timeout_ms = match obj.get("timeout").or_else(|| obj.get("timeout_ms")) {
        None | Some(Value::Null) => None,
        Some(value @ Value::Object(_)) => {
            let mut local = Vec::new();
            timeouts = parse_mcp_timeout_object(value, "timeout", &mut local);
            problems.extend(local);
            None
        }
        Some(value) => match value.as_u64() {
            Some(timeout) => Some(timeout),
            None => {
                problems.push(
                    "timeout is not a whole number of milliseconds or a timeout object".to_string(),
                );
                None
            }
        },
    };
    let transport_raw = installed_str_field(obj, &["type", "transport"], &mut problems);
    InstalledMcpServer {
        transport: normalize_transport(transport_raw.as_deref(), url.as_deref()),
        id: id.to_string(),
        url,
        command,
        args,
        auth,
        oauth,
        enabled,
        source: InstalledSource::McpJson,
        also_trusted: false,
        catalog: get_entry(id).is_some(),
        env,
        headers,
        timeout_ms,
        timeouts,
        global_timeouts: McpTimeoutSettings::default(),
        cwd,
        oauth_disabled,
        protocol,
        codemode,
        pool,
        load_problem: if problems.is_empty() {
            None
        } else {
            Some(problems.join("; "))
        },
    }
}

/// Every installed MCP server: `config.json`'s `mcp` map merged
/// with `<config_dir>/mcp.json` (`mcpServers`), sorted by id.
/// Read-only — creates nothing, connects nowhere. An
/// unparseable `mcp.json` (or a non-object root/`mcpServers`)
/// is an error naming the file, never a silent empty list: the
/// caller decides whether that blocks the turn or is a warning
/// beside it. A missing/empty `mcp.json` is simply no installs.
pub fn installed_servers(
    config_dir: impl AsRef<Path>,
    config: &crate::config::AppConfig,
) -> Result<Vec<InstalledMcpServer>> {
    let mut by_id: std::collections::BTreeMap<String, InstalledMcpServer> =
        std::collections::BTreeMap::new();
    for (id, server) in &config.mcp {
        by_id.insert(
            id.clone(),
            InstalledMcpServer {
                id: id.clone(),
                transport: normalize_transport(server.transport.as_deref(), server.url.as_deref()),
                url: server.url.clone(),
                command: server.command.clone(),
                args: server.args.clone(),
                auth: server.auth.clone(),
                oauth: server.oauth.clone(),
                enabled: server.effective_enabled(),
                source: InstalledSource::ConfigJson,
                also_trusted: false,
                catalog: get_entry(id).is_some(),
                env: server
                    .env
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect(),
                headers: server
                    .headers
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect(),
                timeout_ms: server.scalar_timeout_ms(),
                timeouts: server.timeout_overrides(),
                global_timeouts: McpTimeoutSettings::default(),
                cwd: server.cwd.clone(),
                oauth_disabled: server.oauth_disabled,
                protocol: server.protocol.clone(),
                codemode: server.codemode,
                pool: server.pool,
                load_problem: server.field_problem(),
            },
        );
    }
    let path = config_dir.as_ref().join("mcp.json");
    if path.exists() {
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        if !text.trim().is_empty() {
            // The serde message can quote the offending value;
            // position only, like config inspection.
            let root: Value = serde_json::from_str(&text).map_err(|err| {
                anyhow::anyhow!(
                    "{} is not valid JSON (line {}, column {}); not connecting \
                     any MCP server from it",
                    path.display(),
                    err.line(),
                    err.column()
                )
            })?;
            let root_obj = root.as_object().ok_or_else(|| {
                anyhow::anyhow!(
                    "{} does not contain a JSON object; not connecting any MCP \
                     server from it",
                    path.display()
                )
            })?;
            let servers = match root_obj.get("mcpServers") {
                None | Some(Value::Null) => None,
                Some(Value::Object(servers)) => Some(servers),
                Some(_) => {
                    bail!(
                        "mcpServers in {} is not an object; not connecting any \
                         MCP server from it",
                        path.display()
                    )
                }
            };
            if let Some(servers) = servers {
                for (id, value) in servers {
                    let mut entry = parse_installed_entry(id, value);
                    if let Some(existing) = by_id.get(id) {
                        // mcp.json fields win (see module note);
                        // a disable in either file sticks, and
                        // an auth the stub recorded survives an
                        // mcp.json entry that omits it.
                        entry.enabled = entry.enabled && existing.enabled;
                        // Round 261: `oauth: false` in
                        // either twin file sticks (no
                        // sign-in is the tighten-only
                        // direction), clearing an OAuth
                        // declaration from the other.
                        if entry.oauth_disabled || existing.oauth_disabled {
                            entry.oauth_disabled = true;
                            if entry.auth.as_deref() == Some("oauth") {
                                entry.auth = None;
                            }
                        }
                        if entry.auth.is_none() && !entry.oauth_disabled {
                            entry.auth = existing.auth.clone();
                        }
                        if entry.cwd.is_none() {
                            entry.cwd = existing.cwd.clone();
                        }
                        if entry.protocol.is_none() {
                            entry.protocol = existing.protocol.clone();
                        }
                        if entry.codemode.is_none() {
                            entry.codemode = existing.codemode;
                        }
                        if entry.pool.is_none() {
                            entry.pool = existing.pool;
                        }
                        // Round 255: registration identifiers
                        // merge field-wise (the config twin
                        // is often the OAuth stub that
                        // recorded them).
                        entry.oauth =
                            merge_oauth_registration(existing.oauth.as_ref(), entry.oauth.as_ref());
                        entry.source = InstalledSource::Both;
                    }
                    by_id.insert(id.clone(), entry);
                }
            }
        }
    }
    Ok(by_id.into_values().collect())
}

/// Overlay one installed entry over another (round
/// 226): the overlay's fields win where it actually
/// sets them (a user OAuth stub with no url/command
/// inherits the trusted entry's endpoint), env and
/// headers merge per key, and a disable in either
/// layer sticks — the same rule the two user files
/// already had, extended to trusted layers so a
/// server disabled in global config cannot be
/// silently re-enabled by a stray user entry (edit
/// the layer that disabled it). `source` is the
/// caller's to set; `also_trusted` is preserved.
pub(crate) fn overlay_installed(
    base: &InstalledMcpServer,
    overlay: &InstalledMcpServer,
) -> InstalledMcpServer {
    let mut merged = overlay.clone();
    if merged.url.is_none() {
        merged.url = base.url.clone();
    }
    if merged.command.is_none() {
        merged.command = base.command.clone();
    }
    if merged.args.is_empty() {
        merged.args = base.args.clone();
    }
    if merged.auth.is_none() {
        merged.auth = base.auth.clone();
    }
    merged.oauth = merge_oauth_registration(base.oauth.as_ref(), overlay.oauth.as_ref());
    // A stub overlay (no endpoint of its own) keeps
    // the base transport; a real entry's transport
    // is its own.
    if overlay.url.is_none() && overlay.command.is_none() {
        merged.transport = base.transport.clone();
        if merged.load_problem.is_none() {
            merged.load_problem = base.load_problem.clone();
        }
    }
    let merge_pairs = |base: &[(String, String)], overlay: &[(String, String)]| {
        let mut map: std::collections::BTreeMap<String, String> = base.iter().cloned().collect();
        for (name, value) in overlay {
            map.insert(name.clone(), value.clone());
        }
        map.into_iter().collect::<Vec<_>>()
    };
    merged.env = merge_pairs(&base.env, &overlay.env);
    merged.headers = merge_pairs(&base.headers, &overlay.headers);
    if merged.timeout_ms.is_none() {
        merged.timeout_ms = base.timeout_ms;
    }
    // Round 260: per-purpose overrides merge
    // field-for-field, overlay wins.
    let mut timeouts = base.timeouts;
    timeouts.overlay(overlay.timeouts);
    merged.timeouts = timeouts;
    // Round 261: cwd/protocol/codemode/pool
    // overlay where set; `oauth: false` in the
    // overlay clears sign-in, an overlay OAuth
    // declaration re-enables it over a base
    // `oauth: false`, a silent overlay inherits
    // the base.
    if merged.cwd.is_none() {
        merged.cwd = base.cwd.clone();
    }
    if merged.protocol.is_none() {
        merged.protocol = base.protocol.clone();
    }
    if merged.codemode.is_none() {
        merged.codemode = base.codemode;
    }
    if merged.pool.is_none() {
        merged.pool = base.pool;
    }
    if overlay.oauth_disabled {
        merged.oauth_disabled = true;
        if merged.auth.as_deref() == Some("oauth") {
            merged.auth = None;
        }
    } else if overlay.auth.as_deref() == Some("oauth") || overlay.oauth.is_some() {
        merged.oauth_disabled = false;
    } else {
        merged.oauth_disabled = base.oauth_disabled;
        if merged.oauth_disabled && merged.auth.as_deref() == Some("oauth") {
            merged.auth = None;
        }
    }
    merged.enabled = overlay.enabled && base.enabled;
    merged.also_trusted = base.also_trusted
        || overlay.also_trusted
        || matches!(
            base.source,
            InstalledSource::GlobalOpencode | InstalledSource::CustomConfig
        );
    merged
}

/// [`installed_servers`] plus trusted OpenCode layers
/// (round 226): `trusted` entries (global /
/// `OPENCODE_CONFIG`, already merged by
/// `crate::merged_config`) sit under the user files —
/// a user entry overlays field-for-field, a disable
/// in any layer sticks, and a server only a trusted
/// layer names is installed with that source. A
/// project `opencode.json` never contributes here:
/// a checkout must not live-add a server command.
pub fn installed_servers_with_trusted(
    config_dir: impl AsRef<Path>,
    config: &crate::config::AppConfig,
    trusted: &[InstalledMcpServer],
) -> Result<Vec<InstalledMcpServer>> {
    let user = installed_servers(config_dir, config)?;
    let mut by_id: std::collections::BTreeMap<String, InstalledMcpServer> =
        trusted.iter().map(|s| (s.id.clone(), s.clone())).collect();
    for entry in user {
        match by_id.get(&entry.id) {
            Some(base) => {
                let mut merged = overlay_installed(base, &entry);
                merged.source = entry.source;
                by_id.insert(entry.id.clone(), merged);
            }
            None => {
                by_id.insert(entry.id.clone(), entry);
            }
        }
    }
    // Round 240: an `mcp.use` policy deny removes
    // the server however it was configured
    // (OpenCode removes it from the catalog).
    // The raw `installed_servers` list stays
    // unfiltered so edit verbs can still remove
    // or disable the underlying entry.
    let policies = config.policies_in_force();
    // Round 260: stamp the effective global
    // timeout defaults on every entry so CLI +
    // desktop connect sites apply them without
    // re-discovering merged config.
    let global_timeouts = config.mcp_timeouts_in_force();
    Ok(by_id
        .into_values()
        .filter(|server| !policies.mcp_denied(&server.id))
        .map(|mut server| {
            server.global_timeouts = global_timeouts.clone();
            server
        })
        .collect())
}

// ---------------------------------------------------------------------------
// OAuth sign-in status (round 358): OpenCode's `mcp auth list`
// lists OAuth-capable servers and their authentication status,
// and `mcp logout` removes the stored credentials. Here the
// credentials are OS-keyring entries (tokens + any
// server-issued client secret); status is presence only —
// values are never read into a report, an unreadable keyring
// is `unknown`, never `not_signed_in`, and a configured
// Authorization header is named as a credential that a
// keyring logout does not remove (its value never shown).
// Signing IN stays a desktop browser flow; nothing here
// contacts a server or starts OAuth.
// ---------------------------------------------------------------------------

/// Whether stored sign-in material exists, as far as the
/// caller could tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum McpSignIn {
    SignedIn,
    NotSignedIn,
    /// The keyring could not be read here.
    Unknown,
    /// Not an OAuth server, so no sign-in is expected.
    NotApplicable,
}

impl McpSignIn {
    pub fn label(&self) -> &'static str {
        match self {
            McpSignIn::SignedIn => "signed_in",
            McpSignIn::NotSignedIn => "not_signed_in",
            McpSignIn::Unknown => "unknown",
            McpSignIn::NotApplicable => "not_applicable",
        }
    }
}

/// One installed server's OAuth status. Names/counts only:
/// no URL, header/env values, or token material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpAuthStatus {
    pub id: String,
    pub transport: String,
    pub enabled: bool,
    pub source: InstalledSource,
    pub catalog: bool,
    /// Declares OAuth sign-in and has not disabled it
    /// (`oauth: false` servers are never capable).
    pub oauth_capable: bool,
    pub oauth_disabled: bool,
    pub sign_in: McpSignIn,
    /// An `Authorization` header is configured — a
    /// credential a keyring logout leaves in place.
    pub header_credential: bool,
    /// Structural problem, if the entry cannot connect.
    pub problem: Option<String>,
}

impl InstalledMcpServer {
    /// Round 358: OAuth sign-in applies only where the
    /// entry declares it (`auth: "oauth"`, including an
    /// `oauth: {...}` registration) and `oauth: false`
    /// has not switched it off.
    pub fn oauth_capable(&self) -> bool {
        self.auth.as_deref() == Some("oauth") && !self.oauth_disabled
    }

    /// Round 358: a configured Authorization header
    /// (name matched case-insensitively; value never
    /// inspected beyond presence).
    pub fn has_header_credential(&self) -> bool {
        self.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("authorization") && !value.trim().is_empty()
        })
    }
}

/// Round 358: classify every installed server. The
/// `sign_in` lookup is consulted only for OAuth-capable
/// servers; an error there is `unknown`, not absent.
pub fn mcp_auth_statuses(
    servers: &[InstalledMcpServer],
    sign_in: &dyn Fn(&str) -> Result<bool>,
) -> Vec<McpAuthStatus> {
    servers
        .iter()
        .map(|server| {
            let oauth_capable = server.oauth_capable();
            McpAuthStatus {
                id: server.id.clone(),
                transport: server.transport.clone(),
                enabled: server.enabled,
                source: server.source,
                catalog: server.catalog,
                oauth_capable,
                oauth_disabled: server.oauth_disabled,
                sign_in: if !oauth_capable {
                    McpSignIn::NotApplicable
                } else {
                    match sign_in(&server.id) {
                        Ok(true) => McpSignIn::SignedIn,
                        Ok(false) => McpSignIn::NotSignedIn,
                        Err(_) => McpSignIn::Unknown,
                    }
                },
                header_credential: server.has_header_credential(),
                problem: server.problem(),
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Round 360: OpenCode `mcp debug <name>` — debug OAuth
// connection issues for one MCP server. This is the
// offline half, stated plainly: everything knowable
// without contacting or spawning the server (entry
// state, structural problem, unapplied-field notes,
// OAuth capability, stored sign-in presence, header
// credential) plus the next step each state implies.
// It never starts OAuth, never reads a token value,
// and never probes the server — `boc mcp check <id>`
// is the explicit probe, named as a next step only
// when the entry is structurally ready. Names/counts/
// presence only: env/header values, args, redirect
// paths, metadata URLs and secrets never travel.
// ---------------------------------------------------------------------------

/// Round 360: one server's offline debug report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpDebugReport {
    pub id: String,
    pub transport: String,
    pub enabled: bool,
    pub source: InstalledSource,
    pub catalog: bool,
    pub also_trusted: bool,
    /// Redacted URL (remote) or command (stdio), as
    /// the installed listing shows; args counted.
    pub target: Option<String>,
    pub args_count: usize,
    /// Env/header names only, never values.
    pub env_names: Vec<String>,
    pub header_names: Vec<String>,
    pub auth: Option<String>,
    pub oauth_capable: bool,
    pub oauth_disabled: bool,
    pub sign_in: McpSignIn,
    pub header_credential: bool,
    pub has_oauth_registration: bool,
    pub oauth_callback_port: Option<u16>,
    pub has_oauth_redirect_uri: bool,
    pub has_auth_server_metadata_url: bool,
    pub has_oauth_client_secret: bool,
    pub timeout_ms: Option<u64>,
    pub timeouts: McpTimeoutOverrides,
    pub protocol: Option<String>,
    pub codemode: Option<bool>,
    pub pool: Option<bool>,
    pub has_cwd: bool,
    pub problem: Option<String>,
    pub notes: Vec<String>,
    /// `problem` | `disabled` | `needs_sign_in` |
    /// `sign_in_unknown` | `ready_to_check`.
    pub verdict: String,
    pub next_steps: Vec<String>,
}

/// Round 360: build the debug report. The sign-in
/// lookup is consulted only for OAuth-capable
/// servers, exactly as in [`mcp_auth_statuses`].
pub fn mcp_debug_report(
    server: &InstalledMcpServer,
    sign_in: &dyn Fn(&str) -> Result<bool>,
) -> McpDebugReport {
    let status = mcp_auth_statuses(std::slice::from_ref(server), sign_in)
        .into_iter()
        .next()
        .expect("one server, one status");
    let problem = server.problem();
    let (verdict, next_steps): (&str, Vec<String>) = if let Some(problem) = &problem {
        (
            "problem",
            vec![
                format!(
                    "fix the entry where it is defined ({}): {problem}",
                    server.source.label()
                ),
                "nothing was contacted or spawned; re-run debug after the fix".to_string(),
            ],
        )
    } else if !server.enabled {
        (
            "disabled",
            vec![
                format!(
                    "the server is disabled and will not auto-connect; \
                     `boc mcp enable {}` turns it back on",
                    server.id
                ),
                "a disabled server can still be probed explicitly with \
                 `boc mcp check <id>`"
                    .to_string(),
            ],
        )
    } else if status.oauth_capable
        && status.sign_in == McpSignIn::NotSignedIn
        && !status.header_credential
    {
        (
            "needs_sign_in",
            vec![
                "no stored OAuth sign-in and no Authorization header — \
                 sign in from the app (desktop browser flow); this \
                 terminal cannot start OAuth"
                    .to_string(),
                format!(
                    "after signing in, `boc mcp check {}` probes the connection",
                    server.id
                ),
            ],
        )
    } else if status.oauth_capable && status.sign_in == McpSignIn::Unknown {
        (
            "sign_in_unknown",
            vec![
                "the OS keyring could not be read here, so a stored \
                 sign-in is unknown, not absent"
                    .to_string(),
                format!(
                    "`boc mcp check {}` probes the connection explicitly",
                    server.id
                ),
            ],
        )
    } else {
        let mut steps = vec![format!(
            "the entry is structurally ready; `boc mcp check {}` \
             probes it (initialize + list calls only)",
            server.id
        )];
        if status.header_credential {
            steps.push(
                "an Authorization header is configured — it authenticates \
                 without any OAuth sign-in, and `boc mcp logout` does not \
                 remove it"
                    .to_string(),
            );
        }
        if status.oauth_capable && status.sign_in == McpSignIn::SignedIn {
            steps.push(format!(
                "a stored sign-in is present; `boc mcp logout {}` \
                 previews clearing it",
                server.id
            ));
        }
        ("ready_to_check", steps)
    };
    McpDebugReport {
        id: server.id.clone(),
        transport: server.transport.clone(),
        enabled: server.enabled,
        source: server.source,
        catalog: server.catalog,
        also_trusted: server.also_trusted,
        target: match (&server.url, &server.command) {
            (Some(url), _) => Some(crate::config::redact_url(url)),
            (None, Some(command)) => Some(command.clone()),
            (None, None) => None,
        },
        args_count: server.args.len(),
        env_names: server.env.iter().map(|(name, _)| name.clone()).collect(),
        header_names: server.header_names(),
        auth: server.auth.clone(),
        oauth_capable: status.oauth_capable,
        oauth_disabled: status.oauth_disabled,
        sign_in: status.sign_in,
        header_credential: status.header_credential,
        has_oauth_registration: server.oauth.is_some(),
        oauth_callback_port: server.oauth.as_ref().and_then(|o| o.callback_port),
        has_oauth_redirect_uri: server
            .oauth
            .as_ref()
            .is_some_and(|o| o.redirect_uri.is_some()),
        has_auth_server_metadata_url: server
            .oauth
            .as_ref()
            .is_some_and(|o| o.auth_server_metadata_url.is_some()),
        has_oauth_client_secret: server.oauth.as_ref().is_some_and(|o| o.has_client_secret()),
        timeout_ms: server.timeout_ms,
        timeouts: server.timeouts,
        protocol: server.protocol.clone(),
        codemode: server.codemode,
        pool: server.pool,
        has_cwd: server.cwd.is_some(),
        problem,
        notes: server.notes(),
        verdict: verdict.to_string(),
        next_steps,
    }
}

// ---------------------------------------------------------------------------
// Enable/disable an installed server (round 54).
//
// Round 53 made every enabled installed server connect
// automatically in headless chat — but the only way to stop one
// was hand-editing `mcp.json`/`config.json`, files that can hold
// env/header secrets, and a disable written in one file could be
// undone by the twin entry in the other (a disable in either
// sticks, so enabling must clear both). [`set_installed_enabled`]
// is the reversible switch: disable writes `"enabled": false`
// into every file naming the server, enable removes that key
// (absent = enabled, the default) from every file naming it.
// The entry itself, its env/headers and any OAuth token in the
// OS keyring are untouched — this is not uninstall, and
// `boc mcp enable <id>` undoes it exactly. Edits are raw-JSON,
// so unknown keys and secret values are preserved without ever
// being printed; both files are fully validated before either
// is written, each write is temp-file + rename preserving the
// file mode, and a no-op / dry run writes nothing. Two files
// cannot rename atomically together, so both temp files are
// prepared before either rename; a failure between renames
// still leaves a safe state (a half-disable is disabled, a
// half-enable is still disabled — never silently enabled).
// ---------------------------------------------------------------------------

/// One file's part in an enable/disable edit. No values from
/// the entry are carried — only its enabled state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpEnabledFile {
    /// `"mcp.json"` or `"config.json"`.
    pub file: String,
    pub path: String,
    /// The server is named in this file.
    pub present: bool,
    /// Stored `enabled` before the edit; `null` when the key
    /// is absent (the default, enabled) or the server is not
    /// in this file.
    pub previous_enabled: Option<bool>,
    /// This file was (or, dry-run, would be) rewritten.
    pub written: bool,
}

/// What an enable/disable did (or, dry-run, would do).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpEnabledEdit {
    pub id: String,
    /// Requested state after the edit.
    pub enabled: bool,
    /// Merged state before the edit (a disable in either file
    /// means disabled).
    pub previous_enabled: bool,
    pub dry_run: bool,
    /// Any file needed flipping (false = already that way).
    pub changed: bool,
    /// Which file(s) name the server.
    pub source: InstalledSource,
    pub files: Vec<McpEnabledFile>,
    /// Why the server still cannot connect, if it cannot —
    /// enabling a broken entry does not fix it, and the caller
    /// should say so instead of implying success.
    pub problem: Option<String>,
}

/// Read one of the two server files as raw JSON for editing.
/// Missing/empty is `None` (no installs there); unparseable or
/// non-object is a refusal naming the file, position only —
/// the serde message can quote a secret value.
fn read_server_file(path: &Path) -> Result<Option<Value>> {
    if !path.exists() {
        return Ok(None);
    }
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    if text.trim().is_empty() {
        return Ok(None);
    }
    let root: Value = serde_json::from_str(&text).map_err(|err| {
        anyhow::anyhow!(
            "{} is not valid JSON (line {}, column {}) — refusing to edit it; \
             nothing was changed",
            path.display(),
            err.line(),
            err.column()
        )
    })?;
    if !root.is_object() {
        bail!(
            "{} does not contain a JSON object — refusing to edit it; nothing was changed",
            path.display()
        );
    }
    Ok(Some(root))
}

/// The server map inside a raw file (`mcpServers` / `mcp`), if
/// present. A present-but-non-object map is a refusal: guessing
/// past it could drop every other server.
fn server_map<'a>(
    root: &'a Value,
    key: &str,
    path: &Path,
) -> Result<Option<&'a serde_json::Map<String, Value>>> {
    match root.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map)),
        Some(_) => bail!(
            "{key} in {} is not an object — refusing to edit it; nothing was changed",
            path.display()
        ),
    }
}

/// Write `root` to `path` via a temp file in the same
/// directory, preserving the existing file's mode on Unix.
/// Returns the temp path; the caller renames (so both files'
/// temps exist before either rename).
fn prepare_json_write(path: &Path, root: &Value) -> Result<PathBuf> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mcp.json".to_string());
    let temp = dir.join(format!(".{name}.tmp-{}", uuid::Uuid::new_v4()));
    let text = format!("{}\n", serde_json::to_string_pretty(root)?);
    let result = (|| -> Result<()> {
        std::fs::write(&temp, &text).with_context(|| format!("writing {}", temp.display()))?;
        #[cfg(unix)]
        if let Ok(meta) = std::fs::metadata(path) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                &temp,
                std::fs::Permissions::from_mode(meta.permissions().mode()),
            );
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result?;
    Ok(temp)
}

/// Enable or disable one installed MCP server in both files
/// that can name it. See the section note above. An unknown id
/// is refused with the installed ids named (names only); a
/// wrong-typed entry or `enabled` value is refused rather than
/// guessed past, before anything is written.
pub fn set_installed_enabled(
    config_dir: impl AsRef<Path>,
    id: &str,
    enabled: bool,
    dry_run: bool,
) -> Result<McpEnabledEdit> {
    let config_dir = config_dir.as_ref();
    if id.is_empty() || id.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("{id:?} is not an MCP server id — `boc mcp installed` lists them");
    }
    // (file label, path, map key) for both sources, mcp.json first.
    let sources = [
        ("mcp.json", config_dir.join("mcp.json"), "mcpServers"),
        ("config.json", config_dir.join("config.json"), "mcp"),
    ];
    let mut roots: Vec<Option<Value>> = Vec::new();
    for (_, path, _) in &sources {
        roots.push(read_server_file(path)?);
    }
    // config.json must still load as an AppConfig: editing
    // around a wrong-typed section would mask that the app
    // cannot read the file at all (same rule as config edit).
    if let Some(root) = &roots[1] {
        if let Err(err) = serde_json::from_value::<crate::config::AppConfig>(root.clone()) {
            bail!(
                "config.json values do not match the expected types (line {}, \
                 column {}) — refusing to edit it; see `boc config validate`, \
                 nothing was changed",
                err.line(),
                err.column()
            );
        }
    }

    // Validate both files and collect the current state before
    // writing anything.
    let mut files: Vec<McpEnabledFile> = Vec::new();
    let mut installed_ids: Vec<String> = Vec::new();
    let mut present_count = 0usize;
    let mut previous_enabled = true;
    for (index, (label, path, key)) in sources.iter().enumerate() {
        let map = match &roots[index] {
            Some(root) => server_map(root, key, path)?,
            None => None,
        };
        if let Some(map) = map {
            for name in map.keys() {
                if !installed_ids.contains(name) {
                    installed_ids.push(name.clone());
                }
            }
        }
        let entry = map.and_then(|map| map.get(id));
        let (present, stored) = match entry {
            None => (false, None),
            Some(value) => {
                let Some(obj) = value.as_object() else {
                    bail!(
                        "the {id:?} entry in {} is not a JSON object — refusing \
                         to edit it; nothing was changed",
                        path.display()
                    );
                };
                let stored = match obj.get("enabled") {
                    None | Some(Value::Null) => None,
                    Some(Value::Bool(value)) => Some(*value),
                    Some(_) => bail!(
                        "\"enabled\" for {id:?} in {} is not true/false — refusing \
                         to guess; fix it by hand, nothing was changed",
                        path.display()
                    ),
                };
                (true, stored)
            }
        };
        if present {
            present_count += 1;
            if stored == Some(false) {
                previous_enabled = false;
            }
        }
        files.push(McpEnabledFile {
            file: label.to_string(),
            path: path.display().to_string(),
            present,
            previous_enabled: stored,
            written: false,
        });
    }
    if present_count == 0 {
        installed_ids.sort();
        let known = if installed_ids.is_empty() {
            "no MCP servers are installed".to_string()
        } else {
            format!("installed: {}", installed_ids.join(", "))
        };
        bail!(
            "{id:?} is not installed ({known}) — `boc mcp` lists the catalog, \
             `boc mcp connect <id>` installs one; nothing was changed"
        );
    }
    let source = match (files[0].present, files[1].present) {
        (true, true) => InstalledSource::Both,
        (true, false) => InstalledSource::McpJson,
        _ => InstalledSource::ConfigJson,
    };

    // Why it still cannot connect (if it cannot), from the
    // merged view — enabling does not fix a broken entry.
    let config = match &roots[1] {
        Some(root) => {
            serde_json::from_value::<crate::config::AppConfig>(root.clone()).unwrap_or_default()
        }
        None => crate::config::AppConfig::default(),
    };
    let problem = installed_servers(config_dir, &config)
        .ok()
        .and_then(|servers| servers.into_iter().find(|s| s.id == id))
        .and_then(|server| server.problem());

    // Flip only the files that contradict the requested state:
    // disable writes `false` wherever it is not already false;
    // enable removes the key wherever it is false (an explicit
    // `true` is left alone — the state is already enabled).
    let mut pending: Vec<(usize, Value)> = Vec::new();
    for (index, (_, _, key)) in sources.iter().enumerate() {
        if !files[index].present {
            continue;
        }
        let needs_flip = if enabled {
            files[index].previous_enabled == Some(false)
        } else {
            files[index].previous_enabled != Some(false)
        };
        if !needs_flip {
            continue;
        }
        let mut root = roots[index].clone().expect("present entry implies a file");
        let entry = root
            .get_mut(key)
            .and_then(Value::as_object_mut)
            .and_then(|map| map.get_mut(id))
            .and_then(Value::as_object_mut)
            .expect("validated above");
        if enabled {
            entry.remove("enabled");
        } else {
            entry.insert("enabled".to_string(), Value::Bool(false));
        }
        pending.push((index, root));
    }
    let changed = !pending.is_empty();

    if changed && !dry_run {
        // Prepare every temp file before any rename.
        let mut temps: Vec<(usize, PathBuf)> = Vec::new();
        let mut prepare = || -> Result<()> {
            for (index, root) in &pending {
                temps.push((*index, prepare_json_write(&sources[*index].1, root)?));
            }
            Ok(())
        };
        if let Err(err) = prepare() {
            for (_, temp) in &temps {
                let _ = std::fs::remove_file(temp);
            }
            return Err(err);
        }
        for (index, temp) in &temps {
            let path = &sources[*index].1;
            if let Err(err) = std::fs::rename(temp, path) {
                let _ = std::fs::remove_file(temp);
                bail!(
                    "replacing {} failed ({err}); a disable in either file \
                     sticks, so the server is disabled overall either way — \
                     re-run the command to finish",
                    path.display()
                );
            }
            files[*index].written = true;
        }
    } else if changed {
        for (index, _) in &pending {
            files[*index].written = true;
        }
    }

    Ok(McpEnabledEdit {
        id: id.to_string(),
        enabled,
        previous_enabled,
        dry_run,
        changed,
        source,
        files,
        problem,
    })
}

// ---------------------------------------------------------------------------
// Remove an installed server (round 55).
//
// Round 54 added the reversible off switch, but uninstalling
// still meant hand-editing `mcp.json`/`config.json` — files
// that can hold env/header secrets — and deleting the entry
// from only one file left the twin behind (an OAuth-registration
// stub in config.json, or the real entry in mcp.json, still
// listed and, if enabled, still auto-connecting).
// [`remove_installed`] deletes the entry from every file naming
// it. It is deliberately dry-run shaped like the session
// lifecycle: the caller previews by default and only a
// confirmed call writes. The preview names what would be lost
// by count only (env/header/arg values are never carried in
// the report), whether the id is a catalog entry (reinstallable
// with `boc mcp connect`) or a custom/imported one (gone for
// good — there is no copy elsewhere), and whether an OAuth
// registration would go with it. Sign-in tokens in the OS
// keyring are NOT touched here; forgetting them is a separate,
// explicit caller decision (`--forget-sign-in` in the CLI), so
// a plain remove + reinstall keeps the sign-in and says so.
//
// A wrong-typed entry (not an object, `enabled` not true/false)
// is still removable — uninstalling a broken entry is exactly
// when this is needed — but a broken *file*, a non-object server
// map, or a config.json whose other sections do not type-check
// after the removal is refused before anything is written.
// Both temps are prepared before either rename, as in
// set_installed_enabled; a failure between renames leaves the
// server named in one file only, and re-running remove finishes
// the job (the error says so).
// ---------------------------------------------------------------------------

/// One file's part in a remove. Counts only — no entry values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpRemoveFile {
    /// `"mcp.json"` or `"config.json"`.
    pub file: String,
    pub path: String,
    /// The server is named in this file.
    pub present: bool,
    /// This file was (or, dry-run, would be) rewritten.
    pub written: bool,
    /// Env entries that would be deleted with the entry.
    pub env_count: usize,
    /// Header entries that would be deleted with the entry.
    pub headers_count: usize,
    /// Command args that would be deleted with the entry.
    pub args_count: usize,
    /// The entry carries an OAuth registration (`oauth` object).
    pub has_oauth_registration: bool,
}

/// What a remove did (or, dry-run, would do).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpRemoveEdit {
    pub id: String,
    pub dry_run: bool,
    /// The entry was actually deleted (`false` on a dry run).
    pub removed: bool,
    /// Which file(s) name the server.
    pub source: InstalledSource,
    /// True when `id` is a built-in catalog entry, so
    /// `boc mcp connect <id>` can reinstall it. A custom or
    /// imported entry has no other copy.
    pub catalog: bool,
    /// Merged state before the edit (a disable in either file
    /// means disabled; a wrong-typed `enabled` counts as
    /// enabled, matching the merged view's problem entry).
    pub previous_enabled: bool,
    pub files: Vec<McpRemoveFile>,
}

/// Count the deletable pieces of one raw entry, by shape only.
/// Loose about the spellings other tools write (`environment`
/// for `env`, command as an array), like the installed parser.
fn remove_entry_counts(value: &Value) -> (usize, usize, usize, bool) {
    let Some(obj) = value.as_object() else {
        return (0, 0, 0, false);
    };
    let map_len = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| obj.get(*key).and_then(Value::as_object))
            .map(|map| map.len())
            .unwrap_or(0)
    };
    let args = match obj.get("args") {
        Some(Value::Array(items)) => items.len(),
        _ => match obj.get("command") {
            // Command-as-array spelling: everything after the
            // program is an argument.
            Some(Value::Array(items)) => items.len().saturating_sub(1),
            _ => 0,
        },
    };
    let oauth = matches!(obj.get("oauth"), Some(value) if !value.is_null());
    (
        map_len(&["env", "environment"]),
        map_len(&["headers"]),
        args,
        oauth,
    )
}

/// Remove one installed MCP server from both files that can
/// name it. See the section note above. An unknown id is
/// refused with the installed ids named (names only), before
/// anything is written.
pub fn remove_installed(
    config_dir: impl AsRef<Path>,
    id: &str,
    dry_run: bool,
) -> Result<McpRemoveEdit> {
    let config_dir = config_dir.as_ref();
    if id.is_empty() || id.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("{id:?} is not an MCP server id — `boc mcp installed` lists them");
    }
    let sources = [
        ("mcp.json", config_dir.join("mcp.json"), "mcpServers"),
        ("config.json", config_dir.join("config.json"), "mcp"),
    ];
    let mut roots: Vec<Option<Value>> = Vec::new();
    for (_, path, _) in &sources {
        roots.push(read_server_file(path)?);
    }

    // Validate both files and collect what would be lost
    // before writing anything.
    let mut files: Vec<McpRemoveFile> = Vec::new();
    let mut installed_ids: Vec<String> = Vec::new();
    let mut present_count = 0usize;
    let mut previous_enabled = true;
    for (index, (label, path, key)) in sources.iter().enumerate() {
        let map = match &roots[index] {
            Some(root) => server_map(root, key, path)?,
            None => None,
        };
        if let Some(map) = map {
            for name in map.keys() {
                if !installed_ids.contains(name) {
                    installed_ids.push(name.clone());
                }
            }
        }
        let entry = map.and_then(|map| map.get(id));
        let (env_count, headers_count, args_count, has_oauth_registration) = match entry {
            Some(value) => {
                present_count += 1;
                if value.as_object().and_then(|obj| obj.get("enabled")) == Some(&Value::Bool(false))
                {
                    previous_enabled = false;
                }
                remove_entry_counts(value)
            }
            None => (0, 0, 0, false),
        };
        files.push(McpRemoveFile {
            file: label.to_string(),
            path: path.display().to_string(),
            present: entry.is_some(),
            written: false,
            env_count,
            headers_count,
            args_count,
            has_oauth_registration,
        });
    }
    if present_count == 0 {
        installed_ids.sort();
        let known = if installed_ids.is_empty() {
            "no MCP servers are installed".to_string()
        } else {
            format!("installed: {}", installed_ids.join(", "))
        };
        bail!("{id:?} is not installed ({known}) — nothing was removed");
    }
    let source = match (files[0].present, files[1].present) {
        (true, true) => InstalledSource::Both,
        (true, false) => InstalledSource::McpJson,
        _ => InstalledSource::ConfigJson,
    };

    // Build the post-removal roots first. config.json must
    // type-check as an AppConfig *after* the removal: a
    // wrong-typed entry being removed must not block its own
    // uninstall, but editing around a broken other section
    // would mask that the app cannot read the file at all.
    let mut pending: Vec<(usize, Value)> = Vec::new();
    for (index, (_, _, key)) in sources.iter().enumerate() {
        if !files[index].present {
            continue;
        }
        let mut root = roots[index].clone().expect("present entry implies a file");
        if let Some(map) = root.get_mut(key).and_then(Value::as_object_mut) {
            map.remove(id);
        }
        if index == 1 {
            if let Err(err) = serde_json::from_value::<crate::config::AppConfig>(root.clone()) {
                bail!(
                    "config.json values do not match the expected types (line {}, \
                     column {}) even without {id:?} — refusing to edit it; see \
                     `boc config validate`, nothing was removed",
                    err.line(),
                    err.column()
                );
            }
        }
        pending.push((index, root));
    }

    if dry_run {
        for (index, _) in &pending {
            files[*index].written = true;
        }
    } else {
        // Prepare every temp file before any rename.
        let mut temps: Vec<(usize, PathBuf)> = Vec::new();
        let mut prepare = || -> Result<()> {
            for (index, root) in &pending {
                temps.push((*index, prepare_json_write(&sources[*index].1, root)?));
            }
            Ok(())
        };
        if let Err(err) = prepare() {
            for (_, temp) in &temps {
                let _ = std::fs::remove_file(temp);
            }
            return Err(err);
        }
        for (index, temp) in &temps {
            let path = &sources[*index].1;
            if let Err(err) = std::fs::rename(temp, path) {
                let _ = std::fs::remove_file(temp);
                bail!(
                    "replacing {} failed ({err}); {id:?} may now be named in \
                     one file only — re-run `boc mcp remove {id} --yes` to finish",
                    path.display()
                );
            }
            files[*index].written = true;
        }
    }

    Ok(McpRemoveEdit {
        id: id.to_string(),
        dry_run,
        removed: !dry_run,
        source,
        catalog: get_entry(id).is_some(),
        previous_enabled,
        files,
    })
}

// ---------------------------------------------------------------------------
// Add a custom (non-catalog) server (round 57).
//
// The catalog covers seven servers; everything else — a local
// server from a README, a work-internal remote endpoint — could
// only be installed by hand-editing `mcp.json`, the file that
// can hold env/header secrets, with no validation until a chat
// turn silently skipped it (or `boc mcp check` reported the
// problem after the fact). [`add_custom`] is the write path for
// those: one stdio command or one streamable-HTTP URL, written
// to `mcp.json` only, validated with the same rules the connect
// path enforces ([`InstalledMcpServer::problem`]) so an entry
// this accepts is an entry chat will actually try to connect.
//
// Deliberate refusals, all before anything is written: a
// catalog id (`boc mcp connect` owns those, including their
// OAuth setup), an id already named in either file (overwriting
// could silently drop env/header secrets or an OAuth
// registration — remove first, deliberately), an unsafe URL
// (cleartext http off loopback, embedded credentials/query —
// tokens belong in headers/OAuth, not the URL), and secret
// *values* are never taken from the caller as displayable data:
// env/bearer values arrive already resolved from named
// environment variables by the CLI (never argv, where shell
// history and process lists would keep them), are written to
// `mcp.json` like existing env/header entries, and are carried
// in neither the report nor `Debug` — names and counts only.
// A dry run validates everything and creates nothing, not even
// the config directory.
// ---------------------------------------------------------------------------

/// What to add. `env` values and `bearer_token` are secrets:
/// the manual `Debug` impl shows names/counts only.
#[derive(Clone, PartialEq, Eq)]
pub struct McpAddSpec {
    pub id: String,
    /// Stdio executable; exactly one of this / `url`.
    pub command: Option<String>,
    pub args: Vec<String>,
    /// Streamable-HTTP endpoint; exactly one of this / `command`.
    pub url: Option<String>,
    /// Remote only: browser OAuth sign-in (auth recorded, no
    /// token written; sign-in happens in the app).
    pub oauth: bool,
    /// Stdio only: extra environment for the child.
    pub env: Vec<(String, String)>,
    /// Remote only: `Authorization: Bearer …` token.
    pub bearer_token: Option<String>,
    /// Start enabled (auto-connects in `boc chat` build mode)
    /// or disabled until `boc mcp enable <id>`.
    pub enabled: bool,
}

impl std::fmt::Debug for McpAddSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpAddSpec")
            .field("id", &self.id)
            .field("command", &self.command)
            .field("args_count", &self.args.len())
            .field("url", &self.url.as_deref().map(crate::config::redact_url))
            .field("oauth", &self.oauth)
            .field(
                "env_names",
                &self.env.iter().map(|(name, _)| name).collect::<Vec<_>>(),
            )
            .field("has_bearer_token", &self.bearer_token.is_some())
            .field("enabled", &self.enabled)
            .finish()
    }
}

/// What an add did (or, dry-run, would do). No secret values,
/// no arg values; the URL is redacted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpAddEdit {
    pub id: String,
    pub dry_run: bool,
    /// The entry was actually written (`false` on a dry run).
    pub added: bool,
    /// `"stdio"` or `"streamable-http"`.
    pub transport: String,
    pub command: Option<String>,
    pub args_count: usize,
    /// Redacted endpoint (remote only).
    pub url: Option<String>,
    /// `"oauth"` when browser sign-in was recorded.
    pub auth: Option<String>,
    /// Env variable names written (values never shown).
    pub env_names: Vec<String>,
    /// An `Authorization: Bearer …` header was written.
    pub has_bearer_token: bool,
    /// Env/bearer values were stored in `mcp.json` in plain
    /// text, like existing env/header entries — the caller
    /// should say to keep that file private.
    pub secrets_written: bool,
    pub enabled: bool,
    /// Where the entry was (or would be) written.
    pub config_path: String,
}

/// Ids that are `boc mcp` verbs; a server with one of these
/// names would make every later command ambiguous to read.
const MCP_RESERVED_IDS: &[&str] = &[
    "list",
    "connect",
    "add",
    "installed",
    "check",
    "disable",
    "enable",
    "remove",
    "help",
];

fn validate_add_spec(spec: &McpAddSpec) -> Result<()> {
    let id = &spec.id;
    let id_ok = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !id_ok {
        bail!(
            "{id:?} is not a usable MCP server id — use 1-64 characters of \
             lowercase letters, digits, '-' and '_', starting with a letter \
             or digit (it becomes part of every tool name: mcp__<id>__<tool>)"
        );
    }
    if MCP_RESERVED_IDS.contains(&id.as_str()) {
        bail!(
            "{id:?} is a `boc mcp` subcommand name — pick a different id so \
             later commands stay unambiguous"
        );
    }
    if get_entry(id).is_some() {
        bail!(
            "{id:?} is a one-click catalog entry — `boc mcp connect {id}` \
             installs it with its sign-in setup; `add` is for custom servers"
        );
    }
    match (&spec.command, &spec.url) {
        (Some(_), Some(_)) => {
            bail!("give either a stdio command (after --) or --url, not both")
        }
        (None, None) => {
            bail!("nothing to add: give a stdio command after -- or a remote --url")
        }
        _ => {}
    }
    if let Some(command) = &spec.command {
        if command.trim().is_empty() || command.chars().any(|c| c.is_control()) {
            bail!("the stdio command must be a non-empty program name or path");
        }
        if spec
            .args
            .iter()
            .any(|arg| arg.chars().any(|c| c.is_control()))
        {
            bail!("command args must not contain control characters");
        }
        if spec.oauth {
            bail!("--oauth only applies to a remote --url server, not a stdio command");
        }
        if spec.bearer_token.is_some() {
            bail!("a bearer token only applies to a remote --url server, not a stdio command");
        }
    }
    if let Some(url) = &spec.url {
        if !spec.args.is_empty() {
            bail!("command args only apply to a stdio command, not --url");
        }
        if !spec.env.is_empty() {
            bail!("--env only applies to a stdio command; a remote server takes --oauth or a bearer token");
        }
        if spec.oauth && spec.bearer_token.is_some() {
            bail!("give either --oauth or a bearer token, not both");
        }
        if let Some(problem) = crate::provider::endpoint_problem(url) {
            // Same checks the connect path enforces, reworded
            // from provider-speak; the raw URL is never echoed
            // (it may carry the credential being refused).
            bail!(
                "url is not safe to connect to ({}) — use https (http only \
                 for loopback) with no credentials or query string; put \
                 tokens in headers/OAuth, not the URL",
                problem
                    .split(" — ")
                    .next()
                    .unwrap_or("invalid endpoint")
                    .trim_end_matches(" for this provider")
                    .replace("base_url", "url")
            );
        }
    }
    let mut env_names: Vec<&str> = Vec::new();
    for (name, value) in &spec.env {
        let name_ok = !name.is_empty()
            && name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !name_ok {
            bail!("{name:?} is not a usable environment variable name");
        }
        if env_names.contains(&name.as_str()) {
            bail!("environment variable {name} was given twice");
        }
        env_names.push(name);
        if value.contains('\0') {
            bail!(
                "the value of {name} contains a NUL byte and cannot be passed to a child process"
            );
        }
    }
    if let Some(token) = &spec.bearer_token {
        if token.trim().is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
            bail!("the bearer token is empty or contains whitespace — check the environment variable it came from");
        }
    }
    Ok(())
}

/// Add one custom MCP server to `<config_dir>/mcp.json`. See
/// the section note above. Other entries and unknown keys are
/// preserved (temp file + rename, mode preserved; a newly
/// created file holding env/bearer secrets is chmod 0600 on
/// Unix). An id named in `config.json` is refused too — the
/// merged view would otherwise pair the new entry with a twin
/// the user may have forgotten.
pub fn add_custom(
    config_dir: impl AsRef<Path>,
    spec: &McpAddSpec,
    dry_run: bool,
) -> Result<McpAddEdit> {
    validate_add_spec(spec)?;
    let config_dir = config_dir.as_ref();
    let mcp_path = config_dir.join("mcp.json");
    let config_path = config_dir.join("config.json");
    let mcp_root = read_server_file(&mcp_path)?;
    let config_root = read_server_file(&config_path)?;
    // Both files must be readable before anything is written:
    // adding beside an unreadable twin could shadow it.
    let mut named_in: Vec<&str> = Vec::new();
    if let Some(root) = &mcp_root {
        if server_map(root, "mcpServers", &mcp_path)?.is_some_and(|map| map.contains_key(&spec.id))
        {
            named_in.push("mcp.json");
        }
    }
    if let Some(root) = &config_root {
        if server_map(root, "mcp", &config_path)?.is_some_and(|map| map.contains_key(&spec.id)) {
            named_in.push("config.json");
        }
    }
    if !named_in.is_empty() {
        bail!(
            "{:?} is already installed (named in {}) — `boc mcp check {}` \
             probes it, `boc mcp disable {}` stops it auto-connecting, and \
             `boc mcp remove {}` uninstalls it if you really mean to replace \
             it (its env/headers would go with it); nothing was changed",
            spec.id,
            named_in.join(" + "),
            spec.id,
            spec.id,
            spec.id
        );
    }

    let transport = if spec.url.is_some() {
        "streamable-http"
    } else {
        "stdio"
    };
    let secrets_written = !spec.env.is_empty() || spec.bearer_token.is_some();
    let edit = McpAddEdit {
        id: spec.id.clone(),
        dry_run,
        added: !dry_run,
        transport: transport.to_string(),
        command: spec.command.clone(),
        args_count: spec.args.len(),
        url: spec.url.as_deref().map(crate::config::redact_url),
        auth: spec.oauth.then(|| "oauth".to_string()),
        env_names: spec.env.iter().map(|(name, _)| name.clone()).collect(),
        has_bearer_token: spec.bearer_token.is_some(),
        secrets_written,
        enabled: spec.enabled,
        config_path: mcp_path.display().to_string(),
    };
    if dry_run {
        return Ok(edit);
    }

    let mut entry = json!({ "type": transport });
    if let Some(command) = &spec.command {
        entry["command"] = json!(command);
        if !spec.args.is_empty() {
            entry["args"] = json!(spec.args);
        }
        if !spec.env.is_empty() {
            let env: serde_json::Map<String, Value> = spec
                .env
                .iter()
                .map(|(name, value)| (name.clone(), json!(value)))
                .collect();
            entry["env"] = Value::Object(env);
        }
    }
    if let Some(url) = &spec.url {
        entry["url"] = json!(url.trim());
        if spec.oauth {
            entry["auth"] = json!("oauth");
        }
        if let Some(token) = &spec.bearer_token {
            entry["headers"] = json!({ "Authorization": format!("Bearer {}", token.trim()) });
        }
    }
    if !spec.enabled {
        entry["enabled"] = json!(false);
    }

    let _created_file = mcp_root.is_none() && !mcp_path.exists();
    let mut root = mcp_root.unwrap_or_else(|| json!({}));
    let servers = root
        .as_object_mut()
        .expect("read_server_file checked object")
        .entry("mcpServers")
        .or_insert_with(|| json!({}));
    // server_map above refused a non-object map; a missing or
    // null one becomes a fresh object here.
    if !servers.is_object() {
        *servers = json!({});
    }
    servers
        .as_object_mut()
        .expect("checked object")
        .insert(spec.id.clone(), entry);

    std::fs::create_dir_all(config_dir)
        .with_context(|| format!("creating config dir {}", config_dir.display()))?;
    let temp = prepare_json_write(&mcp_path, &root)?;
    if let Err(err) = std::fs::rename(&temp, &mcp_path) {
        let _ = std::fs::remove_file(&temp);
        return Err(err).with_context(|| format!("replacing {}", mcp_path.display()));
    }
    #[cfg(unix)]
    if _created_file && secrets_written {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&mcp_path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(edit)
}

// ---------------------------------------------------------------------------
// Minimal stdio JSON-RPC client
// ---------------------------------------------------------------------------

/// Encode one JSON-RPC message as a newline-terminated line.
pub fn encode_message(msg: &Value) -> String {
    let mut line = msg.to_string();
    line.push('\n');
    line
}

/// Client for a local (stdio) MCP server process.
///
/// Messages are newline-delimited JSON-RPC 2.0. A reader thread forwards
/// stdout lines over a channel so every request can time out instead of
/// blocking forever on a hung server. Server stderr is inherited, so
/// server logs stay visible and cannot deadlock a full pipe.
/// Cap on one newline-delimited MCP message from a stdio server.
pub const MAX_MCP_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// One server-initiated MCP notification (round 251),
/// cleaned before any caller sees it: the method is one
/// word of at most 128 chars, `uri` is extracted from
/// `params.uri` when it is a usable URI, and oversized
/// params are replaced by a truncation marker (a
/// notification is server-supplied untrusted data; it
/// must never flood a transcript or forge output).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpNotification {
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    #[serde(default)]
    pub params: Value,
}

/// Round 252: what a notification means to a desktop
/// subscription watch. Classification is by exact method
/// only — server-supplied params never widen it, and a
/// `resources/updated` note counts as *watched* only when
/// its cleaned `uri` is one this connection subscribed to
/// (see [`McpNotification::is_for_subscription`]); an
/// update for anything else is shown as other, never
/// claimed as the watched resource changing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpNotificationKind {
    ResourceUpdated,
    ToolsListChanged,
    ResourcesListChanged,
    PromptsListChanged,
    Other,
}

impl McpNotification {
    pub fn kind(&self) -> McpNotificationKind {
        match self.method.as_str() {
            "notifications/resources/updated" => McpNotificationKind::ResourceUpdated,
            "notifications/tools/list_changed" => McpNotificationKind::ToolsListChanged,
            "notifications/resources/list_changed" => McpNotificationKind::ResourcesListChanged,
            "notifications/prompts/list_changed" => McpNotificationKind::PromptsListChanged,
            _ => McpNotificationKind::Other,
        }
    }

    /// True only for a `resources/updated` note naming a
    /// URI in `subscribed` (exact match on the cleaned uri).
    pub fn is_for_subscription(&self, subscribed: &[String]) -> bool {
        self.kind() == McpNotificationKind::ResourceUpdated
            && self
                .uri
                .as_deref()
                .is_some_and(|uri| subscribed.iter().any(|s| s == uri))
    }
}

/// Round 252/254/256: the delivery shape a
/// subscription watch actually has, as one stable
/// label shared by CLI, desktop DTO and UI copy.
/// `stdio-idle` = the pipe delivers while idle;
/// `http-idle-stream` = the server accepted the
/// streamable-HTTP idle GET stream (round 254) and
/// it is open right now (a dropped stream reopens
/// with bounded backoff + `Last-Event-ID`, round
/// 256, but the label drops while reconnecting);
/// `http-reply-only` = no idle stream is open (the
/// server refused it, reconnects are exhausted or
/// in flight, or none was offered), so only
/// notifications piggybacking on a reply are seen.
/// Never label the last as a push channel, and
/// never keep the middle label after the stream
/// ends.
pub fn notification_delivery_label(can_deliver_idle: bool, http_idle_stream: bool) -> &'static str {
    if http_idle_stream {
        "http-idle-stream"
    } else if can_deliver_idle {
        "stdio-idle"
    } else {
        "http-reply-only"
    }
}

/// Round 252: desktop subscribe contract. The desktop
/// card only offers resources the connect-time snapshot
/// listed, and the shell must never probe an arbitrary
/// URI a caller hands it (same posture as round-250
/// completion): refuse by name — without echoing the
/// unlisted URI, which is caller-supplied — when the
/// server did not advertise `resources.subscribe` or the
/// URI was not listed. The CLI verb is the route for a
/// URI the user types themselves. Already-subscribed is
/// not an error here; the client dedupes the request.
pub fn validate_desktop_subscription(
    server_id: &str,
    supports_subscriptions: bool,
    listed_uris: &[String],
    uri: &str,
) -> Result<(), String> {
    if !supports_subscriptions {
        return Err(format!(
            "MCP server {server_id} does not advertise resource subscriptions"
        ));
    }
    if !listed_uris.iter().any(|listed| listed == uri) {
        return Err(format!(
            "MCP server {server_id} did not list that resource when it connected — \
             reconnect it to refresh, or watch a typed URI with boc mcp subscribe"
        ));
    }
    Ok(())
}

/// Round 253: desktop live MCP for installed servers
/// that are not catalog entries. Until now the desktop
/// could only connect a server from the built-in
/// catalog (`connect_mcp` refused every other id), so a
/// server the user added with `boc mcp add`, imported,
/// or named in a trusted OpenCode layer auto-connected
/// in CLI chat but was unreachable in the desktop —
/// no tools, prompts, resources or subscriptions there.
/// The shell now lists those servers as cards beside
/// the catalog and connects them through the same live
/// map every turn/prompt/resource path already reads.
///
/// This summary is the only shape that may cross to
/// the UI: id, transport, source, enabled/catalog
/// flags, the structural problem (if any), header
/// *names* and the configured timeout. The URL,
/// command, args, env and header values never leave
/// core — an arg or env value can be a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DesktopInstalledMcp {
    pub id: String,
    /// `stdio` | `streamable-http` | `sse` | as written.
    pub transport: String,
    /// Which file/layer named it (`InstalledSource::label`).
    pub source: String,
    pub also_trusted: bool,
    pub enabled: bool,
    pub catalog: bool,
    /// The entry declares OAuth sign-in (`auth: "oauth"`).
    pub auth_oauth: bool,
    /// Round 255: a configured Bearer header is
    /// present (presence only, never the value) —
    /// it wins over OAuth sign-in at connect, so
    /// the card must not claim "not signed in".
    pub has_bearer: bool,
    /// Why it cannot connect, if it cannot (no secrets).
    pub problem: Option<String>,
    /// Header names only, never values.
    pub header_names: Vec<String>,
    pub timeout_ms: Option<u64>,
    /// Round 260: per-purpose timeout overrides
    /// (counts only).
    pub timeouts: McpTimeoutOverrides,
    /// Round 261: `oauth: false` — header/API-key
    /// credential, never browser sign-in.
    pub oauth_disabled: bool,
    /// Round 261: a local `cwd` is configured
    /// (presence only; the path stays in core).
    pub has_cwd: bool,
    /// Round 261: configured `protocol` /
    /// `codemode` / `pool` as written.
    pub protocol: Option<String>,
    pub codemode: Option<bool>,
    pub pool: Option<bool>,
    /// Round 261: unapplied-field notes
    /// ([`InstalledMcpServer::notes`]).
    pub notes: Vec<String>,
}

impl DesktopInstalledMcp {
    pub fn from_installed(server: &InstalledMcpServer) -> Self {
        Self {
            id: server.id.clone(),
            transport: server.transport.clone(),
            source: server.source.label().to_string(),
            also_trusted: server.also_trusted,
            enabled: server.enabled,
            catalog: server.catalog,
            auth_oauth: server.auth.as_deref() == Some("oauth"),
            has_bearer: server.bearer_token().is_some(),
            problem: server.problem(),
            header_names: server.header_names(),
            timeout_ms: server.timeout_ms,
            timeouts: server.timeouts,
            oauth_disabled: server.oauth_disabled,
            has_cwd: server.cwd.is_some(),
            protocol: server.protocol.clone(),
            codemode: server.codemode,
            pool: server.pool,
            notes: server.notes(),
        }
    }
}

/// The installed servers the desktop must add as cards:
/// every non-catalog entry, in id order. Catalog
/// entries already have a card (their installed state
/// shows there); a policy-denied server never reaches
/// this list because `installed_servers_with_trusted`
/// already removed it, and project config can never
/// contribute an entry at all.
pub fn desktop_installed_cards(servers: &[InstalledMcpServer]) -> Vec<DesktopInstalledMcp> {
    let mut cards: Vec<DesktopInstalledMcp> = servers
        .iter()
        .filter(|server| !server.catalog)
        .map(DesktopInstalledMcp::from_installed)
        .collect();
    cards.sort_by(|a, b| a.id.cmp(&b.id));
    cards.dedup_by(|a, b| a.id == b.id);
    cards
}

/// How a desktop Connect click on an installed server
/// may proceed. `AlreadyConnected` is a report, not a
/// second spawn/contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopMcpConnectPlan {
    AlreadyConnected,
    Stdio,
    StreamableHttp,
}

/// Round 253: desktop installed-connect contract.
/// Refusals spawn/contact nothing and name the fix:
/// an `mcp.use` policy deny, a disabled entry (the
/// user's standing do-not-connect — a Connect click
/// must not silently override it; `boc mcp enable`
/// is the switch), or a structural problem (unsafe
/// URL, missing command, legacy SSE, reserved
/// header…). The caller resolves the id against the
/// installed set first — an id no installed entry
/// names is never connected, so the UI cannot hand
/// the shell an arbitrary command or URL to run.
pub fn validate_desktop_installed_connect(
    server: &InstalledMcpServer,
    policy_denied: bool,
    already_connected: bool,
) -> Result<DesktopMcpConnectPlan, String> {
    if already_connected {
        return Ok(DesktopMcpConnectPlan::AlreadyConnected);
    }
    if policy_denied {
        return Err(format!(
            "MCP server {} is denied by an mcp.use policy in config — \
             remove or lift that policy statement to connect it",
            server.id
        ));
    }
    if !server.enabled {
        return Err(format!(
            "MCP server {} is disabled — that is the standing \
             do-not-connect switch, so the desktop will not override it; \
             run boc mcp enable {} to let it connect again",
            server.id, server.id
        ));
    }
    if let Some(problem) = server.problem() {
        return Err(format!(
            "MCP server {} cannot connect: {problem}",
            server.id
        ));
    }
    match server.transport.as_str() {
        "stdio" => Ok(DesktopMcpConnectPlan::Stdio),
        "streamable-http" => Ok(DesktopMcpConnectPlan::StreamableHttp),
        // `problem()` above already refuses these; keep
        // the match total without inventing a transport.
        other => Err(format!(
            "MCP server {} cannot connect: unknown transport {other:?}",
            server.id
        )),
    }
}

/// Parse a JSON-RPC message as a notification. `None`
/// for responses and for server-initiated *requests*
/// (method + id — sampling/elicitation/roots, which
/// this client does not answer), and for a method that
/// is not one clean word.
pub fn parse_mcp_notification(message: &Value) -> Option<McpNotification> {
    if matches!(message.get("id"), Some(id) if !id.is_null()) {
        return None;
    }
    let method = message.get("method")?.as_str()?.trim();
    if method.is_empty()
        || method.chars().count() > 128
        || method.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|uri| {
            !uri.is_empty()
                && uri.chars().count() <= 2048
                && !uri.chars().any(|c| c.is_control() || c.is_whitespace())
        })
        .map(str::to_string);
    let params = if params.to_string().len() > 65_536 {
        json!({"truncated": true})
    } else {
        params
    };
    Some(McpNotification {
        method: method.to_string(),
        uri,
        params,
    })
}

/// Cap on queued server notifications per connection;
/// beyond it the oldest are dropped (and counted), so
/// a flooding server cannot grow memory without bound
/// while nobody is polling.
pub const MAX_QUEUED_NOTIFICATIONS: usize = 256;

pub struct McpStdioClient {
    child: Child,
    stdin: ChildStdin,
    /// `Err` carries a fatal framing problem (oversized line).
    lines: Receiver<Result<String, String>>,
    next_id: i64,
    /// Round 251: notifications seen while waiting for
    /// a response, kept for [`Self::poll_notifications`]
    /// instead of being discarded.
    notifications: Vec<McpNotification>,
    dropped_notifications: usize,
}

impl McpStdioClient {
    /// Spawn `command args…` (optionally in `cwd`) as an MCP server.
    pub fn spawn(command: &str, args: &[String], cwd: Option<&Path>) -> Result<Self> {
        Self::spawn_with_env(command, args, cwd, &[])
    }

    /// Like [`Self::spawn`], with extra environment variables for
    /// the child. F-10: the child environment is SCRUBBED
    /// (`env_clear`) to a minimal runtime allowlist plus the
    /// explicitly declared `env` pairs, so a local MCP server
    /// (often a third-party npm/PyPI package) does not inherit the
    /// user's provider API keys and cloud credentials. Values go to
    /// the child process only - never written to config or logs here.
    pub fn spawn_with_env(
        command: &str,
        args: &[String],
        cwd: Option<&Path>,
        env: &[(String, String)],
    ) -> Result<Self> {
        let mut cmd = Command::new(command);
        cmd.args(args)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        // Minimal non-secret runtime environment: enough for PATH lookup,
        // interpreters (npx/python/uvx), caches and certificates to work;
        // nothing credential-shaped is inherited implicitly.
        for key in [
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "WINDIR",
            "COMSPEC",
            "TEMP",
            "TMP",
            "TMPDIR",
            "HOME",
            "USERPROFILE",
            "HOMEDRIVE",
            "HOMEPATH",
            "APPDATA",
            "LOCALAPPDATA",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
            "LANG",
            "LC_ALL",
            "LC_CTYPE",
            "TZ",
            "XDG_CACHE_HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_RUNTIME_DIR",
            "SSL_CERT_FILE",
            "SSL_CERT_DIR",
            "NODE_EXTRA_CA_CERTS",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        for (key, value) in env {
            cmd.env(key, value);
        }
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        let mut child = cmd
            .spawn()
            .with_context(|| format!("spawning MCP server {command}"))?;
        let stdin = child.stdin.take().context("MCP server stdin unavailable")?;
        let stdout = child
            .stdout
            .take()
            .context("MCP server stdout unavailable")?;
        // Bounded channel: a flooding server gets backpressure from
        // its own pipe instead of queueing unbounded lines in RAM.
        let (tx, lines) = sync_channel::<Result<String, String>>(64);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut buf = Vec::new();
                // Read at most cap+1 bytes per line so a server that
                // never sends a newline cannot OOM us.
                let read = reader
                    .by_ref()
                    .take(MAX_MCP_MESSAGE_BYTES as u64 + 1)
                    .read_until(b'\n', &mut buf);
                match read {
                    Ok(0) => break, // EOF
                    Ok(_) => {
                        if buf.len() > MAX_MCP_MESSAGE_BYTES && !buf.ends_with(b"\n") {
                            let _ = tx.send(Err(format!(
                                "MCP server sent a message over {MAX_MCP_MESSAGE_BYTES} bytes"
                            )));
                            break;
                        }
                        let line = String::from_utf8_lossy(&buf).trim_end().to_string();
                        if tx.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            lines,
            next_id: 1,
            notifications: Vec::new(),
            dropped_notifications: 0,
        })
    }

    /// Spawn a catalog stdio entry.
    pub fn spawn_entry(entry: &CatalogEntry, cwd: Option<&Path>) -> Result<Self> {
        let command = entry
            .command
            .as_deref()
            .with_context(|| format!("catalog entry {} is not a stdio server", entry.id))?;
        Self::spawn(command, &entry.args, cwd)
    }

    fn send(&mut self, msg: &Value) -> Result<()> {
        self.stdin
            .write_all(encode_message(msg).as_bytes())
            .context("writing to MCP server stdin")?;
        self.stdin.flush().context("flushing MCP server stdin")?;
        Ok(())
    }

    fn record_notification(&mut self, message: &Value) {
        if let Some(notification) = parse_mcp_notification(message) {
            if self.notifications.len() >= MAX_QUEUED_NOTIFICATIONS {
                self.notifications.remove(0);
                self.dropped_notifications += 1;
            }
            self.notifications.push(notification);
        }
    }

    /// Notifications dropped because the queue was full.
    pub fn dropped_notifications(&self) -> usize {
        self.dropped_notifications
    }

    /// Take every queued notification without waiting.
    pub fn drain_notifications(&mut self) -> Vec<McpNotification> {
        std::mem::take(&mut self.notifications)
    }

    /// Wait up to `timeout` for server notifications
    /// (round 251): the stdio pipe is a real idle
    /// delivery channel — the reader thread forwards
    /// lines whether or not a request is in flight —
    /// so a `resources/subscribe` watch can honestly
    /// receive `notifications/resources/updated` here.
    /// Returns as soon as at least one notification is
    /// queued (plus any already behind it); an empty
    /// vec means the wait elapsed. Responses and
    /// non-JSON noise arriving idle are skipped, as in
    /// [`Self::request`].
    pub fn poll_notifications(&mut self, timeout: Duration) -> Result<Vec<McpNotification>> {
        let deadline = Instant::now() + timeout;
        loop {
            // Drain whatever the reader thread already has.
            loop {
                match self.lines.try_recv() {
                    Ok(Err(framing)) => bail!("{framing}"),
                    Ok(Ok(line)) => {
                        if let Ok(message) = serde_json::from_str::<Value>(line.trim()) {
                            self.record_notification(&message);
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        if self.notifications.is_empty() {
                            bail!("MCP server exited while waiting for notifications");
                        }
                        return Ok(self.drain_notifications());
                    }
                }
            }
            if !self.notifications.is_empty() {
                return Ok(self.drain_notifications());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(Vec::new());
            }
            match self.lines.recv_timeout(remaining) {
                Ok(Err(framing)) => bail!("{framing}"),
                Ok(Ok(line)) => {
                    if let Ok(message) = serde_json::from_str::<Value>(line.trim()) {
                        self.record_notification(&message);
                    }
                }
                Err(RecvTimeoutError::Timeout) => return Ok(Vec::new()),
                Err(RecvTimeoutError::Disconnected) => {
                    bail!("MCP server exited while waiting for notifications")
                }
            }
        }
    }

    /// Send a JSON-RPC notification (no response expected).
    pub fn notify(&mut self, method: &str, params: Value) -> Result<()> {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    /// Send a JSON-RPC request and wait for its response, skipping
    /// notifications and responses to other ids. Returns the `result`
    /// value; a JSON-RPC `error` becomes an `Err`.
    pub fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))?;

        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                bail!("MCP request {method} timed out after {timeout:?}");
            }
            match self.lines.recv_timeout(remaining) {
                Ok(Err(framing)) => bail!("{framing}"),
                Ok(Ok(line)) => {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    let msg: Value = match serde_json::from_str(line) {
                        Ok(v) => v,
                        // Non-JSON noise on stdout: skip, keep waiting.
                        Err(_) => continue,
                    };
                    if msg.get("id").and_then(Value::as_i64) != Some(id) {
                        // Round 251: keep notifications for
                        // poll_notifications instead of
                        // discarding them; stale responses
                        // and server requests are not kept.
                        self.record_notification(&msg);
                        continue;
                    }
                    if let Some(err) = msg.get("error") {
                        bail!("MCP {method} error: {err}");
                    }
                    return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
                }
                Err(RecvTimeoutError::Timeout) => {
                    bail!("MCP request {method} timed out after {timeout:?}")
                }
                Err(RecvTimeoutError::Disconnected) => {
                    bail!("MCP server exited while waiting for {method} response")
                }
            }
        }
    }

    /// MCP handshake: `initialize` + `notifications/initialized`.
    /// Returns the server's initialize result (capabilities, serverInfo).
    pub fn initialize(&mut self, timeout: Duration) -> Result<Value> {
        let result = self.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "better-opencode", "version": env!("CARGO_PKG_VERSION")},
            }),
            timeout,
        )?;
        self.notify("notifications/initialized", json!({}))?;
        Ok(result)
    }

    /// `tools/list` — the server's tool definitions.
    pub fn list_tools(&mut self, timeout: Duration) -> Result<Vec<Value>> {
        let result = self.request("tools/list", json!({}), timeout)?;
        Ok(result
            .get("tools")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    /// `tools/call` with the given arguments object.
    pub fn call_tool(&mut self, name: &str, arguments: Value, timeout: Duration) -> Result<Value> {
        self.request(
            "tools/call",
            json!({"name": name, "arguments": arguments}),
            timeout,
        )
    }

    /// Terminate the server process.
    pub fn shutdown(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for McpStdioClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-mcp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn catalog_has_expected_entries() {
        let entries = catalog();
        let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        for expected in [
            "google-drive",
            "github",
            "notion",
            "linear",
            "sentry",
            "filesystem",
            "git",
        ] {
            assert!(ids.contains(&expected), "missing {expected}: {ids:?}");
        }
        // Unique ids.
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());

        let drive = get_entry("google-drive").unwrap();
        assert_eq!(drive.transport, Transport::StreamableHttp);
        assert_eq!(
            drive.url.as_deref(),
            Some("https://drivemcp.googleapis.com/mcp/v1")
        );
        assert_eq!(drive.auth, AuthKind::OAuth);

        let github = get_entry("github").unwrap();
        assert_eq!(
            github.url.as_deref(),
            Some("https://api.githubcopilot.com/mcp/")
        );

        for id in ["notion", "linear", "sentry"] {
            let e = get_entry(id).unwrap();
            assert_eq!(e.transport, Transport::StreamableHttp, "{id}");
            assert_eq!(e.auth, AuthKind::OAuth, "{id}");
            assert!(e.url.as_deref().unwrap().starts_with("https://"), "{id}");
        }
        for id in ["filesystem", "git"] {
            let e = get_entry(id).unwrap();
            assert_eq!(e.transport, Transport::Stdio, "{id}");
            assert!(e.command.is_some(), "{id}");
            assert!(e.url.is_none(), "{id}");
        }
        assert!(get_entry("nope").is_none());
    }

    #[test]
    fn oauth_entries_expose_discovery_start() {
        for entry in catalog() {
            if entry.requires_oauth() {
                let resource = entry.oauth_resource_url().unwrap();
                assert!(resource.starts_with("https://"), "{}", entry.id);
                let discovery = entry.oauth_discovery_url().unwrap().unwrap();
                assert!(
                    discovery.contains("/.well-known/oauth-protected-resource"),
                    "{discovery}"
                );
            } else {
                assert!(entry.oauth_resource_url().is_none(), "{}", entry.id);
                assert!(
                    entry.oauth_discovery_url().unwrap().is_none(),
                    "{}",
                    entry.id
                );
            }
        }
        assert_eq!(
            get_entry("google-drive")
                .unwrap()
                .oauth_discovery_url()
                .unwrap()
                .as_deref(),
            Some("https://drivemcp.googleapis.com/.well-known/oauth-protected-resource/mcp/v1")
        );
    }

    #[test]
    fn connect_plan_mentions_oauth_sign_in() {
        let plan = connect_plan(&get_entry("google-drive").unwrap());
        let text = plan.join("\n");
        assert!(text.contains("drivemcp.googleapis.com"), "{text}");
        assert!(text.to_lowercase().contains("sign in"), "{text}");

        let plan = connect_plan(&get_entry("filesystem").unwrap());
        assert!(plan.join("\n").contains("server-filesystem"));
    }

    #[test]
    fn install_writes_mcp_json_without_secrets_and_merges() {
        let dir = temp_dir();
        // Pre-existing unrelated server must survive.
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{"mine":{"type":"stdio","command":"my-server"}}}"#,
        )
        .unwrap();

        let result = install(&get_entry("google-drive").unwrap(), &dir).unwrap();
        assert_eq!(result.entry_id, "google-drive");
        assert!(result.config_path.ends_with("mcp.json"));
        assert!(!result.instructions.is_empty());

        install(&get_entry("filesystem").unwrap(), &dir).unwrap();

        let text = std::fs::read_to_string(dir.join("mcp.json")).unwrap();
        let root: Value = serde_json::from_str(&text).unwrap();
        let servers = root["mcpServers"].as_object().unwrap();
        assert!(servers.contains_key("mine"), "existing entry preserved");
        assert_eq!(
            servers["google-drive"]["url"],
            "https://drivemcp.googleapis.com/mcp/v1"
        );
        assert_eq!(servers["google-drive"]["auth"], "oauth");
        assert_eq!(servers["filesystem"]["command"], "npx");
        // No secret-shaped fields anywhere.
        for forbidden in [
            "token",
            "apiKey",
            "api_key",
            "password",
            "secret",
            "Authorization",
        ] {
            assert!(
                !text.contains(forbidden),
                "mcp.json contains {forbidden}: {text}"
            );
        }

        let mut ids = installed_ids(&dir).unwrap();
        ids.sort();
        assert_eq!(ids, vec!["filesystem", "google-drive", "mine"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_refuses_to_clobber_invalid_json() {
        let dir = temp_dir();
        std::fs::write(dir.join("mcp.json"), "{not json").unwrap();
        assert!(install(&get_entry("github").unwrap(), &dir).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.join("mcp.json")).unwrap(),
            "{not json"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_mcp_notification_cleans_and_rejects_requests() {
        // Round 251.
        let note = parse_mcp_notification(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/resources/updated",
            "params": {"uri": "memo://one"},
        }))
        .unwrap();
        assert_eq!(note.method, "notifications/resources/updated");
        assert_eq!(note.uri.as_deref(), Some("memo://one"));
        // Responses and server-initiated requests are not
        // notifications; a dirty method is dropped, a
        // dirty uri is dropped but the note survives.
        assert!(parse_mcp_notification(&json!({"id": 1, "result": {}})).is_none());
        assert!(parse_mcp_notification(
            &json!({"id": 2, "method": "sampling/createMessage", "params": {}})
        )
        .is_none());
        assert!(
            parse_mcp_notification(&json!({"method": "bad method\nforged", "params": {}}))
                .is_none()
        );
        let note = parse_mcp_notification(&json!({
            "method": "notifications/resources/updated",
            "params": {"uri": "bad uri"},
        }))
        .unwrap();
        assert_eq!(note.uri, None);
        // Oversized params become a truncation marker.
        let note = parse_mcp_notification(&json!({
            "method": "notifications/message",
            "params": {"data": "x".repeat(70_000)},
        }))
        .unwrap();
        assert_eq!(note.params, json!({"truncated": true}));
    }

    #[test]
    fn notification_kind_and_subscription_match_are_exact() {
        // Round 252: classification by exact method; a
        // watched update only for a subscribed URI.
        let note = |method: &str, uri: Option<&str>| McpNotification {
            method: method.to_string(),
            uri: uri.map(str::to_string),
            params: Value::Null,
        };
        let subscribed = vec!["memo://one".to_string()];
        let updated = note("notifications/resources/updated", Some("memo://one"));
        assert_eq!(updated.kind(), McpNotificationKind::ResourceUpdated);
        assert!(updated.is_for_subscription(&subscribed));
        // Same method, other URI: not the watched resource.
        assert!(!note("notifications/resources/updated", Some("memo://two"))
            .is_for_subscription(&subscribed));
        // No uri / other methods never count as watched.
        assert!(!note("notifications/resources/updated", None).is_for_subscription(&subscribed));
        assert_eq!(
            note("notifications/tools/list_changed", None).kind(),
            McpNotificationKind::ToolsListChanged
        );
        assert_eq!(
            note("notifications/resources/list_changed", None).kind(),
            McpNotificationKind::ResourcesListChanged
        );
        assert_eq!(
            note("notifications/prompts/list_changed", None).kind(),
            McpNotificationKind::PromptsListChanged
        );
        let other = note("notifications/message", Some("memo://one"));
        assert_eq!(other.kind(), McpNotificationKind::Other);
        assert!(!other.is_for_subscription(&subscribed));
        // Near-miss methods do not classify.
        assert_eq!(
            note("notifications/resources/updated/extra", None).kind(),
            McpNotificationKind::Other
        );
        assert_eq!(notification_delivery_label(true, false), "stdio-idle");
        assert_eq!(notification_delivery_label(false, false), "http-reply-only");
        // Round 254: an open HTTP idle GET stream is its
        // own label, never dressed as the stdio pipe.
        assert_eq!(notification_delivery_label(true, true), "http-idle-stream");
    }

    #[test]
    fn desktop_subscription_is_snapshot_bound_and_never_echoes() {
        // Round 252: only listed resources, capability
        // required, unlisted URI never echoed back.
        let listed = vec!["memo://one".to_string(), "memo://two".to_string()];
        assert!(validate_desktop_subscription("filesystem", true, &listed, "memo://one").is_ok());
        let err =
            validate_desktop_subscription("filesystem", false, &listed, "memo://one").unwrap_err();
        assert!(err.contains("does not advertise"), "{err}");
        let secret = "memo://unlisted?token=do-not-echo";
        let err = validate_desktop_subscription("filesystem", true, &listed, secret).unwrap_err();
        assert!(err.contains("did not list that resource"), "{err}");
        assert!(!err.contains("do-not-echo"), "{err}");
        assert!(err.contains("boc mcp subscribe"), "{err}");
    }

    fn desktop_installed_fixture(id: &str, transport: &str) -> InstalledMcpServer {
        InstalledMcpServer {
            id: id.into(),
            transport: transport.into(),
            url: Some("https://mcp.example/secret-path".into()),
            command: Some("secret-command".into()),
            args: vec!["--token=arg-secret".into()],
            auth: None,
            oauth: None,
            enabled: true,
            source: InstalledSource::GlobalOpencode,
            also_trusted: true,
            catalog: false,
            env: vec![("API_KEY".into(), "env-secret".into())],
            headers: vec![("X-Team".into(), "header-secret".into())],
            timeout_ms: Some(5000),
            timeouts: McpTimeoutOverrides::default(),
            global_timeouts: McpTimeoutSettings::default(),
            cwd: None,
            oauth_disabled: false,
            protocol: None,
            codemode: None,
            pool: None,
            load_problem: None,
        }
    }

    #[test]
    fn desktop_installed_summary_never_carries_secrets() {
        // Round 253: the card shape crossing to the UI
        // names the server and its header names only —
        // url/command/args/env/header values stay in core.
        let server = desktop_installed_fixture("acme-notes", "stdio");
        let card = DesktopInstalledMcp::from_installed(&server);
        let text = serde_json::to_string(&card).unwrap();
        for secret in [
            "secret-path",
            "secret-command",
            "arg-secret",
            "env-secret",
            "header-secret",
        ] {
            assert!(!text.contains(secret), "{secret} leaked: {text}");
        }
        assert_eq!(card.header_names, vec!["X-Team".to_string()]);
        assert_eq!(card.source, "global (opencode)");
        assert!(card.also_trusted && card.enabled && !card.catalog);
        assert_eq!(card.problem, None);
    }

    #[test]
    fn mcp_auth_statuses_classify_presence_only() {
        // Round 358: OAuth-capable only where declared
        // and not `oauth: false`; lookup errors are
        // unknown, never absent; non-OAuth servers are
        // never looked up; an Authorization header is
        // named by presence, its value never carried.
        let mut oauth = desktop_installed_fixture("docs", "streamable-http");
        oauth.auth = Some("oauth".into());
        let mut off = desktop_installed_fixture("off", "streamable-http");
        off.auth = Some("oauth".into());
        off.oauth_disabled = true;
        off.headers = vec![("Authorization".into(), "Bearer header-secret".into())];
        let stdio = desktop_installed_fixture("local", "stdio");
        let servers = vec![oauth, off, stdio];
        let looked_up = std::cell::RefCell::new(Vec::new());
        let statuses = mcp_auth_statuses(&servers, &|id| {
            looked_up.borrow_mut().push(id.to_string());
            Ok(true)
        });
        assert_eq!(looked_up.into_inner(), vec!["docs".to_string()]);
        assert!(statuses[0].oauth_capable);
        assert_eq!(statuses[0].sign_in, McpSignIn::SignedIn);
        assert!(!statuses[1].oauth_capable && statuses[1].oauth_disabled);
        assert_eq!(statuses[1].sign_in, McpSignIn::NotApplicable);
        assert!(statuses[1].header_credential);
        assert_eq!(statuses[2].sign_in, McpSignIn::NotApplicable);
        let unknown = mcp_auth_statuses(&servers, &|_| Err(anyhow::anyhow!("keyring unavailable")));
        assert_eq!(unknown[0].sign_in, McpSignIn::Unknown);
        let absent = mcp_auth_statuses(&servers, &|_| Ok(false));
        assert_eq!(absent[0].sign_in, McpSignIn::NotSignedIn);
        let text = serde_json::to_string(&statuses).unwrap();
        for secret in ["header-secret", "env-secret", "secret-path", "arg-secret"] {
            assert!(!text.contains(secret), "{secret} leaked: {text}");
        }
        assert!(text.contains("\"sign_in\":\"signed_in\""));
    }

    #[test]
    fn mcp_debug_report_verdicts_and_presence_only() {
        // Round 360: offline debug verdicts — problem
        // beats disabled beats sign-in state; a header
        // credential is ready without OAuth; unknown
        // keyring is named, never absent; serialized
        // report carries names/counts only.
        let mut oauth = desktop_installed_fixture("docs", "streamable-http");
        oauth.auth = Some("oauth".into());
        oauth.url = Some("https://mcp.example/docs".into());
        let absent = mcp_debug_report(&oauth, &|_| Ok(false));
        assert_eq!(absent.verdict, "needs_sign_in");
        assert!(absent.next_steps[0].contains("desktop browser flow"));
        let unknown = mcp_debug_report(&oauth, &|_| Err(anyhow::anyhow!("no keyring")));
        assert_eq!(unknown.verdict, "sign_in_unknown");
        let signed = mcp_debug_report(&oauth, &|_| Ok(true));
        assert_eq!(signed.verdict, "ready_to_check");
        assert!(signed
            .next_steps
            .iter()
            .any(|s| s.contains("mcp check docs")));
        let text = serde_json::to_string(&signed).unwrap();
        for secret in [
            "query-secret",
            "env-secret",
            "header-secret",
            "arg-secret",
            "user:pw",
        ] {
            assert!(!text.contains(secret), "{secret} leaked: {text}");
        }
        assert!(text.contains("API_KEY"), "env names only: {text}");
        // A credential/query URL is itself a problem
        // entry, and its target is still redacted.
        oauth.url = Some("https://user:pw@mcp.example/docs?token=query-secret".into());
        let leaky = mcp_debug_report(&oauth, &|_| Ok(true));
        assert_eq!(leaky.verdict, "problem");
        let leaky = serde_json::to_string(&leaky).unwrap();
        assert!(leaky.contains("?[redacted]"), "url redacted: {leaky}");
        assert!(!leaky.contains("query-secret") && !leaky.contains("user:pw"));

        let mut keyed = desktop_installed_fixture("keyed", "streamable-http");
        keyed.oauth_disabled = true;
        keyed.headers = vec![("Authorization".into(), "Bearer <redacted>".into())];
        let keyed = mcp_debug_report(&keyed, &|_| panic!("non-OAuth never looked up"));
        assert_eq!(keyed.verdict, "ready_to_check");
        assert!(keyed.header_credential);
        assert!(keyed
            .next_steps
            .iter()
            .any(|s| s.contains("logout` does not")));
        assert!(!serde_json::to_string(&keyed)
            .unwrap()
            .contains("header-secret"));

        let mut broken = desktop_installed_fixture("broken", "streamable-http");
        broken.enabled = false;
        broken.url = None;
        broken.command = None;
        let broken = mcp_debug_report(&broken, &|_| Ok(false));
        assert_eq!(broken.verdict, "problem", "problem beats disabled");
        assert!(broken.problem.is_some());

        let mut off = desktop_installed_fixture("off", "stdio");
        off.enabled = false;
        let off = mcp_debug_report(&off, &|_| Ok(false));
        assert_eq!(off.verdict, "disabled");
        assert!(off.next_steps[0].contains("boc mcp enable off"));
    }

    #[test]
    fn v2_server_fields_disabled_oauth_false_cwd_protocol_codemode_pool() {
        // Round 261: OpenCode v2 per-server fields.
        // `disabled: true` was ignored (the server
        // connected), `oauth: false` was a load
        // problem, `cwd`/`protocol`/`codemode`/
        // `pool` vanished silently.
        let off = parse_installed_entry(
            "off",
            &serde_json::json!({
                "type": "remote",
                "url": "https://mcp.example/off",
                "disabled": true,
                "enabled": true,
                "oauth": false,
                "headers": {"Authorization": "Bearer header-token"},
                "protocol": "legacy",
                "codemode": false,
                "pool": true
            }),
        );
        assert!(!off.enabled, "either disable spelling sticks");
        assert!(off.oauth_disabled);
        assert_eq!(off.auth, None);
        assert_eq!(off.problem(), None);
        assert_eq!(off.bearer_token().as_deref(), Some("header-token"));
        assert!(off
            .notes()
            .iter()
            .any(|n| n.contains("pool:true is not applied")));
        assert_eq!(
            off.desktop_oauth_resource(None).unwrap(),
            None,
            "oauth:false never signs in"
        );
        let card = DesktopInstalledMcp::from_installed(&off);
        assert!(card.oauth_disabled && !card.enabled);
        assert_eq!(card.pool, Some(true));

        // Local cwd + codemode:true note; cwd
        // resolves relative to the workspace and
        // a missing directory refuses by name.
        let dir = temp_dir();
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let local = parse_installed_entry(
            "local",
            &serde_json::json!({
                "type": "local",
                "command": ["my-server"],
                "cwd": "sub",
                "environment": {"API_KEY": "env-secret"},
                "codemode": true,
                "protocol": "auto"
            }),
        );
        assert_eq!(local.cwd.as_deref(), Some("sub"));
        assert_eq!(local.env.len(), 1);
        assert_eq!(local.resolve_cwd(&dir).unwrap(), dir.join("sub"));
        assert!(local.notes().iter().any(|n| n.contains("codemode:true")));
        assert!(local.notes().iter().any(|n| n.contains("protocol:auto")));
        let missing = parse_installed_entry(
            "missing",
            &serde_json::json!({"type": "local", "command": ["x"], "cwd": "nope"}),
        );
        let err = missing.resolve_cwd(&dir).unwrap_err();
        assert!(err.contains("does not resolve"), "{err}");
        assert!(err.contains("nothing was spawned"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);

        // Required 2026-07-28 refuses instead of
        // silently speaking legacy; bad shapes are
        // load problems naming the key only.
        let future = parse_installed_entry(
            "future",
            &serde_json::json!({
                "type": "remote", "url": "https://mcp.example/f",
                "protocol": "2026-07-28"
            }),
        );
        assert!(
            future.problem().unwrap().contains("does not speak"),
            "{:?}",
            future.problem()
        );
        let bad = parse_installed_entry(
            "bad",
            &serde_json::json!({
                "type": "remote", "url": "https://mcp.example/b",
                "disabled": "yes", "protocol": "wat-secret",
                "codemode": "yes", "pool": 1, "oauth": true
            }),
        );
        assert!(!bad.enabled, "wrong-typed disabled never guesses on");
        let problem = bad.problem().unwrap();
        for key in ["disabled", "protocol", "codemode", "pool", "oauth"] {
            assert!(problem.contains(key), "{key}: {problem}");
        }
        assert!(!problem.contains("wat-secret"), "{problem}");

        // Overlay: silent overlay inherits base
        // fields; overlay oauth:false clears
        // sign-in; overlay OAuth re-enables it.
        let base = parse_installed_entry(
            "docs",
            &serde_json::json!({
                "type": "remote", "url": "https://mcp.example/docs",
                "oauth": {}, "cwd": "sub", "pool": true
            }),
        );
        let silent = parse_installed_entry(
            "docs",
            &serde_json::json!({"type": "remote", "url": "https://mcp.example/docs"}),
        );
        let merged = overlay_installed(&base, &silent);
        assert_eq!(merged.auth.as_deref(), Some("oauth"));
        assert_eq!(merged.cwd.as_deref(), Some("sub"));
        assert_eq!(merged.pool, Some(true));
        let no_oauth = parse_installed_entry(
            "docs",
            &serde_json::json!({
                "type": "remote", "url": "https://mcp.example/docs",
                "oauth": false
            }),
        );
        let merged = overlay_installed(&base, &no_oauth);
        assert!(merged.oauth_disabled);
        assert_eq!(merged.auth, None);
    }

    #[test]
    fn desktop_installed_cards_are_non_catalog_in_id_order() {
        // Round 253: catalog entries already have a
        // card; only installed custom/trusted servers
        // are added, sorted, with duplicates collapsed.
        let mut catalog = desktop_installed_fixture("github", "streamable-http");
        catalog.catalog = true;
        let cards = desktop_installed_cards(&[
            desktop_installed_fixture("zeta", "stdio"),
            catalog,
            desktop_installed_fixture("acme-notes", "streamable-http"),
            desktop_installed_fixture("zeta", "stdio"),
        ]);
        let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["acme-notes", "zeta"]);
    }

    #[test]
    fn desktop_installed_connect_refusals_name_the_fix() {
        // Round 253: policy deny, disabled and problem
        // entries refuse before any spawn/contact;
        // already-connected reports instead of respawning.
        let stdio = desktop_installed_fixture("acme-notes", "stdio");
        assert_eq!(
            validate_desktop_installed_connect(&stdio, false, false),
            Ok(DesktopMcpConnectPlan::Stdio)
        );
        assert_eq!(
            validate_desktop_installed_connect(&stdio, true, true),
            Ok(DesktopMcpConnectPlan::AlreadyConnected)
        );
        let err = validate_desktop_installed_connect(&stdio, true, false).unwrap_err();
        assert!(err.contains("mcp.use policy"), "{err}");

        let mut disabled = stdio.clone();
        disabled.enabled = false;
        let err = validate_desktop_installed_connect(&disabled, false, false).unwrap_err();
        assert!(err.contains("boc mcp enable acme-notes"), "{err}");

        let mut sse = desktop_installed_fixture("legacy", "sse");
        sse.url = Some("https://mcp.example/sse".into());
        let err = validate_desktop_installed_connect(&sse, false, false).unwrap_err();
        assert!(err.contains("legacy SSE"), "{err}");

        let http = desktop_installed_fixture("docs", "streamable-http");
        assert_eq!(
            validate_desktop_installed_connect(&http, false, false),
            Ok(DesktopMcpConnectPlan::StreamableHttp)
        );
        // An unsafe URL refuses through problem(), and
        // the refusal never echoes the URL.
        let mut unsafe_url = http.clone();
        unsafe_url.url = Some("http://mcp.example/?token=url-secret".into());
        let err = validate_desktop_installed_connect(&unsafe_url, false, false).unwrap_err();
        assert!(err.contains("not safe to connect"), "{err}");
        assert!(!err.contains("url-secret"), "{err}");
    }

    #[test]
    fn installed_oauth_registration_identifiers_only() {
        // Round 255: a custom/trusted entry's declared
        // OAuth registration is carried for desktop
        // sign-in — identifiers only, secret dropped,
        // wrong types are problems naming keys only.
        let server = parse_installed_entry(
            "docs",
            &serde_json::json!({
                "type": "remote", "url": "https://mcp.example/docs",
                "oauth": {"clientId": "cid-1", "clientSecret": "do-not-carry",
                          "scope": "read write",
                          "resource": "https://mcp.example/docs"}
            }),
        );
        assert_eq!(server.auth.as_deref(), Some("oauth"));
        assert_eq!(server.problem(), None);
        let registration = server.oauth.clone().unwrap();
        assert_eq!(registration.client_id.as_deref(), Some("cid-1"));
        assert_eq!(registration.scopes, vec!["read", "write"]);
        assert!(!format!("{server:?}").contains("do-not-carry"));
        assert!(!format!("{server:?}").contains("cid-1"));

        for (entry, needle) in [
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "oauth":{"clientId": 42}}),
                "oauth.client_id is not a string",
            ),
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "oauth":"yes-please"}),
                "oauth is not an object",
            ),
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "oauth":{"scopes":["read", 7]}}),
                "oauth.scopes contains a non-string",
            ),
        ] {
            let server = parse_installed_entry("docs", &entry);
            let problem = server.problem().unwrap();
            assert!(problem.contains(needle), "{problem}");
            assert!(!problem.contains("yes-please"), "{problem}");
        }
    }

    #[test]
    fn desktop_oauth_resource_decision_matrix() {
        // Round 255: sign-in only for a remote OAuth
        // entry without a configured Bearer header;
        // saved registration wins field-wise over the
        // declared one; unsafe declared values refuse
        // without being echoed.
        let mut server = desktop_installed_fixture("docs", "streamable-http");
        server.url = Some("https://mcp.example/docs".into());
        server.headers = Vec::new();
        assert_eq!(server.desktop_oauth_resource(None), Ok(None));

        server.auth = Some("oauth".into());
        server.oauth = Some(crate::config::McpOAuthConfig {
            client_id: Some("declared-cid".into()),
            issuer: None,
            resource: Some("https://mcp.example/resource".into()),
            scopes: vec!["read".into()],
            ..Default::default()
        });
        assert_eq!(
            server.desktop_oauth_resource(None),
            Ok(Some("https://mcp.example/resource".to_string()))
        );
        let saved = crate::config::McpOAuthConfig {
            client_id: Some("saved-cid".into()),
            issuer: Some("https://auth.example".into()),
            resource: None,
            scopes: Vec::new(),
            ..Default::default()
        };
        let effective = server.effective_oauth_registration(Some(&saved));
        assert_eq!(effective.client_id.as_deref(), Some("saved-cid"));
        assert_eq!(effective.scopes, vec!["read"]);
        assert_eq!(
            server.desktop_oauth_resource(Some(&saved)),
            Ok(Some("https://mcp.example/resource".to_string()))
        );

        // A configured Bearer header wins: no sign-in.
        server.headers = vec![("Authorization".into(), "Bearer tok".into())];
        assert_eq!(server.desktop_oauth_resource(None), Ok(None));
        server.headers = Vec::new();

        // OAuth on stdio refuses by name.
        let mut stdio = server.clone();
        stdio.transport = "stdio".into();
        let err = stdio.desktop_oauth_resource(None).unwrap_err();
        assert!(err.contains("only applies"), "{err}");

        // Unsafe declared resource / client_id refuse
        // without echoing the value.
        let mut bad = server.clone();
        bad.oauth.as_mut().unwrap().resource =
            Some("http://mcp.example/?token=resource-secret".into());
        let err = bad.desktop_oauth_resource(None).unwrap_err();
        assert!(err.contains("oauth resource is not"), "{err}");
        assert!(!err.contains("resource-secret"), "{err}");
        let mut bad = server.clone();
        bad.oauth.as_mut().unwrap().client_id = Some("two words-secret".into());
        let err = bad.desktop_oauth_resource(None).unwrap_err();
        assert!(err.contains("client_id is not"), "{err}");
        assert!(!err.contains("words-secret"), "{err}");
    }

    #[test]
    fn oauth_registration_merges_across_layers() {
        // Round 255: overlay wins where it sets a
        // field, base fills the rest (trusted declared
        // client under a user stub, and vice versa).
        let base = parse_installed_entry(
            "docs",
            &serde_json::json!({"type":"remote","url":"https://mcp.example/docs",
                "oauth":{"clientId":"trusted-cid","scope":"read"}}),
        );
        let stub = parse_installed_entry(
            "docs",
            &serde_json::json!({"type":"streamable-http","auth":"oauth",
                "oauth":{"resource":"https://mcp.example/docs"}}),
        );
        let merged = overlay_installed(&base, &stub);
        let registration = merged.oauth.unwrap();
        assert_eq!(registration.client_id.as_deref(), Some("trusted-cid"));
        assert_eq!(registration.scopes, vec!["read"]);
        assert_eq!(
            registration.resource.as_deref(),
            Some("https://mcp.example/docs")
        );
    }

    #[test]
    fn oauth_signin_fields_parse_problem_notes_merge() {
        // Round 262: v2 sign-in fields parse from
        // an entry, list by port/presence (never
        // the secret/path/URL), unusable shapes
        // are problems naming the field only, and
        // the secret pair merges as a unit.
        let server = parse_installed_entry(
            "company",
            &serde_json::json!({
                "type": "remote", "url": "https://mcp.example/mcp",
                "oauth": {"client_id": "cid-1",
                          "client_secret": "literal-secret-value",
                          "scope": "tools:read", "callback_port": 19876,
                          "redirect_uri": "http://127.0.0.1:19876/private-path",
                          "auth_server_metadata_url": "https://auth.example/meta.json"}
            }),
        );
        assert_eq!(server.problem(), None);
        let oauth = server.oauth.clone().unwrap();
        assert_eq!(oauth.callback_port, Some(19876));
        assert!(oauth.has_client_secret());
        assert!(!format!("{server:?}").contains("literal-secret-value"));
        let notes = server.notes().join(" ");
        assert!(notes.contains("callback_port 19876"), "{notes}");
        assert!(notes.contains("redirect_uri configured"), "{notes}");
        assert!(
            notes.contains("auth_server_metadata_url configured"),
            "{notes}"
        );
        assert!(notes.contains("client_secret configured"), "{notes}");
        assert!(!notes.contains("literal-secret-value"), "{notes}");
        assert!(!notes.contains("private-path"), "{notes}");
        assert!(!notes.contains("auth.example"), "{notes}");
        // Desktop decision accepts it.
        assert_eq!(
            server.desktop_oauth_resource(None),
            Ok(Some("https://mcp.example/mcp".to_string()))
        );

        for (entry, needle) in [
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "oauth":{"client_id":"cid","callback_port":70000}}),
                "callback_port is not a port",
            ),
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "oauth":{"client_id":"cid","callback_port":"19876-secret"}}),
                "callback_port is not a port",
            ),
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "oauth":{"client_id":"cid",
                             "redirect_uri":"http://mcp.example:19876/cb?token=<redacted>"}}),
                "redirect_uri is not a usable loopback",
            ),
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "oauth":{"client_id":"cid",
                             "auth_server_metadata_url":"http://auth.example/meta?token=<redacted>"}}),
                "auth_server_metadata_url is not safe",
            ),
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "oauth":{"client_secret":"orphan-secret-value"}}),
                "without a client_id",
            ),
        ] {
            let server = parse_installed_entry("company", &entry);
            let problem = server.problem().unwrap();
            assert!(problem.contains(needle), "{problem}");
            assert!(!problem.contains("orphan-secret-value"), "{problem}");
            assert!(!problem.contains("uri-secret"), "{problem}");
            assert!(!problem.contains("meta-secret"), "{problem}");
            assert!(!problem.contains("19876-secret"), "{problem}");
        }

        // Merge: overlay secret spelling replaces
        // the base pair as a unit; a silent overlay
        // keeps the base fields.
        let base = parse_installed_entry(
            "company",
            &serde_json::json!({"type":"remote","url":"https://mcp.example",
                "oauth":{"client_id":"cid","client_secret_env":"BASE_SECRET",
                         "callback_port":19876}}),
        );
        let overlay = parse_installed_entry(
            "company",
            &serde_json::json!({"type":"streamable-http","auth":"oauth",
                "oauth":{"client_secret":"overlay-secret-value"}}),
        );
        let merged = overlay_installed(&base, &overlay).oauth.unwrap();
        assert_eq!(merged.client_secret_env, None);
        assert_eq!(
            merged.client_secret.as_deref(),
            Some("overlay-secret-value")
        );
        assert_eq!(merged.callback_port, Some(19876));
        assert_eq!(merged.client_id.as_deref(), Some("cid"));
    }

    #[test]
    fn encode_message_is_newline_delimited() {
        let line = encode_message(&json!({"jsonrpc":"2.0","id":1,"method":"ping"}));
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
        let parsed: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(parsed["method"], "ping");
    }

    /// Fake MCP server: answers initialize / tools/list / tools/call,
    /// emits a notification before each response to exercise skipping.
    #[cfg(unix)]
    fn fake_server_script(dir: &Path) -> PathBuf {
        let path = dir.join("fake_mcp.py");
        std::fs::write(
            &path,
            r#"
import json, sys
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    if "id" not in msg:
        continue  # notification
    method = msg.get("method")
    print(json.dumps({"jsonrpc": "2.0", "method": "notifications/progress",
                      "params": {"progress": 1}}), flush=True)
    if method == "initialize":
        result = {"protocolVersion": "2024-11-05",
                  "serverInfo": {"name": "fake", "version": "0.1"},
                  "capabilities": {"tools": {}}}
    elif method == "tools/list":
        result = {"tools": [{"name": "echo", "description": "echo back",
                             "inputSchema": {"type": "object"}}]}
    elif method == "tools/call":
        result = {"content": [{"type": "text",
                               "text": json.dumps(msg["params"]["arguments"])}]}
    elif method == "boom":
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"],
                          "error": {"code": -32601, "message": "no such method"}}),
              flush=True)
        continue
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}),
          flush=True)
"#,
        )
        .unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn stdio_client_initialize_list_and_call() {
        let dir = temp_dir();
        let script = fake_server_script(&dir);
        let mut client = McpStdioClient::spawn(
            "python3",
            &[script.to_string_lossy().into_owned()],
            Some(&dir),
        )
        .unwrap();
        let timeout = Duration::from_secs(10);

        let init = client.initialize(timeout).unwrap();
        assert_eq!(init["serverInfo"]["name"], "fake");

        let tools = client.list_tools(timeout).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "echo");

        let out = client
            .call_tool("echo", json!({"text": "hello"}), timeout)
            .unwrap();
        assert!(out["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("hello"));

        let err = client.request("boom", json!({}), timeout).unwrap_err();
        assert!(err.to_string().contains("no such method"), "{err}");

        client.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn stdio_client_times_out_on_silent_server() {
        let mut client = McpStdioClient::spawn("sleep", &["30".to_string()], None).unwrap();
        let started = Instant::now();
        let err = client
            .request("initialize", json!({}), Duration::from_millis(300))
            .unwrap_err();
        assert!(err.to_string().contains("timed out"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(5));
        client.shutdown();
    }

    #[test]
    fn installed_servers_with_trusted_overlays_user_and_disable_sticks() {
        // Round 226: a trusted-layer server installs
        // with its source; a user OAuth stub overlays
        // it without losing the endpoint; a trusted
        // disable sticks under a user entry.
        let dir = temp_dir();
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{"docs":{"type":"streamable-http","auth":"oauth"}}}"#,
        )
        .unwrap();
        let trusted = vec![
            InstalledMcpServer {
                id: "docs".into(),
                transport: "streamable-http".into(),
                url: Some("https://mcp.example/docs".into()),
                command: None,
                args: vec![],
                auth: None,
                oauth: None,
                enabled: true,
                source: InstalledSource::GlobalOpencode,
                also_trusted: true,
                catalog: false,
                env: vec![],
                headers: vec![("X-Team".into(), "blue".into())],
                timeout_ms: Some(5000),
                timeouts: McpTimeoutOverrides::default(),
                global_timeouts: McpTimeoutSettings::default(),
                cwd: None,
                oauth_disabled: false,
                protocol: None,
                codemode: None,
                pool: None,
                load_problem: None,
            },
            InstalledMcpServer {
                id: "off".into(),
                transport: "stdio".into(),
                url: None,
                command: Some("off-server".into()),
                args: vec![],
                auth: None,
                oauth: None,
                enabled: false,
                source: InstalledSource::CustomConfig,
                also_trusted: true,
                catalog: false,
                env: vec![],
                headers: vec![],
                timeout_ms: None,
                timeouts: McpTimeoutOverrides::default(),
                global_timeouts: McpTimeoutSettings::default(),
                cwd: None,
                oauth_disabled: false,
                protocol: None,
                codemode: None,
                pool: None,
                load_problem: None,
            },
        ];
        let mut config = crate::config::AppConfig::default();
        config.mcp.insert(
            "off".into(),
            crate::config::McpServerConfig {
                transport: Some("stdio".into()),
                command: Some("off-server".into()),
                enabled: true,
                ..Default::default()
            },
        );
        let servers = installed_servers_with_trusted(&dir, &config, &trusted).unwrap();
        let docs = servers.iter().find(|s| s.id == "docs").unwrap();
        assert_eq!(docs.url.as_deref(), Some("https://mcp.example/docs"));
        assert_eq!(docs.auth.as_deref(), Some("oauth"));
        assert_eq!(docs.source, InstalledSource::McpJson);
        assert!(docs.also_trusted);
        assert_eq!(docs.headers.len(), 1);
        let off = servers.iter().find(|s| s.id == "off").unwrap();
        assert!(!off.enabled, "trusted disable sticks");
        assert!(off.also_trusted);
    }

    #[test]
    fn installed_servers_merge_both_files_mcp_json_wins() {
        let dir = temp_dir();
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{
                "github":{"type":"streamable-http","url":"https://api.githubcopilot.com/mcp/","auth":"oauth"},
                "mine":{"command":["my-server","--flag"],"environment":{"API_KEY":"env-secret-xyz"}},
                "off":{"type":"stdio","command":"x","enabled":false}
            }}"#,
        )
        .unwrap();
        let mut config = crate::config::AppConfig::default();
        // The OAuth-registration stub shape set_mcp_oauth writes:
        // no URL, must not shadow the mcp.json entry.
        config.set_mcp_oauth("github", Default::default());
        // Imported (config-only) server, disabled there.
        config.mcp.insert(
            "imported".into(),
            crate::config::McpServerConfig {
                transport: Some("remote".into()),
                url: Some("https://example.com/mcp".into()),
                enabled: false,
                ..Default::default()
            },
        );
        // Disabled in config.json, enabled in mcp.json: stays off.
        config.mcp.insert(
            "off".into(),
            crate::config::McpServerConfig {
                transport: Some("stdio".into()),
                command: Some("x".into()),
                enabled: true,
                ..Default::default()
            },
        );

        let servers = installed_servers(&dir, &config).unwrap();
        let ids: Vec<&str> = servers.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["github", "imported", "mine", "off"]);

        let github = &servers[0];
        assert_eq!(github.source, InstalledSource::Both);
        assert_eq!(
            github.url.as_deref(),
            Some("https://api.githubcopilot.com/mcp/")
        );
        assert_eq!(github.auth.as_deref(), Some("oauth"));
        assert!(github.catalog);
        assert!(github.enabled);
        assert_eq!(github.problem(), None);

        let imported = &servers[1];
        assert_eq!(imported.source, InstalledSource::ConfigJson);
        assert_eq!(imported.transport, "streamable-http");
        assert!(!imported.enabled);
        assert_eq!(imported.problem(), None);

        let mine = &servers[2];
        assert_eq!(mine.source, InstalledSource::McpJson);
        assert_eq!(mine.transport, "stdio");
        assert_eq!(mine.command.as_deref(), Some("my-server"));
        assert_eq!(mine.args, vec!["--flag"]);
        assert_eq!(
            mine.env,
            vec![("API_KEY".to_string(), "env-secret-xyz".to_string())]
        );
        // Debug must never carry the secret (or arg values).
        let debug = format!("{mine:?}");
        assert!(!debug.contains("env-secret-xyz"), "{debug}");
        assert!(!debug.contains("--flag"), "{debug}");
        assert!(debug.contains("env_count: 1"), "{debug}");

        assert!(!servers[3].enabled, "disable in either file sticks");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn installed_servers_name_problems_and_refuse_broken_files() {
        let dir = temp_dir();
        let config = crate::config::AppConfig::default();
        // Missing file: no installs, nothing created.
        assert!(installed_servers(&dir, &config).unwrap().is_empty());
        assert!(!dir.join("mcp.json").exists());

        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{
                "cleartext":{"type":"streamable-http","url":"http://example.com/mcp?token=query-secret"},
                "legacy":{"type":"sse","url":"https://example.com/sse"},
                "nocmd":{"type":"stdio"},
                "weird":{"type":"carrier-pigeon"},
                "badtype":{"type":"stdio","command":42},
                "headery":{"type":"streamable-http","url":"https://example.com/mcp",
                            "headers":{"Authorization":"Bearer header-secret","X-Team":"blue"}},
                "bearery":{"type":"streamable-http","url":"https://example.com/mcp",
                            "headers":{"authorization":"Bearer header-secret"}}
            }}"#,
        )
        .unwrap();
        let servers = installed_servers(&dir, &config).unwrap();
        let problem = |id: &str| {
            servers
                .iter()
                .find(|s| s.id == id)
                .unwrap()
                .problem()
                .unwrap_or_default()
        };
        assert!(
            problem("cleartext").contains("not safe"),
            "{}",
            problem("cleartext")
        );
        assert!(!problem("cleartext").contains("query-secret"));
        assert!(problem("legacy").contains("SSE"), "{}", problem("legacy"));
        assert!(
            problem("nocmd").contains("no command"),
            "{}",
            problem("nocmd")
        );
        assert!(
            problem("weird").contains("carrier-pigeon"),
            "{}",
            problem("weird")
        );
        assert!(
            problem("badtype").contains("command"),
            "{}",
            problem("badtype")
        );
        // Round 227: extra headers are sent, so
        // headery is connectable now.
        assert_eq!(problem("headery"), "");
        let bearery = servers.iter().find(|s| s.id == "bearery").unwrap();
        assert_eq!(bearery.problem(), None);
        assert_eq!(bearery.bearer_token().as_deref(), Some("header-secret"));
        assert!(!format!("{bearery:?}").contains("header-secret"));

        // Broken file: error naming the file, value not echoed.
        std::fs::write(
            dir.join("mcp.json"),
            "{\"mcpServers\": {\"x\": \"unterminated-secret}",
        )
        .unwrap();
        let err = installed_servers(&dir, &config).unwrap_err().to_string();
        assert!(err.contains("mcp.json"), "{err}");
        assert!(!err.contains("unterminated-secret"), "{err}");
        std::fs::write(dir.join("mcp.json"), "[1,2]").unwrap();
        assert!(installed_servers(&dir, &config).is_err());
        std::fs::write(dir.join("mcp.json"), r#"{"mcpServers":[1]}"#).unwrap();
        assert!(installed_servers(&dir, &config).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_installed_enabled_flips_both_files_and_preserves_secrets() {
        let dir = temp_dir();
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{
                "mine":{"type":"stdio","command":"my-server","env":{"API_KEY":"env-secret-xyz"},"custom":1},
                "other":{"type":"stdio","command":"other"}
            },"unknownTop":true}"#,
        )
        .unwrap();
        // config.json twin (OAuth stub shape) + a literal key
        // elsewhere in the file: both must survive untouched.
        std::fs::write(
            dir.join("config.json"),
            r#"{"providers":[{"id":"p","api_key":"literal-secret"}],
                "mcp":{"mine":{"type":"remote","auth":"oauth",
                               "oauth":{"client_id":"cid"}}}}"#,
        )
        .unwrap();

        // Dry run reports both files, writes nothing.
        let before_mcp = std::fs::read_to_string(dir.join("mcp.json")).unwrap();
        let before_cfg = std::fs::read_to_string(dir.join("config.json")).unwrap();
        let edit = set_installed_enabled(&dir, "mine", false, true).unwrap();
        assert!(edit.changed && edit.dry_run && edit.previous_enabled);
        assert_eq!(edit.source, InstalledSource::Both);
        assert!(edit.files.iter().all(|f| f.present && f.written));
        assert_eq!(
            std::fs::read_to_string(dir.join("mcp.json")).unwrap(),
            before_mcp
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("config.json")).unwrap(),
            before_cfg
        );
        // The report itself carries no secret values.
        let report = serde_json::to_string(&edit).unwrap();
        assert!(!report.contains("env-secret-xyz"), "{report}");
        assert!(!report.contains("literal-secret"), "{report}");

        // Real disable: false in BOTH files, everything else kept.
        let edit = set_installed_enabled(&dir, "mine", false, false).unwrap();
        assert!(edit.changed && !edit.enabled);
        let mcp: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("mcp.json")).unwrap()).unwrap();
        assert_eq!(mcp["mcpServers"]["mine"]["enabled"], false);
        assert_eq!(
            mcp["mcpServers"]["mine"]["env"]["API_KEY"],
            "env-secret-xyz"
        );
        assert_eq!(mcp["mcpServers"]["mine"]["custom"], 1);
        assert_eq!(mcp["unknownTop"], true);
        assert!(mcp["mcpServers"]["other"].get("enabled").is_none());
        let cfg: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(cfg["mcp"]["mine"]["enabled"], false);
        assert_eq!(cfg["mcp"]["mine"]["oauth"]["client_id"], "cid");
        assert_eq!(cfg["providers"][0]["api_key"], "literal-secret");
        let servers = installed_servers(&dir, &crate::config::AppConfig::default()).unwrap();
        assert!(!servers.iter().find(|s| s.id == "mine").unwrap().enabled);

        // Disabling again is a no-op: nothing rewritten.
        let settled = std::fs::read_to_string(dir.join("mcp.json")).unwrap();
        let edit = set_installed_enabled(&dir, "mine", false, false).unwrap();
        assert!(!edit.changed && !edit.previous_enabled);
        assert!(edit.files.iter().all(|f| !f.written));
        assert_eq!(
            std::fs::read_to_string(dir.join("mcp.json")).unwrap(),
            settled
        );

        // Enable clears the key from both files (absent = on).
        let edit = set_installed_enabled(&dir, "mine", true, false).unwrap();
        assert!(edit.changed && edit.enabled && !edit.previous_enabled);
        let mcp: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("mcp.json")).unwrap()).unwrap();
        assert!(mcp["mcpServers"]["mine"].get("enabled").is_none());
        let cfg: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert!(cfg["mcp"]["mine"].get("enabled").is_none());
        // Enabling again: no-op, explicit state untouched.
        let edit = set_installed_enabled(&dir, "mine", true, false).unwrap();
        assert!(!edit.changed && edit.previous_enabled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_installed_enabled_refuses_unknown_and_broken_without_writing() {
        let dir = temp_dir();
        // Nothing installed: refused, nothing created.
        let err = set_installed_enabled(&dir, "github", false, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("not installed"), "{err}");
        assert!(!dir.join("mcp.json").exists() && !dir.join("config.json").exists());

        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{"mine":{"command":"x"},"bad":{"command":"y","enabled":"false"}}}"#,
        )
        .unwrap();
        // Unknown id names the installed ones (names only).
        let err = set_installed_enabled(&dir, "nope", false, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("installed: bad, mine"), "{err}");
        // Wrong-typed enabled: refused, not guessed past.
        let before = std::fs::read_to_string(dir.join("mcp.json")).unwrap();
        let err = set_installed_enabled(&dir, "bad", true, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("not true/false"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join("mcp.json")).unwrap(),
            before
        );
        // A broken config.json blocks the edit even when the
        // server lives only in mcp.json — and mcp.json is
        // byte-identical afterwards (validate before writing).
        std::fs::write(
            dir.join("config.json"),
            "{\"mcp\": {\"x\": \"unterminated-secret}",
        )
        .unwrap();
        let err = set_installed_enabled(&dir, "mine", false, false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("config.json"), "{err}");
        assert!(!err.contains("unterminated-secret"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join("mcp.json")).unwrap(),
            before
        );
        // Enabling a broken entry reports the problem instead
        // of implying it will connect.
        std::fs::remove_file(dir.join("config.json")).unwrap();
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{"legacy":{"type":"sse","url":"https://example.com/sse","enabled":false}}}"#,
        )
        .unwrap();
        let edit = set_installed_enabled(&dir, "legacy", true, false).unwrap();
        assert!(edit.changed);
        assert!(edit.problem.as_deref().unwrap_or_default().contains("SSE"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_installed_deletes_both_files_and_preserves_the_rest() {
        let dir = temp_dir();
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{
                "mine":{"type":"stdio","command":"my-server","args":["--key","arg-secret"],
                        "env":{"API_KEY":"env-secret-xyz"},"enabled":false},
                "other":{"type":"stdio","command":"other"}
            },"unknownTop":true}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"providers":[{"id":"p","api_key":"literal-secret"}],
                "mcp":{"mine":{"type":"remote","auth":"oauth",
                               "headers":{"Authorization":"Bearer header-secret"},
                               "oauth":{"client_id":"cid"}},
                       "kept":{"type":"stdio","command":"kept"}}}"#,
        )
        .unwrap();

        // Dry run: both files named, counts only, bytes unchanged.
        let before_mcp = std::fs::read_to_string(dir.join("mcp.json")).unwrap();
        let before_cfg = std::fs::read_to_string(dir.join("config.json")).unwrap();
        let edit = remove_installed(&dir, "mine", true).unwrap();
        assert!(edit.dry_run && !edit.removed && !edit.catalog);
        assert_eq!(edit.source, InstalledSource::Both);
        assert!(!edit.previous_enabled, "disabled in mcp.json");
        assert_eq!(edit.files[0].env_count, 1);
        assert_eq!(edit.files[0].args_count, 2);
        assert_eq!(edit.files[1].headers_count, 1);
        assert!(edit.files[1].has_oauth_registration);
        assert!(edit.files.iter().all(|f| f.present && f.written));
        assert_eq!(
            std::fs::read_to_string(dir.join("mcp.json")).unwrap(),
            before_mcp
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("config.json")).unwrap(),
            before_cfg
        );
        let report = serde_json::to_string(&edit).unwrap();
        for secret in [
            "env-secret-xyz",
            "header-secret",
            "arg-secret",
            "literal-secret",
        ] {
            assert!(!report.contains(secret), "{report}");
        }

        // Real remove: gone from both, everything else kept.
        let edit = remove_installed(&dir, "mine", false).unwrap();
        assert!(edit.removed && !edit.dry_run);
        let mcp: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("mcp.json")).unwrap()).unwrap();
        assert!(mcp["mcpServers"].get("mine").is_none());
        assert_eq!(mcp["mcpServers"]["other"]["command"], "other");
        assert_eq!(mcp["unknownTop"], true);
        let cfg: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert!(cfg["mcp"].get("mine").is_none());
        assert_eq!(cfg["mcp"]["kept"]["command"], "kept");
        assert_eq!(cfg["providers"][0]["api_key"], "literal-secret");
        let servers = installed_servers(&dir, &crate::config::AppConfig::default()).unwrap();
        assert!(servers.iter().all(|s| s.id != "mine"));

        // Removing again is refused, naming what is installed.
        let err = remove_installed(&dir, "mine", false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("not installed"), "{err}");
        assert!(err.contains("installed: kept, other"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_installed_removes_broken_entries_but_refuses_broken_files() {
        let dir = temp_dir();
        // Nothing installed: refused, nothing created.
        let err = remove_installed(&dir, "github", false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("not installed"), "{err}");
        assert!(!dir.join("mcp.json").exists() && !dir.join("config.json").exists());

        // A wrong-typed entry is still removable (that is when
        // uninstall is needed most), catalog flag set for github.
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{"github":"oops","bad":{"command":"y","enabled":"false"}}}"#,
        )
        .unwrap();
        let edit = remove_installed(&dir, "github", false).unwrap();
        assert!(edit.removed && edit.catalog && edit.previous_enabled);
        let edit = remove_installed(&dir, "bad", false).unwrap();
        assert!(edit.removed && !edit.catalog);

        // A wrong-typed config.json entry does not block its own
        // removal, but a broken other section does — and then
        // nothing is written.
        std::fs::write(
            dir.join("config.json"),
            r#"{"mcp":{"mine":{"args":"not-a-list"}}}"#,
        )
        .unwrap();
        let edit = remove_installed(&dir, "mine", false).unwrap();
        assert!(edit.removed);
        std::fs::write(
            dir.join("config.json"),
            r#"{"providers":"broken","mcp":{"mine":{"type":"stdio","command":"x"}}}"#,
        )
        .unwrap();
        let before = std::fs::read_to_string(dir.join("config.json")).unwrap();
        let err = remove_installed(&dir, "mine", false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("config.json"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join("config.json")).unwrap(),
            before
        );

        // An unparseable mcp.json blocks removal from config.json
        // too (validate both before writing either).
        std::fs::write(
            dir.join("config.json"),
            r#"{"mcp":{"mine":{"type":"stdio","command":"x"}}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("mcp.json"),
            "{\"mcpServers\": {\"x\": \"unterminated-secret}",
        )
        .unwrap();
        let before_cfg = std::fs::read_to_string(dir.join("config.json")).unwrap();
        let err = remove_installed(&dir, "mine", false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("mcp.json"), "{err}");
        assert!(!err.contains("unterminated-secret"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join("config.json")).unwrap(),
            before_cfg
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn stdio_spec(id: &str) -> McpAddSpec {
        McpAddSpec {
            id: id.to_string(),
            command: Some("my-server".to_string()),
            args: vec!["--root".to_string(), ".".to_string()],
            url: None,
            oauth: false,
            env: Vec::new(),
            bearer_token: None,
            enabled: true,
        }
    }

    #[test]
    fn add_custom_writes_stdio_and_remote_without_showing_secrets() {
        let dir = temp_dir();
        // Existing entry + unknown key survive; dry run first.
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{"other":{"type":"stdio","command":"other"}},"unknownTop":true}"#,
        )
        .unwrap();
        let before = std::fs::read_to_string(dir.join("mcp.json")).unwrap();
        let mut spec = stdio_spec("mine");
        spec.env = vec![("API_KEY".to_string(), "env-secret-xyz".to_string())];
        let edit = add_custom(&dir, &spec, true).unwrap();
        assert!(edit.dry_run && !edit.added && edit.enabled);
        assert_eq!(edit.transport, "stdio");
        assert_eq!(edit.args_count, 2);
        assert_eq!(edit.env_names, ["API_KEY"]);
        assert!(edit.secrets_written && !edit.has_bearer_token);
        assert_eq!(
            std::fs::read_to_string(dir.join("mcp.json")).unwrap(),
            before
        );
        let report = serde_json::to_string(&edit).unwrap();
        assert!(!report.contains("env-secret-xyz"), "{report}");
        assert!(!format!("{spec:?}").contains("env-secret-xyz"));

        let edit = add_custom(&dir, &spec, false).unwrap();
        assert!(edit.added && !edit.dry_run);
        let root: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("mcp.json")).unwrap()).unwrap();
        assert_eq!(root["mcpServers"]["mine"]["command"], "my-server");
        assert_eq!(root["mcpServers"]["mine"]["args"][0], "--root");
        assert_eq!(
            root["mcpServers"]["mine"]["env"]["API_KEY"],
            "env-secret-xyz"
        );
        assert_eq!(root["mcpServers"]["other"]["command"], "other");
        assert_eq!(root["unknownTop"], true);
        // The merged view sees a connectable custom server.
        let servers = installed_servers(&dir, &crate::config::AppConfig::default()).unwrap();
        let mine = servers.iter().find(|s| s.id == "mine").unwrap();
        assert!(!mine.catalog && mine.enabled && mine.problem().is_none());

        // Remote + OAuth, added disabled: auth recorded, no token.
        let remote = McpAddSpec {
            id: "work-remote".to_string(),
            command: None,
            args: Vec::new(),
            url: Some("https://mcp.example.com/mcp".to_string()),
            oauth: true,
            env: Vec::new(),
            bearer_token: None,
            enabled: false,
        };
        let edit = add_custom(&dir, &remote, false).unwrap();
        assert_eq!(edit.transport, "streamable-http");
        assert_eq!(edit.auth.as_deref(), Some("oauth"));
        assert!(!edit.enabled && !edit.secrets_written);
        let root: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("mcp.json")).unwrap()).unwrap();
        assert_eq!(root["mcpServers"]["work-remote"]["enabled"], false);
        assert!(root["mcpServers"]["work-remote"].get("headers").is_none());

        // Remote + bearer: header written, token in neither
        // report nor Debug.
        let bearer = McpAddSpec {
            bearer_token: Some("bearer-secret-xyz".to_string()),
            oauth: false,
            enabled: true,
            id: "token-remote".to_string(),
            ..remote.clone()
        };
        let edit = add_custom(&dir, &bearer, false).unwrap();
        assert!(edit.has_bearer_token && edit.secrets_written);
        assert!(!serde_json::to_string(&edit)
            .unwrap()
            .contains("bearer-secret-xyz"));
        assert!(!format!("{bearer:?}").contains("bearer-secret-xyz"));
        let servers = installed_servers(&dir, &crate::config::AppConfig::default()).unwrap();
        let token = servers.iter().find(|s| s.id == "token-remote").unwrap();
        assert_eq!(token.bearer_token().as_deref(), Some("bearer-secret-xyz"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_custom_refuses_catalog_installed_unsafe_and_broken() {
        let dir = temp_dir();
        // Catalog id, reserved id, unusable id: refused, and a
        // dry run / refusal creates nothing at all.
        for (id, needle) in [
            ("github", "catalog entry"),
            ("check", "subcommand name"),
            ("Bad Id", "not a usable"),
            ("-mine", "not a usable"),
            ("", "not a usable"),
        ] {
            let err = add_custom(&dir, &stdio_spec(id), false)
                .unwrap_err()
                .to_string();
            assert!(err.contains(needle), "{id:?} -> {err}");
        }
        assert!(!dir.join("mcp.json").exists());
        let edit = add_custom(&dir, &stdio_spec("mine"), true).unwrap();
        assert!(!edit.added);
        assert!(!dir.join("mcp.json").exists(), "dry run created a file");

        // Shape refusals: both/neither transport, misplaced
        // auth/env, unsafe URLs (credential never echoed).
        let mut both = stdio_spec("mine");
        both.url = Some("https://mcp.example.com/mcp".to_string());
        assert!(add_custom(&dir, &both, false)
            .unwrap_err()
            .to_string()
            .contains("not both"));
        let mut neither = stdio_spec("mine");
        neither.command = None;
        neither.args = Vec::new();
        assert!(add_custom(&dir, &neither, false)
            .unwrap_err()
            .to_string()
            .contains("nothing to add"));
        for url in [
            "http://mcp.example.com/mcp",
            "https://user:p4ss@mcp.example.com/mcp",
            "https://mcp.example.com/mcp?key=QUERYSECRET",
        ] {
            let spec = McpAddSpec {
                id: "mine".to_string(),
                command: None,
                args: Vec::new(),
                url: Some(url.to_string()),
                oauth: false,
                env: Vec::new(),
                bearer_token: None,
                enabled: true,
            };
            let err = add_custom(&dir, &spec, false).unwrap_err().to_string();
            assert!(err.contains("not safe to connect to"), "{url} -> {err}");
            assert!(
                !err.contains("p4ss") && !err.contains("QUERYSECRET"),
                "{err}"
            );
        }
        let mut oauth_stdio = stdio_spec("mine");
        oauth_stdio.oauth = true;
        assert!(add_custom(&dir, &oauth_stdio, false)
            .unwrap_err()
            .to_string()
            .contains("--oauth only applies"));
        assert!(!dir.join("mcp.json").exists(), "a refusal wrote a file");

        // Already installed in either file: refused by name,
        // bytes unchanged (no silent overwrite of secrets).
        std::fs::write(
            dir.join("config.json"),
            r#"{"mcp":{"twin":{"type":"stdio","command":"twin","env":{"K":"v"}}}}"#,
        )
        .unwrap();
        let err = add_custom(&dir, &stdio_spec("twin"), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("already installed"), "{err}");
        assert!(err.contains("config.json"), "{err}");
        assert!(!dir.join("mcp.json").exists());

        // A broken mcp.json blocks the add; nothing overwritten.
        std::fs::write(
            dir.join("mcp.json"),
            "{\"mcpServers\": {\"x\": \"unterminated-secret}",
        )
        .unwrap();
        let err = add_custom(&dir, &stdio_spec("mine"), false)
            .unwrap_err()
            .to_string();
        assert!(err.contains("mcp.json"), "{err}");
        assert!(!err.contains("unterminated-secret"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reinstall_preserves_a_disable() {
        let dir = temp_dir();
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{"github":{"type":"streamable-http","url":"https://old.example/mcp","enabled":false}}}"#,
        )
        .unwrap();
        let result = install(&get_entry("github").unwrap(), &dir).unwrap();
        assert!(result.preserved_disabled);
        let root: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("mcp.json")).unwrap()).unwrap();
        // Transport refreshed from the catalog, disable kept.
        assert_ne!(
            root["mcpServers"]["github"]["url"],
            "https://old.example/mcp"
        );
        assert_eq!(root["mcpServers"]["github"]["enabled"], false);
        // A fresh install is not disabled.
        let result = install(&get_entry("filesystem").unwrap(), &dir).unwrap();
        assert!(!result.preserved_disabled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_timeout_and_headers_parse_problem_and_overlay() {
        // Round 227: extra headers are connectable,
        // reserved/non-Bearer refuse by name, timeout
        // parses and bounds, overlay inherits.
        let ok = parse_installed_entry(
            "docs",
            &serde_json::json!({
                "type": "remote", "url": "https://mcp.example/docs",
                "headers": {"Authorization": "Bearer <redacted>", "X-Team": "blue"},
                "timeout": 5000
            }),
        );
        assert_eq!(ok.problem(), None);
        assert_eq!(ok.timeout_ms, Some(5000));
        assert_eq!(ok.extra_headers(), vec![("X-Team".into(), "blue".into())]);
        assert_eq!(
            ok.effective_timeout(std::time::Duration::from_secs(120)),
            std::time::Duration::from_millis(5000)
        );
        assert!(!format!("{ok:?}").contains("blue"));
        assert!(!format!("{ok:?}").contains("tok-secret"));

        for (entry, needle) in [
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "headers":{"Host":"evil.example"}}),
                "reserved",
            ),
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example",
                    "headers":{"Authorization":"Basic abc"}}),
                "not a Bearer",
            ),
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example","timeout":50}),
                "outside",
            ),
            (
                serde_json::json!({"type":"remote","url":"https://mcp.example","timeout":"5s"}),
                "whole number",
            ),
        ] {
            let server = parse_installed_entry("docs", &entry);
            let problem = server.problem().unwrap();
            assert!(problem.contains(needle), "{problem}");
            assert!(!problem.contains("evil.example"), "{problem}");
        }

        // User stub overlays trusted timeout/headers.
        let stub = parse_installed_entry(
            "docs",
            &serde_json::json!({"type":"streamable-http","auth":"oauth"}),
        );
        let merged = overlay_installed(&ok, &stub);
        assert_eq!(merged.timeout_ms, Some(5000));
        assert_eq!(merged.header_names().len(), 2);
    }

    #[test]
    fn mcp_global_and_per_purpose_timeouts_parse_and_resolve() {
        // Round 260: v1 experimental.mcp_timeout =
        // catalog+execution; v2 mcp.timeout object
        // overlays per field; per-server object
        // overrides global, scalar wins all;
        // method picks the purpose; bad fields
        // warn/problem by name, never echoed.
        let root = serde_json::json!({
            "experimental": {"mcp_timeout": 9000},
            "mcp": {"timeout": {"startup": 45000, "catalog": 30000,
                                "bogus": 1, "execution": 99999999}}
        });
        let mut warnings = Vec::new();
        let settings = parse_mcp_timeouts_root(
            root.as_object().unwrap(),
            "global (opencode)",
            &mut warnings,
        );
        assert_eq!(settings.startup_ms, Some(45000));
        assert_eq!(settings.catalog_ms, Some(30000));
        assert_eq!(settings.execution_ms, Some(9000));
        assert_eq!(
            settings.execution_source.as_deref(),
            Some("global (opencode)")
        );
        let joined = warnings.join(" ");
        assert!(
            joined.contains("mcp.timeout.bogus is not applied"),
            "{joined}"
        );
        assert!(
            joined.contains("mcp.timeout.execution is not an integer"),
            "{joined}"
        );
        let mut server = parse_installed_entry(
            "docs",
            &serde_json::json!({
                "type": "remote", "url": "https://mcp.example/docs",
                "timeout": {"execution": 5000}
            }),
        );
        assert_eq!(server.problem(), None);
        server.global_timeouts = settings;
        let resolved = server.effective_timeouts(Duration::from_secs(120));
        assert_eq!(resolved.startup, Duration::from_millis(45000));
        assert_eq!(resolved.catalog, Duration::from_millis(30000));
        assert_eq!(resolved.execution, Duration::from_millis(5000));
        assert_eq!(resolved.for_method("initialize"), resolved.startup);
        assert_eq!(resolved.for_method("tools/list"), resolved.catalog);
        assert_eq!(resolved.for_method("completion/complete"), resolved.catalog);
        assert_eq!(resolved.for_method("tools/call"), resolved.execution);
        assert_eq!(resolved.for_method("resources/read"), resolved.execution);
        server.timeout_ms = Some(7000);
        assert_eq!(
            server.effective_timeouts(Duration::from_secs(120)),
            McpTimeouts::uniform(Duration::from_millis(7000))
        );
        let bad = parse_installed_entry(
            "bad",
            &serde_json::json!({
                "type": "remote", "url": "https://mcp.example/bad",
                "timeout": {"catalog": "sekrit"}
            }),
        );
        let problem = bad.problem().unwrap();
        assert!(problem.contains("timeout.catalog"), "{problem}");
        assert!(!problem.contains("sekrit"), "{problem}");
    }

    #[test]
    fn stdio_mcp_child_env_is_scrubbed_but_declared_env_survives() {
        // F-10: a local MCP server must not inherit ambient API keys. This
        // test fails on the pre-fix code, where the child inherited the full
        // parent environment.
        std::env::set_var("BOC_AUDIT_AMBIENT_SECRET", "leak-me");
        let script = r#"
let d = "";
process.stdin.on("data", (c) => {
  d += c;
  const line = d.split("\n")[0];
  if (!line) return;
  const m = JSON.parse(line);
  process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id: m.id, result: {
    ambient: process.env.BOC_AUDIT_AMBIENT_SECRET ?? null,
    declared: process.env.BOC_AUDIT_DECLARED ?? null,
    path: Boolean(process.env.PATH),
  }}) + "\n");
});
"#;
        let mut client = McpStdioClient::spawn_with_env(
            "node",
            &["-e".to_string(), script.to_string()],
            None,
            &[(
                "BOC_AUDIT_DECLARED".to_string(),
                "declared-value".to_string(),
            )],
        )
        .expect("spawn node probe (Node.js is part of the test environment)");
        let result = client
            .request("probe", json!({}), Duration::from_secs(10))
            .expect("probe response");
        std::env::remove_var("BOC_AUDIT_AMBIENT_SECRET");
        assert_eq!(
            result["ambient"],
            Value::Null,
            "ambient secret leaked: {result}"
        );
        assert_eq!(result["declared"], "declared-value");
        assert_eq!(result["path"], true, "PATH must survive for interpreters");
    }
}
