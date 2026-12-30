//! MCP OAuth 2.1 authorization-code + PKCE (S256) browser-flow helpers.
//!
//! Implements the client side of the MCP authorization spec:
//! - Protected Resource Metadata discovery (RFC 9728), including the
//!   `resource_metadata` parameter of a `WWW-Authenticate` challenge.
//! - Authorization Server Metadata discovery (RFC 8414, with the
//!   OpenID Connect discovery document as fallback).
//! - Dynamic Client Registration (RFC 7591) as a **public client**
//!   (`token_endpoint_auth_method: "none"`). There are no hardcoded
//!   client secrets anywhere: if a server nevertheless issues a
//!   `client_secret` during registration, the caller must persist it
//!   in the OS keyring (see [`crate::keyring_store`]) and pass it back
//!   in explicitly — it is never written to config files.
//! - PKCE S256 (RFC 7636), `state` CSRF protection, the RFC 8707
//!   `resource` indicator MCP requires, and a loopback redirect
//!   listener (`http://127.0.0.1:<ephemeral>/callback` by
//!   default; round 262 honours OpenCode's `callback_port` /
//!   pre-registered loopback `redirect_uri`, and an
//!   `auth_server_metadata_url` that skips protected-resource
//!   discovery).
//! - Authorization-code exchange and refresh-token grants.
//!
//! Opening the system browser is the shell's job (Tauri/CLI): call
//! [`PendingAuthorization::begin`], open `authorization_url`, then
//! [`PendingAuthorization::complete`]. Tokens returned here belong in
//! the OS keyring, never in `config.json`/`mcp.json` or logs — the
//! token types redact themselves in `Debug`.

use std::fmt;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

// ---------------------------------------------------------------------------
// Small utilities
// ---------------------------------------------------------------------------

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Round 373: `n` bytes from the OS CSPRNG as lowercase hex —
/// the `boc serve` auth token (32 bytes). Same CSPRNG source
/// as PKCE below; exposed so the CLI needs no second random
/// path (and no weaker fallback on any platform).
pub fn random_hex(n: usize) -> Result<String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).map_err(|e| anyhow::anyhow!("OS CSPRNG unavailable: {e}"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// `n` bytes from the OS CSPRNG, base64url-encoded without padding.
fn random_base64url(n: usize) -> Result<String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).map_err(|e| anyhow::anyhow!("OS CSPRNG unavailable: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

/// True for `localhost`, `127.0.0.0/8` and `::1` hosts.
fn is_loopback_host(host: Option<&str>) -> bool {
    match host {
        Some("localhost") | Some("::1") | Some("[::1]") => true,
        Some(h) => h
            .parse::<std::net::Ipv4Addr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false),
        None => false,
    }
}

/// OAuth endpoints must be HTTPS; plain HTTP is accepted only on
/// loopback (local dev servers and tests), per RFC 8252 §7.3 / MCP.
fn validate_endpoint(raw: &str, what: &str) -> Result<Url> {
    let url = Url::parse(raw).with_context(|| format!("{what} is not a valid URL: {raw}"))?;
    match url.scheme() {
        "https" => Ok(url),
        "http" if is_loopback_host(url.host_str()) => Ok(url),
        other => {
            bail!("{what} must use https (http only on loopback), got scheme {other:?}: {raw}")
        }
    }
}

/// Round 262: why a configured
/// `auth_server_metadata_url` is unusable, if it
/// is. The URL is fetched directly and its
/// document's endpoints are then trusted for
/// sign-in, so it gets the endpoint rule (https,
/// http only on loopback) plus no embedded
/// credentials/query/fragment (a query could
/// carry a token that would echo into errors).
/// The value itself is never echoed.
pub fn auth_server_metadata_url_problem(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.chars().count() > 2048 || raw.chars().any(|c| c.is_control()) {
        return Some(
            "oauth auth_server_metadata_url is not a usable URL (non-empty, \
             at most 2048 characters)"
                .to_string(),
        );
    }
    let Ok(url) = Url::parse(raw) else {
        return Some("oauth auth_server_metadata_url is not a valid URL".to_string());
    };
    let scheme_ok =
        url.scheme() == "https" || (url.scheme() == "http" && is_loopback_host(url.host_str()));
    if !scheme_ok
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.host_str().is_none()
    {
        return Some(
            "oauth auth_server_metadata_url is not safe to fetch — use https \
             (http only for loopback) with no credentials, query string or \
             fragment"
                .to_string(),
        );
    }
    None
}

/// Round 262: the effective loopback callback a
/// sign-in will bind and send as `redirect_uri`,
/// from OpenCode's `callback_port` /
/// `redirect_uri` (either, both, or neither).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OauthCallback {
    /// Port the listener binds (0 = ephemeral).
    pub port: u16,
    /// Host to bind: `127.0.0.1` or `::1`
    /// (`localhost` binds IPv4 loopback; the
    /// browser resolves the name to it).
    pub bind_host: &'static str,
    /// Path the listener serves.
    pub path: String,
    /// Exact `redirect_uri` sent to the
    /// authorization server; `None` when the port
    /// is ephemeral and only known after binding.
    pub redirect_uri: Option<String>,
}

/// Round 262: resolve + validate the callback
/// configuration. Rules, values never echoed:
/// `callback_port` is 1–65535 (0 is not a port a
/// pre-registered client can name);
/// `redirect_uri` must be plain http on a
/// loopback host with no credentials, query or
/// fragment and a non-root path the listener can
/// serve; when both name a port they must agree;
/// a portless `redirect_uri` takes
/// `callback_port` (inserted into the URI sent,
/// so the browser actually reaches the
/// listener) and refuses without one — binding
/// port 80 or guessing an ephemeral port would
/// silently break a pre-registered redirect.
pub fn resolve_oauth_callback(
    callback_port: Option<u16>,
    redirect_uri: Option<&str>,
) -> std::result::Result<OauthCallback, String> {
    if callback_port == Some(0) {
        return Err("oauth callback_port must be from 1 through 65535".to_string());
    }
    let Some(raw) = redirect_uri.map(str::trim).filter(|uri| !uri.is_empty()) else {
        return Ok(OauthCallback {
            port: callback_port.unwrap_or(0),
            bind_host: "127.0.0.1",
            path: CALLBACK_PATH.to_string(),
            redirect_uri: callback_port
                .map(|port| format!("http://127.0.0.1:{port}{CALLBACK_PATH}")),
        });
    };
    let invalid = || {
        "oauth redirect_uri is not a usable loopback redirect — use \
         http://127.0.0.1:<port>/<path> (or localhost / [::1]) with no \
         credentials, query string or fragment"
            .to_string()
    };
    if raw.chars().count() > 2048 || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(invalid());
    }
    let url = Url::parse(raw).map_err(|_| invalid())?;
    if url.scheme() != "http"
        || !is_loopback_host(url.host_str())
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    let path = url.path().to_string();
    if path.len() < 2 || !path.starts_with('/') {
        return Err("oauth redirect_uri path must name the callback path (for \
             example /callback), not just /"
            .to_string());
    }
    let port = match (url.port(), callback_port) {
        (Some(uri_port), Some(configured)) if uri_port != configured => {
            return Err("oauth callback_port and the redirect_uri port disagree — \
                 set one of them, or make them the same port"
                .to_string());
        }
        (Some(uri_port), _) => uri_port,
        (None, Some(configured)) => configured,
        (None, None) => {
            return Err("oauth redirect_uri names no port — add its port to the \
                 redirect_uri or set callback_port, so the sign-in \
                 listener can bind where the browser will return"
                .to_string());
        }
    };
    if port == 0 {
        return Err("oauth callback_port must be from 1 through 65535".to_string());
    }
    let host = url.host_str().unwrap_or("127.0.0.1");
    let bind_host = if host == "::1" || host == "[::1]" {
        "::1"
    } else {
        "127.0.0.1"
    };
    let authority = if bind_host == "::1" {
        format!("[::1]:{port}")
    } else {
        format!("{host}:{port}")
    };
    Ok(OauthCallback {
        port,
        bind_host,
        path: path.clone(),
        redirect_uri: Some(format!("http://{authority}{path}")),
    })
}

/// Round 262: problem-only view of
/// [`resolve_oauth_callback`] for config/listing
/// validation (no binding, nothing contacted).
pub fn oauth_callback_problem(
    callback_port: Option<u16>,
    redirect_uri: Option<&str>,
) -> Option<String> {
    resolve_oauth_callback(callback_port, redirect_uri).err()
}

fn normalize_issuer(s: &str) -> String {
    s.trim_end_matches('/').to_string()
}

// ---------------------------------------------------------------------------
// Discovery metadata (RFC 9728 / RFC 8414)
// ---------------------------------------------------------------------------

/// RFC 9728 Protected Resource Metadata, as served by an MCP server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProtectedResourceMetadata {
    /// Canonical resource identifier (the MCP server URL).
    pub resource: String,
    /// Issuer identifiers of authorization servers for this resource.
    #[serde(default)]
    pub authorization_servers: Vec<String>,
    #[serde(default)]
    pub scopes_supported: Vec<String>,
    #[serde(default)]
    pub bearer_methods_supported: Vec<String>,
}

impl ProtectedResourceMetadata {
    pub fn parse(json: &str) -> Result<Self> {
        let meta: Self =
            serde_json::from_str(json).context("parsing protected resource metadata")?;
        meta.validate()?;
        Ok(meta)
    }

    pub fn validate(&self) -> Result<()> {
        validate_endpoint(&self.resource, "protected resource identifier")?;
        if self.authorization_servers.is_empty() {
            bail!("protected resource metadata lists no authorization_servers");
        }
        for issuer in &self.authorization_servers {
            validate_endpoint(issuer, "authorization server issuer")?;
        }
        Ok(())
    }

    /// First listed authorization server issuer (the one to use).
    pub fn authorization_server(&self) -> &str {
        &self.authorization_servers[0]
    }
}

/// RFC 8414 Authorization Server Metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuthorizationServerMetadata {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    /// RFC 7591 dynamic client registration endpoint, if offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration_endpoint: Option<String>,
    #[serde(default)]
    pub scopes_supported: Vec<String>,
    #[serde(default)]
    pub response_types_supported: Vec<String>,
    #[serde(default)]
    pub grant_types_supported: Vec<String>,
    #[serde(default)]
    pub code_challenge_methods_supported: Vec<String>,
    #[serde(default)]
    pub token_endpoint_auth_methods_supported: Vec<String>,
}

impl AuthorizationServerMetadata {
    pub fn parse(json: &str) -> Result<Self> {
        let meta: Self =
            serde_json::from_str(json).context("parsing authorization server metadata")?;
        meta.validate(None)?;
        Ok(meta)
    }

    /// Validate endpoints and MCP requirements. When `expected_issuer`
    /// is given it must match the document's `issuer` (RFC 8414 §3.3).
    pub fn validate(&self, expected_issuer: Option<&str>) -> Result<()> {
        validate_endpoint(&self.issuer, "issuer")?;
        if let Some(expected) = expected_issuer {
            if normalize_issuer(expected) != normalize_issuer(&self.issuer) {
                bail!(
                    "authorization server metadata issuer {:?} does not match expected {:?}",
                    self.issuer,
                    expected
                );
            }
        }
        validate_endpoint(&self.authorization_endpoint, "authorization_endpoint")?;
        validate_endpoint(&self.token_endpoint, "token_endpoint")?;
        if let Some(reg) = &self.registration_endpoint {
            validate_endpoint(reg, "registration_endpoint")?;
        }
        // MCP requires PKCE S256; refuse servers that do not offer it.
        if !self
            .code_challenge_methods_supported
            .iter()
            .any(|m| m == "S256")
        {
            bail!(
                "authorization server does not advertise PKCE S256 \
                 (code_challenge_methods_supported={:?}); refusing to continue",
                self.code_challenge_methods_supported
            );
        }
        if !self.response_types_supported.is_empty()
            && !self.response_types_supported.iter().any(|t| t == "code")
        {
            bail!(
                "authorization server does not support response_type=code ({:?})",
                self.response_types_supported
            );
        }
        Ok(())
    }

    pub fn supports_refresh(&self) -> bool {
        self.grant_types_supported.is_empty()
            || self
                .grant_types_supported
                .iter()
                .any(|g| g == "refresh_token")
    }
}

/// RFC 9728 §3.1 metadata URL for a resource: the well-known segment is
/// inserted between host and path, e.g.
/// `https://example.com/mcp/v1` →
/// `https://example.com/.well-known/oauth-protected-resource/mcp/v1`.
pub fn protected_resource_metadata_url(resource_url: &str) -> Result<String> {
    let url = validate_endpoint(resource_url, "resource URL")?;
    let path = url.path().trim_end_matches('/');
    Ok(format!(
        "{}://{}/.well-known/oauth-protected-resource{}",
        url.scheme(),
        url.authority(),
        path
    ))
}

/// Candidate metadata URLs for an issuer, in MCP-spec order:
/// RFC 8414 path insertion, OIDC path insertion, OIDC path appending.
pub fn authorization_server_metadata_urls(issuer: &str) -> Result<Vec<String>> {
    let url = validate_endpoint(issuer, "issuer")?;
    let origin = format!("{}://{}", url.scheme(), url.authority());
    let path = url.path().trim_end_matches('/');
    let mut urls = vec![
        format!("{origin}/.well-known/oauth-authorization-server{path}"),
        format!("{origin}/.well-known/openid-configuration{path}"),
    ];
    if !path.is_empty() {
        urls.push(format!("{origin}{path}/.well-known/openid-configuration"));
    }
    urls.dedup();
    Ok(urls)
}

/// Extract `resource_metadata="…"` from a `WWW-Authenticate` challenge
/// (RFC 9728 §5.1), e.g. `Bearer resource_metadata="https://…"`.
pub fn resource_metadata_from_www_authenticate(header: &str) -> Option<String> {
    let idx = header.find("resource_metadata")?;
    let rest = header[idx + "resource_metadata".len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        Some(quoted[..end].to_string())
    } else {
        let end = rest
            .find(|c: char| c == ',' || c.is_whitespace())
            .unwrap_or(rest.len());
        let value = &rest[..end];
        (!value.is_empty()).then(|| value.to_string())
    }
}

// ---------------------------------------------------------------------------
// PKCE + state
// ---------------------------------------------------------------------------

/// PKCE verifier/challenge pair (S256 only; `plain` is never used).
#[derive(Clone, PartialEq, Eq)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

impl fmt::Debug for Pkce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pkce")
            .field("verifier", &"<redacted>")
            .field("challenge", &self.challenge)
            .finish()
    }
}

impl Pkce {
    /// Fresh pair: 32 CSPRNG bytes → 43-char verifier.
    pub fn generate() -> Result<Self> {
        Self::from_verifier(random_base64url(32)?)
    }

    pub fn from_verifier(verifier: String) -> Result<Self> {
        // RFC 7636 §4.1: 43–128 chars of [A-Z a-z 0-9 - . _ ~].
        if !(43..=128).contains(&verifier.len())
            || !verifier
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
        {
            bail!("invalid PKCE code verifier (must be 43-128 unreserved chars)");
        }
        let digest = Sha256::digest(verifier.as_bytes());
        Ok(Self {
            challenge: URL_SAFE_NO_PAD.encode(digest),
            verifier,
        })
    }

    pub fn method(&self) -> &'static str {
        "S256"
    }
}

/// Fresh CSRF `state` value (32 CSPRNG bytes, base64url).
pub fn generate_state() -> Result<String> {
    random_base64url(32)
}

// ---------------------------------------------------------------------------
// Authorization request
// ---------------------------------------------------------------------------

/// Build the browser authorization URL (authorization-code flow + PKCE
/// S256 + RFC 8707 `resource` indicator, as MCP requires).
#[allow(clippy::too_many_arguments)]
pub fn build_authorization_url(
    metadata: &AuthorizationServerMetadata,
    client_id: &str,
    redirect_uri: &str,
    scopes: &[String],
    state: &str,
    pkce: &Pkce,
    resource: Option<&str>,
) -> Result<String> {
    if client_id.is_empty() {
        bail!("client_id must not be empty");
    }
    let mut url = validate_endpoint(&metadata.authorization_endpoint, "authorization_endpoint")?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("response_type", "code");
        q.append_pair("client_id", client_id);
        q.append_pair("redirect_uri", redirect_uri);
        if !scopes.is_empty() {
            q.append_pair("scope", &scopes.join(" "));
        }
        q.append_pair("state", state);
        q.append_pair("code_challenge", &pkce.challenge);
        q.append_pair("code_challenge_method", pkce.method());
        if let Some(resource) = resource {
            q.append_pair("resource", resource);
        }
    }
    Ok(url.to_string())
}

// ---------------------------------------------------------------------------
// Dynamic client registration (RFC 7591) — public client, no secret
// ---------------------------------------------------------------------------

/// Registration request for a native public client. No secret is
/// requested or hardcoded; PKCE is the proof of possession.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientRegistrationRequest {
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub grant_types: Vec<String>,
    pub response_types: Vec<String>,
    /// Always `"none"` for this public client.
    pub token_endpoint_auth_method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

impl ClientRegistrationRequest {
    pub fn new(client_name: &str, redirect_uri: &str, scopes: &[String]) -> Self {
        Self {
            client_name: client_name.to_string(),
            redirect_uris: vec![redirect_uri.to_string()],
            grant_types: vec!["authorization_code".into(), "refresh_token".into()],
            response_types: vec!["code".into()],
            token_endpoint_auth_method: "none".into(),
            scope: (!scopes.is_empty()).then(|| scopes.join(" ")),
        }
    }
}

/// What registration returns. `client_secret` is present only if the
/// server issued one anyway; store it in the OS keyring, never config.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisteredClient {
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
}

impl fmt::Debug for RegisteredClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisteredClient")
            .field("client_id", &self.client_id)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Redirect callback parsing + loopback listener
// ---------------------------------------------------------------------------

/// A successful authorization response (`code` + verified `state`).
#[derive(Clone, PartialEq, Eq)]
pub struct AuthorizationCode {
    pub code: String,
    pub state: String,
}

impl fmt::Debug for AuthorizationCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthorizationCode")
            .field("code", &"<redacted>")
            .field("state", &self.state)
            .finish()
    }
}

/// Parse a redirect callback (full URL or path+query), verifying
/// `state` and surfacing OAuth `error` responses.
pub fn parse_callback(callback: &str, expected_state: &str) -> Result<AuthorizationCode> {
    let url = if callback.starts_with("http://") || callback.starts_with("https://") {
        Url::parse(callback).context("parsing callback URL")?
    } else {
        Url::parse(&format!("http://127.0.0.1{callback}")).context("parsing callback path")?
    };
    let param = |name: &str| {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    // State first: an error/code with a wrong state is not ours.
    let state = param("state").unwrap_or_default();
    if state != expected_state {
        bail!("OAuth callback state mismatch (possible CSRF); ignoring callback");
    }
    if let Some(error) = param("error") {
        let description = param("error_description").unwrap_or_default();
        bail!("authorization server returned error {error:?}: {description}");
    }
    let code = param("code")
        .filter(|c| !c.is_empty())
        .context("OAuth callback has no code")?;
    Ok(AuthorizationCode { code, state })
}

const CALLBACK_PATH: &str = "/callback";
const SUCCESS_PAGE: &str = "<!doctype html><html><head><title>Signed in</title></head>\
<body><h1>Signed in</h1><p>You can close this tab and return to Better OpenCode.</p></body></html>";
const FAILURE_PAGE: &str = "<!doctype html><html><head><title>Sign-in failed</title></head>\
<body><h1>Sign-in failed</h1><p>Return to Better OpenCode and try again.</p></body></html>";

/// Loopback redirect listener (RFC 8252 §7.3):
/// an ephemeral port by default, or round 262's
/// configured `callback_port` / pre-registered
/// loopback `redirect_uri` host, port and path.
/// Bind it *before* building the authorization URL / registering the
/// client, so the exact `redirect_uri` is known.
/// A configured port that is taken or privileged
/// fails by name — never a silent ephemeral
/// fallback, which would break the registered
/// redirect the user configured it for.
pub struct CallbackListener {
    listener: TcpListener,
    redirect_uri: String,
    callback_path: String,
}

impl CallbackListener {
    pub fn bind() -> Result<Self> {
        Self::bind_configured(None, None)
    }

    /// Round 262: bind the configured callback
    /// (see [`resolve_oauth_callback`]).
    pub fn bind_configured(callback_port: Option<u16>, redirect_uri: Option<&str>) -> Result<Self> {
        let callback =
            resolve_oauth_callback(callback_port, redirect_uri).map_err(anyhow::Error::msg)?;
        let listener =
            TcpListener::bind((callback.bind_host, callback.port)).with_context(|| {
                if callback.port == 0 {
                    "binding loopback OAuth callback listener".to_string()
                } else {
                    format!(
                        "binding loopback OAuth callback listener on port {} \
                         (the configured callback_port/redirect_uri port) — \
                         it may already be in use; sign-in was not started \
                         on a different port, because the registered \
                         redirect names this one",
                        callback.port
                    )
                }
            })?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            listener,
            redirect_uri: callback
                .redirect_uri
                .unwrap_or_else(|| format!("http://127.0.0.1:{port}{}", callback.path)),
            callback_path: callback.path,
        })
    }

    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    /// Wait (up to `timeout`) for the browser redirect. Requests to
    /// other paths (favicon etc.) get a 404 and waiting continues.
    /// The response page is static — no callback parameters (code,
    /// state, error text) are ever reflected into it.
    pub fn wait_for_code(
        &self,
        expected_state: &str,
        timeout: Duration,
    ) -> Result<AuthorizationCode> {
        self.listener.set_nonblocking(true)?;
        let deadline = Instant::now() + timeout;
        loop {
            match self.listener.accept() {
                Ok((mut stream, _peer)) => {
                    if let Some(result) =
                        handle_callback_connection(&mut stream, expected_state, &self.callback_path)
                    {
                        return result;
                    }
                    // Not the callback path; keep waiting.
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        bail!("timed out after {timeout:?} waiting for OAuth browser callback");
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e).context("accepting OAuth callback connection"),
            }
            if Instant::now() >= deadline {
                bail!("timed out after {timeout:?} waiting for OAuth browser callback");
            }
        }
    }
}

/// Returns `Some(result)` for the callback path, `None` otherwise.
fn handle_callback_connection(
    stream: &mut TcpStream,
    expected_state: &str,
    callback_path: &str,
) -> Option<Result<AuthorizationCode>> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 1024];
    // Read headers only, capped; we need just the request line.
    while buf.len() < 16 * 1024 {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.windows(2).any(|w| w == b"\n\n")
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let target = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("");
    let path = target.split('?').next().unwrap_or("");
    if path != callback_path {
        respond(stream, 404, "Not Found", "not found");
        return None;
    }
    let result = parse_callback(target, expected_state);
    match &result {
        Ok(_) => respond(stream, 200, "OK", SUCCESS_PAGE),
        Err(_) => respond(stream, 400, "Bad Request", FAILURE_PAGE),
    }
    Some(result)
}

fn respond(stream: &mut TcpStream, status: u16, reason: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

// ---------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------

/// Raw token-endpoint success response (RFC 6749 §5.1).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default = "default_token_type")]
    pub token_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_in: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

fn default_token_type() -> String {
    "Bearer".to_string()
}

impl fmt::Debug for TokenResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenResponse")
            .field("access_token", &"<redacted>")
            .field("token_type", &self.token_type)
            .field("expires_in", &self.expires_in)
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("scope", &self.scope)
            .finish()
    }
}

/// Tokens as persisted in the OS keyring (JSON value), with an absolute
/// expiry so staleness survives restarts. Never write this to a file.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredTokens {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default = "default_token_type")]
    pub token_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Unix seconds when the access token expires, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_unix: Option<i64>,
}

impl fmt::Debug for StoredTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredTokens")
            .field("access_token", &"<redacted>")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("token_type", &self.token_type)
            .field("scope", &self.scope)
            .field("expires_at_unix", &self.expires_at_unix)
            .finish()
    }
}

impl StoredTokens {
    pub fn from_response(response: TokenResponse, previous_refresh: Option<&str>) -> Self {
        Self::from_response_at(response, previous_refresh, now_unix())
    }

    pub fn from_response_at(
        response: TokenResponse,
        previous_refresh: Option<&str>,
        now: i64,
    ) -> Self {
        Self {
            // R11: saturating conversion/add so a huge provider expires_in
            // cannot wrap negative (immediate expiry) and overflow debug.
            expires_at_unix: response
                .expires_in
                .map(|s| now.saturating_add(i64::try_from(s).unwrap_or(i64::MAX))),
            // Servers may omit a new refresh token on refresh; keep the old.
            refresh_token: response
                .refresh_token
                .or_else(|| previous_refresh.map(str::to_string)),
            access_token: response.access_token,
            token_type: response.token_type,
            scope: response.scope,
        }
    }

    /// Expired (or within `leeway_secs` of expiring) at `now`.
    /// Unknown expiry counts as not expired — the server will 401 and
    /// the caller refreshes then.
    pub fn is_expired_at(&self, now: i64, leeway_secs: i64) -> bool {
        self.expires_at_unix
            .map(|exp| now.saturating_add(leeway_secs) >= exp)
            .unwrap_or(false)
    }

    pub fn is_expired(&self) -> bool {
        self.is_expired_at(now_unix(), 60)
    }

    /// `Authorization` header value.
    pub fn authorization_header(&self) -> String {
        format!("{} {}", self.token_type, self.access_token)
    }
}

/// Token-endpoint error body (RFC 6749 §5.2).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TokenErrorResponse {
    pub error: String,
    #[serde(default)]
    pub error_description: Option<String>,
}

// ---------------------------------------------------------------------------
// Token request form bodies (pure; unit-testable without network)
// ---------------------------------------------------------------------------

/// `application/x-www-form-urlencoded` parameters for the code exchange.
/// `client_secret` is included only when the caller supplies one from
/// the keyring (server-issued at registration); public clients omit it.
#[allow(clippy::too_many_arguments)]
pub fn code_exchange_params(
    code: &str,
    redirect_uri: &str,
    client_id: &str,
    pkce: &Pkce,
    resource: Option<&str>,
    client_secret: Option<&str>,
) -> Vec<(String, String)> {
    let mut params = vec![
        ("grant_type".into(), "authorization_code".into()),
        ("code".into(), code.into()),
        ("redirect_uri".into(), redirect_uri.into()),
        ("client_id".into(), client_id.into()),
        ("code_verifier".into(), pkce.verifier.clone()),
    ];
    if let Some(resource) = resource {
        params.push(("resource".into(), resource.into()));
    }
    if let Some(secret) = client_secret {
        params.push(("client_secret".into(), secret.into()));
    }
    params
}

/// Form parameters for the refresh-token grant.
pub fn refresh_params(
    refresh_token: &str,
    client_id: &str,
    resource: Option<&str>,
    scopes: &[String],
    client_secret: Option<&str>,
) -> Vec<(String, String)> {
    let mut params = vec![
        ("grant_type".into(), "refresh_token".into()),
        ("refresh_token".into(), refresh_token.into()),
        ("client_id".into(), client_id.into()),
    ];
    if let Some(resource) = resource {
        params.push(("resource".into(), resource.into()));
    }
    if !scopes.is_empty() {
        params.push(("scope".into(), scopes.join(" ")));
    }
    if let Some(secret) = client_secret {
        params.push(("client_secret".into(), secret.into()));
    }
    params
}

fn encode_form(params: &[(String, String)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .finish()
}

// ---------------------------------------------------------------------------
// HTTP calls (discovery, registration, token grants)
// ---------------------------------------------------------------------------

async fn get_json(client: &reqwest::Client, url: &str) -> Result<(reqwest::StatusCode, String)> {
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .with_context(|| format!("GET {url}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .context("reading discovery response")?;
    Ok((status, body))
}

/// Fetch + validate Protected Resource Metadata from its URL (from a
/// `WWW-Authenticate` challenge or [`protected_resource_metadata_url`]).
pub async fn fetch_protected_resource_metadata(
    client: &reqwest::Client,
    metadata_url: &str,
) -> Result<ProtectedResourceMetadata> {
    validate_endpoint(metadata_url, "resource metadata URL")?;
    let (status, body) = get_json(client, metadata_url).await?;
    if !status.is_success() {
        bail!("protected resource metadata fetch failed: HTTP {status} from {metadata_url}");
    }
    ProtectedResourceMetadata::parse(&body)
}

/// Discover an MCP resource's authorization server: protected-resource
/// metadata first, then that server's metadata document.
pub async fn discover_for_resource(
    client: &reqwest::Client,
    resource_url: &str,
) -> Result<(ProtectedResourceMetadata, AuthorizationServerMetadata)> {
    let metadata_url = protected_resource_metadata_url(resource_url)?;
    let resource = fetch_protected_resource_metadata(client, &metadata_url).await?;
    let server = discover_authorization_server(client, resource.authorization_server()).await?;
    Ok((resource, server))
}

/// Fetch Authorization Server Metadata for `issuer`, trying the
/// RFC 8414 and OIDC candidate URLs in order. The returned document's
/// issuer is verified against `issuer` and S256 support is required.
pub async fn discover_authorization_server(
    client: &reqwest::Client,
    issuer: &str,
) -> Result<AuthorizationServerMetadata> {
    let mut last_error = String::new();
    for url in authorization_server_metadata_urls(issuer)? {
        match get_json(client, &url).await {
            Ok((status, body)) if status.is_success() => {
                let meta: AuthorizationServerMetadata = serde_json::from_str(&body)
                    .with_context(|| format!("parsing authorization server metadata from {url}"))?;
                meta.validate(Some(issuer))?;
                return Ok(meta);
            }
            Ok((status, _)) => last_error = format!("HTTP {status} from {url}"),
            Err(e) => last_error = format!("{e:#}"),
        }
    }
    bail!("could not discover authorization server metadata for {issuer}: {last_error}")
}

/// Round 262: fetch Authorization Server
/// Metadata from a configured
/// `auth_server_metadata_url` directly, skipping
/// protected-resource discovery (for an MCP
/// server that publishes no protected-resource
/// metadata naming its authorization server).
/// The URL gets the configured-URL rule first;
/// the document is validated like a discovered
/// one (https endpoints, PKCE S256 required),
/// with its own `issuer` as the identity —
/// there is no separate expected issuer to check
/// against, which is exactly why the URL must
/// come from trusted/user config, never from a
/// project checkout or a server response.
pub async fn fetch_authorization_server_metadata(
    client: &reqwest::Client,
    metadata_url: &str,
) -> Result<AuthorizationServerMetadata> {
    if let Some(problem) = auth_server_metadata_url_problem(metadata_url) {
        bail!("{problem}");
    }
    let (status, body) = get_json(client, metadata_url.trim()).await?;
    if !status.is_success() {
        bail!(
            "authorization server metadata fetch failed: HTTP {status} \
             from the configured auth_server_metadata_url"
        );
    }
    let meta: AuthorizationServerMetadata = serde_json::from_str(&body).context(
        "parsing authorization server metadata from the configured auth_server_metadata_url",
    )?;
    meta.validate(None)?;
    Ok(meta)
}

/// Dynamic client registration (public client). Errors if the server
/// offers no registration endpoint — then a pre-registered `client_id`
/// must come from user/app configuration, never a baked-in secret.
pub async fn register_client(
    client: &reqwest::Client,
    metadata: &AuthorizationServerMetadata,
    request: &ClientRegistrationRequest,
) -> Result<RegisteredClient> {
    let endpoint = metadata
        .registration_endpoint
        .as_deref()
        .context("authorization server offers no dynamic client registration endpoint")?;
    validate_endpoint(endpoint, "registration_endpoint")?;
    let response = client
        .post(endpoint)
        .header(reqwest::header::ACCEPT, "application/json")
        .json(request)
        .send()
        .await
        .context("dynamic client registration request")?;
    let status = response.status();
    let body = response
        .text()
        .await
        .context("reading registration response")?;
    if !status.is_success() {
        bail!(
            "dynamic client registration failed: HTTP {status}: {}",
            truncate(&body, 300)
        );
    }
    let registered: RegisteredClient =
        serde_json::from_str(&body).context("parsing registration response")?;
    if registered.client_id.is_empty() {
        bail!("registration response contained an empty client_id");
    }
    Ok(registered)
}

async fn post_token_form(
    client: &reqwest::Client,
    metadata: &AuthorizationServerMetadata,
    params: &[(String, String)],
) -> Result<TokenResponse> {
    validate_endpoint(&metadata.token_endpoint, "token_endpoint")?;
    let response = client
        .post(&metadata.token_endpoint)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(encode_form(params))
        .send()
        .await
        .context("token endpoint request")?;
    let status = response.status();
    let body = response.text().await.context("reading token response")?;
    if !status.is_success() {
        if let Ok(err) = serde_json::from_str::<TokenErrorResponse>(&body) {
            bail!(
                "token endpoint error {}: {}",
                err.error,
                err.error_description.unwrap_or_default()
            );
        }
        bail!(
            "token endpoint failed: HTTP {status}: {}",
            truncate(&body, 300)
        );
    }
    let tokens: TokenResponse = serde_json::from_str(&body).context("parsing token response")?;
    if tokens.access_token.is_empty() {
        bail!("token response contained an empty access_token");
    }
    Ok(tokens)
}

/// Exchange an authorization code (+ PKCE verifier) for tokens.
#[allow(clippy::too_many_arguments)]
pub async fn exchange_code(
    client: &reqwest::Client,
    metadata: &AuthorizationServerMetadata,
    code: &str,
    redirect_uri: &str,
    client_id: &str,
    pkce: &Pkce,
    resource: Option<&str>,
    client_secret: Option<&str>,
) -> Result<StoredTokens> {
    let params = code_exchange_params(code, redirect_uri, client_id, pkce, resource, client_secret);
    let response = post_token_form(client, metadata, &params).await?;
    Ok(StoredTokens::from_response(response, None))
}

/// Refresh tokens. The previous refresh token is retained if the
/// server does not rotate it.
#[allow(clippy::too_many_arguments)]
pub async fn refresh_tokens(
    client: &reqwest::Client,
    metadata: &AuthorizationServerMetadata,
    current: &StoredTokens,
    client_id: &str,
    resource: Option<&str>,
    scopes: &[String],
    client_secret: Option<&str>,
) -> Result<StoredTokens> {
    let refresh = current
        .refresh_token
        .as_deref()
        .context("no refresh token stored; browser sign-in required")?;
    let params = refresh_params(refresh, client_id, resource, scopes, client_secret);
    let response = post_token_form(client, metadata, &params).await?;
    Ok(StoredTokens::from_response(response, Some(refresh)))
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        let mut end = max;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &s[..end])
    }
}

// ---------------------------------------------------------------------------
// Whole flow, split around the shell opening the browser
// ---------------------------------------------------------------------------

/// A begun browser sign-in: open [`Self::authorization_url`] in the
/// system browser, then call [`Self::complete`]. The loopback listener
/// is already bound, so `redirect_uri` is final (use it for dynamic
/// registration before `begin` via [`CallbackListener`] if needed —
/// or register with this exact URI by binding first and calling
/// [`PendingAuthorization::with_listener`]).
pub struct PendingAuthorization {
    pub authorization_url: String,
    pub redirect_uri: String,
    pub state: String,
    pkce: Pkce,
    listener: CallbackListener,
}

impl PendingAuthorization {
    /// Bind a fresh loopback listener and build the authorization URL.
    pub fn begin(
        metadata: &AuthorizationServerMetadata,
        client_id: &str,
        scopes: &[String],
        resource: Option<&str>,
    ) -> Result<Self> {
        Self::with_listener(
            CallbackListener::bind()?,
            metadata,
            client_id,
            scopes,
            resource,
        )
    }

    /// Like [`Self::begin`] with a pre-bound listener (needed when the
    /// exact redirect URI had to be registered with the server first).
    pub fn with_listener(
        listener: CallbackListener,
        metadata: &AuthorizationServerMetadata,
        client_id: &str,
        scopes: &[String],
        resource: Option<&str>,
    ) -> Result<Self> {
        let pkce = Pkce::generate()?;
        let state = generate_state()?;
        let redirect_uri = listener.redirect_uri().to_string();
        let authorization_url = build_authorization_url(
            metadata,
            client_id,
            &redirect_uri,
            scopes,
            &state,
            &pkce,
            resource,
        )?;
        Ok(Self {
            authorization_url,
            redirect_uri,
            state,
            pkce,
            listener,
        })
    }

    /// Wait until the browser redirect arrives (the blocking listener
    /// runs on a blocking thread), verify state, exchange the code.
    /// Returns tokens for the caller to store in the OS keyring.
    pub async fn complete(
        self,
        client: &reqwest::Client,
        metadata: &AuthorizationServerMetadata,
        client_id: &str,
        resource: Option<&str>,
        client_secret: Option<&str>,
        timeout: Duration,
    ) -> Result<StoredTokens> {
        let Self {
            redirect_uri,
            state,
            pkce,
            listener,
            ..
        } = self;
        let code = tokio::task::spawn_blocking(move || listener.wait_for_code(&state, timeout))
            .await
            .context("OAuth callback listener task failed")??;
        exchange_code(
            client,
            metadata,
            &code.code,
            &redirect_uri,
            client_id,
            &pkce,
            resource,
            client_secret,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata() -> AuthorizationServerMetadata {
        AuthorizationServerMetadata::parse(
            r#"{
                "issuer": "https://auth.example.com",
                "authorization_endpoint": "https://auth.example.com/authorize",
                "token_endpoint": "https://auth.example.com/token",
                "registration_endpoint": "https://auth.example.com/register",
                "scopes_supported": ["read", "write"],
                "response_types_supported": ["code"],
                "grant_types_supported": ["authorization_code", "refresh_token"],
                "code_challenge_methods_supported": ["S256"],
                "token_endpoint_auth_methods_supported": ["none"]
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn pkce_rfc7636_appendix_b_vector() {
        // RFC 7636 Appendix B test vector.
        let pkce =
            Pkce::from_verifier("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into()).unwrap();
        assert_eq!(
            pkce.challenge,
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(pkce.method(), "S256");
        assert!(!format!("{pkce:?}").contains("dBjftJeZ"));
    }

    #[test]
    fn pkce_generate_and_validate() {
        let a = Pkce::generate().unwrap();
        let b = Pkce::generate().unwrap();
        assert_eq!(a.verifier.len(), 43);
        assert_ne!(a.verifier, b.verifier);
        assert_ne!(a.challenge, b.challenge);
        // Challenge is base64url-no-pad of 32 bytes.
        assert_eq!(a.challenge.len(), 43);
        assert!(!a.challenge.contains(['+', '/', '=']));

        assert!(Pkce::from_verifier("too-short".into()).is_err());
        assert!(Pkce::from_verifier("a".repeat(129)).is_err());
        assert!(Pkce::from_verifier(format!("{}+", "a".repeat(42))).is_err());
        assert!(generate_state().unwrap().len() >= 43);
        assert_ne!(generate_state().unwrap(), generate_state().unwrap());
    }

    #[test]
    fn protected_resource_metadata_parse_and_validate() {
        let meta = ProtectedResourceMetadata::parse(
            r#"{"resource":"https://mcp.example.com/mcp/v1",
                "authorization_servers":["https://auth.example.com"],
                "scopes_supported":["read"],
                "bearer_methods_supported":["header"]}"#,
        )
        .unwrap();
        assert_eq!(meta.authorization_server(), "https://auth.example.com");

        // No authorization server → useless, reject.
        assert!(ProtectedResourceMetadata::parse(
            r#"{"resource":"https://mcp.example.com","authorization_servers":[]}"#
        )
        .is_err());
        // Plain-http remote resource → reject; loopback is fine.
        assert!(ProtectedResourceMetadata::parse(
            r#"{"resource":"http://mcp.example.com","authorization_servers":["https://a.example"]}"#
        )
        .is_err());
        assert!(ProtectedResourceMetadata::parse(
            r#"{"resource":"http://127.0.0.1:8080/mcp",
                "authorization_servers":["http://127.0.0.1:9000"]}"#
        )
        .is_ok());
    }

    #[test]
    fn authorization_server_metadata_validation() {
        let meta = metadata();
        assert!(meta.supports_refresh());
        meta.validate(Some("https://auth.example.com/")).unwrap();
        // Issuer mismatch (RFC 8414 §3.3).
        assert!(meta.validate(Some("https://evil.example.com")).is_err());

        // No S256 → refuse (MCP requires PKCE S256).
        let no_pkce = r#"{"issuer":"https://a.example",
            "authorization_endpoint":"https://a.example/auth",
            "token_endpoint":"https://a.example/token",
            "code_challenge_methods_supported":["plain"]}"#;
        let err = AuthorizationServerMetadata::parse(no_pkce).unwrap_err();
        assert!(err.to_string().contains("S256"), "{err}");

        // http token endpoint off-loopback → refuse.
        let http = r#"{"issuer":"https://a.example",
            "authorization_endpoint":"https://a.example/auth",
            "token_endpoint":"http://a.example/token",
            "code_challenge_methods_supported":["S256"]}"#;
        assert!(AuthorizationServerMetadata::parse(http).is_err());
    }

    #[test]
    fn discovery_urls() {
        assert_eq!(
            protected_resource_metadata_url("https://mcp.example.com/mcp/v1").unwrap(),
            "https://mcp.example.com/.well-known/oauth-protected-resource/mcp/v1"
        );
        assert_eq!(
            protected_resource_metadata_url("https://mcp.example.com").unwrap(),
            "https://mcp.example.com/.well-known/oauth-protected-resource"
        );
        assert_eq!(
            protected_resource_metadata_url("https://mcp.example.com:8443/mcp/").unwrap(),
            "https://mcp.example.com:8443/.well-known/oauth-protected-resource/mcp"
        );

        assert_eq!(
            authorization_server_metadata_urls("https://auth.example.com").unwrap(),
            vec![
                "https://auth.example.com/.well-known/oauth-authorization-server",
                "https://auth.example.com/.well-known/openid-configuration",
            ]
        );
        assert_eq!(
            authorization_server_metadata_urls("https://auth.example.com/tenant1").unwrap(),
            vec![
                "https://auth.example.com/.well-known/oauth-authorization-server/tenant1",
                "https://auth.example.com/.well-known/openid-configuration/tenant1",
                "https://auth.example.com/tenant1/.well-known/openid-configuration",
            ]
        );
    }

    #[test]
    fn www_authenticate_parsing() {
        assert_eq!(
            resource_metadata_from_www_authenticate(
                r#"Bearer resource_metadata="https://mcp.example.com/.well-known/oauth-protected-resource", scope="read""#
            )
            .as_deref(),
            Some("https://mcp.example.com/.well-known/oauth-protected-resource")
        );
        assert_eq!(
            resource_metadata_from_www_authenticate("Bearer").as_deref(),
            None
        );
        assert_eq!(
            resource_metadata_from_www_authenticate(
                "Bearer resource_metadata=https://x.example/meta, error=\"invalid_token\""
            )
            .as_deref(),
            Some("https://x.example/meta")
        );
    }

    #[test]
    fn authorization_url_contents() {
        let meta = metadata();
        let pkce = Pkce::generate().unwrap();
        let url = build_authorization_url(
            &meta,
            "client-123",
            "http://127.0.0.1:49152/callback",
            &["read".into(), "write".into()],
            "state-xyz",
            &pkce,
            Some("https://mcp.example.com/mcp/v1"),
        )
        .unwrap();
        let parsed = Url::parse(&url).unwrap();
        let params: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(params["response_type"], "code");
        assert_eq!(params["client_id"], "client-123");
        assert_eq!(params["redirect_uri"], "http://127.0.0.1:49152/callback");
        assert_eq!(params["scope"], "read write");
        assert_eq!(params["state"], "state-xyz");
        assert_eq!(params["code_challenge"], pkce.challenge);
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["resource"], "https://mcp.example.com/mcp/v1");
        // Verifier must never appear in the browser URL.
        assert!(!url.contains(&pkce.verifier));
        assert!(
            build_authorization_url(&meta, "", "http://127.0.0.1/cb", &[], "s", &pkce, None)
                .is_err()
        );
    }

    #[test]
    fn callback_parsing() {
        let ok = parse_callback("/callback?code=abc123&state=xyz", "xyz").unwrap();
        assert_eq!(ok.code, "abc123");
        assert!(!format!("{ok:?}").contains("abc123"));

        // State mismatch → CSRF guard.
        assert!(parse_callback("/callback?code=abc&state=WRONG", "xyz").is_err());
        assert!(parse_callback("/callback?code=abc", "xyz").is_err());
        // OAuth error response surfaces, with matching state.
        let err = parse_callback(
            "/callback?error=access_denied&error_description=user+said+no&state=xyz",
            "xyz",
        )
        .unwrap_err();
        assert!(err.to_string().contains("access_denied"), "{err}");
        // Full URL form.
        assert!(parse_callback("http://127.0.0.1:9/callback?code=c&state=s", "s").is_ok());
    }

    #[test]
    fn callback_listener_round_trip() {
        let listener = CallbackListener::bind().unwrap();
        let redirect = listener.redirect_uri().to_string();
        assert!(redirect.starts_with("http://127.0.0.1:"));
        assert!(redirect.ends_with("/callback"));

        let port: u16 = redirect
            .trim_start_matches("http://127.0.0.1:")
            .trim_end_matches("/callback")
            .parse()
            .unwrap();
        let client = std::thread::spawn(move || {
            // Favicon first: must be ignored, waiting continues.
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .unwrap();
            let mut resp = String::new();
            s.read_to_string(&mut resp).unwrap();
            assert!(resp.contains("404"), "{resp}");

            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(
                b"GET /callback?code=the-code&state=st8 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            )
            .unwrap();
            let mut resp = String::new();
            s.read_to_string(&mut resp).unwrap();
            assert!(resp.contains("200"), "{resp}");
            assert!(resp.contains("Signed in"), "{resp}");
            // Code must not be reflected into the page.
            assert!(!resp.contains("the-code"), "{resp}");
        });
        let code = listener
            .wait_for_code("st8", Duration::from_secs(10))
            .unwrap();
        assert_eq!(code.code, "the-code");
        client.join().unwrap();
    }

    #[test]
    fn callback_listener_state_mismatch_and_timeout() {
        let listener = CallbackListener::bind().unwrap();
        let port: u16 = listener
            .redirect_uri()
            .trim_start_matches("http://127.0.0.1:")
            .trim_end_matches("/callback")
            .parse()
            .unwrap();
        std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let _ = s.write_all(b"GET /callback?code=x&state=forged HTTP/1.1\r\n\r\n");
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            assert!(resp.contains("400"), "{resp}");
        });
        let err = listener
            .wait_for_code("real-state", Duration::from_secs(10))
            .unwrap_err();
        assert!(err.to_string().contains("state mismatch"), "{err}");

        let listener = CallbackListener::bind().unwrap();
        let err = listener
            .wait_for_code("s", Duration::from_millis(150))
            .unwrap_err();
        assert!(err.to_string().contains("timed out"), "{err}");
    }

    #[test]
    fn oauth_callback_resolution_matrix() {
        // Round 262: neither field = ephemeral
        // default; callback_port alone; a
        // pre-registered loopback redirect_uri
        // (port from the URI, or callback_port
        // inserted into a portless URI); agreeing
        // ports; localhost/[::1] hosts.
        let none = resolve_oauth_callback(None, None).unwrap();
        assert_eq!(none.port, 0);
        assert_eq!(none.path, "/callback");
        assert_eq!(none.redirect_uri, None);

        let port_only = resolve_oauth_callback(Some(19876), None).unwrap();
        assert_eq!(
            port_only.redirect_uri.as_deref(),
            Some("http://127.0.0.1:19876/callback")
        );

        let uri = resolve_oauth_callback(None, Some("http://127.0.0.1:19876/oauth/done")).unwrap();
        assert_eq!(uri.port, 19876);
        assert_eq!(uri.path, "/oauth/done");
        assert_eq!(
            uri.redirect_uri.as_deref(),
            Some("http://127.0.0.1:19876/oauth/done")
        );

        let portless =
            resolve_oauth_callback(Some(19876), Some("http://localhost/callback")).unwrap();
        assert_eq!(
            portless.redirect_uri.as_deref(),
            Some("http://localhost:19876/callback")
        );
        assert_eq!(portless.bind_host, "127.0.0.1");

        let v6 = resolve_oauth_callback(Some(19876), Some("http://[::1]:19876/cb")).unwrap();
        assert_eq!(v6.bind_host, "::1");
        assert_eq!(v6.redirect_uri.as_deref(), Some("http://[::1]:19876/cb"));

        // Refusals, values never echoed.
        for (port, uri, needle) in [
            (Some(0), None, "1 through 65535"),
            (
                Some(19876),
                Some("http://127.0.0.1:9999/callback"),
                "disagree",
            ),
            (None, Some("http://127.0.0.1/callback"), "names no port"),
            (
                None,
                Some("https://127.0.0.1:19876/callback"),
                "loopback redirect",
            ),
            (
                None,
                Some("http://mcp.example:19876/callback?token=<redacted>"),
                "loopback redirect",
            ),
            (
                None,
                Some("http://user:pass@127.0.0.1:19876/callback"),
                "loopback redirect",
            ),
            (None, Some("http://127.0.0.1:19876/"), "callback path"),
            (None, Some("not a url-secret"), "loopback redirect"),
        ] {
            let err = resolve_oauth_callback(port, uri).unwrap_err();
            assert!(err.contains(needle), "{err}");
            assert!(!err.contains("uri-secret"), "{err}");
            assert!(!err.contains("url-secret"), "{err}");
            assert_eq!(
                oauth_callback_problem(port, uri).as_deref(),
                Some(err.as_str())
            );
        }
    }

    #[test]
    fn configured_callback_listener_binds_port_and_path() {
        // Round 262: the listener serves the
        // configured port + custom path; the
        // default /callback 404s there, and a
        // taken configured port fails by name
        // instead of falling back to ephemeral.
        let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);
        let redirect = format!("http://127.0.0.1:{port}/oauth/done");
        let listener = CallbackListener::bind_configured(None, Some(&redirect)).unwrap();
        assert_eq!(listener.redirect_uri(), redirect);
        let client = std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(b"GET /callback?code=x&state=st HTTP/1.1\r\n\r\n")
                .unwrap();
            let mut resp = String::new();
            s.read_to_string(&mut resp).unwrap();
            assert!(resp.contains("404"), "{resp}");
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(b"GET /oauth/done?code=the-code&state=st HTTP/1.1\r\n\r\n")
                .unwrap();
            let mut resp = String::new();
            s.read_to_string(&mut resp).unwrap();
            assert!(resp.contains("200"), "{resp}");
            assert!(!resp.contains("the-code"), "{resp}");
        });
        let code = listener
            .wait_for_code("st", Duration::from_secs(10))
            .unwrap();
        assert_eq!(code.code, "the-code");
        client.join().unwrap();

        let held = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let taken = held.local_addr().unwrap().port();
        let err = CallbackListener::bind_configured(Some(taken), None)
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains(&taken.to_string()), "{err}");
        assert!(err.contains("not started"), "{err}");
        drop(held);
    }

    #[test]
    fn auth_server_metadata_url_problem_matrix() {
        assert_eq!(
            auth_server_metadata_url_problem(
                "https://auth.example/.well-known/oauth-authorization-server"
            ),
            None
        );
        assert_eq!(
            auth_server_metadata_url_problem("http://127.0.0.1:9000/meta.json"),
            None
        );
        for bad in [
            "http://auth.example/meta.json",
            "https://user:pass@auth.example/meta.json",
            "https://auth.example/meta.json?token=<redacted>",
            "https://auth.example/meta.json#frag",
            "not a url-secret",
            "",
        ] {
            let problem = auth_server_metadata_url_problem(bad).unwrap();
            assert!(problem.contains("auth_server_metadata_url"), "{problem}");
            assert!(!problem.contains("url-secret"), "{problem}");
            assert!(!problem.contains("meta-secret"), "{problem}");
        }
    }

    #[test]
    fn token_structs_expiry_and_redaction() {
        let response: TokenResponse = serde_json::from_str(
            r#"{"access_token":"at-1","token_type":"Bearer","expires_in":3600,
                "refresh_token":"rt-1","scope":"read"}"#,
        )
        .unwrap();
        assert!(!format!("{response:?}").contains("at-1"));
        assert!(!format!("{response:?}").contains("rt-1"));

        let stored = StoredTokens::from_response_at(response, None, 1_000);
        assert_eq!(stored.expires_at_unix, Some(4_600));
        assert!(!stored.is_expired_at(4_000, 60));
        assert!(stored.is_expired_at(4_560, 60));
        assert_eq!(stored.authorization_header(), "Bearer at-1");
        assert!(!format!("{stored:?}").contains("at-1"));

        // Refresh response without a new refresh token keeps the old one.
        let refreshed: TokenResponse =
            serde_json::from_str(r#"{"access_token":"at-2","expires_in":60}"#).unwrap();
        assert_eq!(refreshed.token_type, "Bearer");
        let stored2 = StoredTokens::from_response_at(refreshed, Some("rt-1"), 5_000);
        assert_eq!(stored2.refresh_token.as_deref(), Some("rt-1"));

        // Keyring JSON round-trip.
        let json = serde_json::to_string(&stored).unwrap();
        let back: StoredTokens = serde_json::from_str(&json).unwrap();
        assert_eq!(back, stored);

        // R11: numeric-edge expiry. A huge provider `expires_in` used to
        // wrap negative on `s as i64` (token immediately "expired"), and
        // is_expired_at(i64::MAX, 60) overflowed `now + leeway`.
        let huge: TokenResponse =
            serde_json::from_str(r#"{"access_token":"at-huge","expires_in":18446744073709551615}"#)
                .unwrap();
        let huge_stored = StoredTokens::from_response_at(huge, None, 1_000);
        assert_eq!(huge_stored.expires_at_unix, Some(i64::MAX));
        assert!(!huge_stored.is_expired_at(i64::MAX - 1_000, 60));
        assert!(stored.is_expired_at(i64::MAX, 60));
    }

    #[test]
    fn token_form_params_no_secret_by_default() {
        let pkce = Pkce::generate().unwrap();
        let params = code_exchange_params(
            "code-1",
            "http://127.0.0.1:1/callback",
            "client-1",
            &pkce,
            Some("https://mcp.example.com"),
            None,
        );
        let map: std::collections::HashMap<_, _> = params.iter().cloned().collect();
        assert_eq!(map["grant_type"], "authorization_code");
        assert_eq!(map["code_verifier"], pkce.verifier);
        assert_eq!(map["resource"], "https://mcp.example.com");
        assert!(
            !map.contains_key("client_secret"),
            "public client: no secret"
        );

        let with_secret = code_exchange_params(
            "c",
            "http://127.0.0.1/cb",
            "client-1",
            &pkce,
            None,
            Some("issued"),
        );
        assert!(with_secret
            .iter()
            .any(|(k, v)| k == "client_secret" && v == "issued"));

        let refresh = refresh_params("rt-1", "client-1", None, &["read".into()], None);
        let map: std::collections::HashMap<_, _> = refresh.into_iter().collect();
        assert_eq!(map["grant_type"], "refresh_token");
        assert_eq!(map["refresh_token"], "rt-1");
        assert!(!map.contains_key("client_secret"));
    }

    #[test]
    fn registration_request_is_public_client() {
        let req = ClientRegistrationRequest::new(
            "Better OpenCode",
            "http://127.0.0.1:49152/callback",
            &["read".into()],
        );
        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json["token_endpoint_auth_method"], "none");
        assert_eq!(json["grant_types"][0], "authorization_code");
        assert!(json.get("client_secret").is_none());

        let registered: RegisteredClient =
            serde_json::from_str(r#"{"client_id":"dyn-1","client_secret":"shh"}"#).unwrap();
        assert!(!format!("{registered:?}").contains("shh"));
        let no_secret: RegisteredClient = serde_json::from_str(r#"{"client_id":"dyn-2"}"#).unwrap();
        assert!(no_secret.client_secret.is_none());
    }

    /// Canned HTTP server on loopback: `build` receives the origin so
    /// metadata documents can reference the server itself. Routes are
    /// (path, status, body); request (path, body) pairs are recorded.
    type SeenRequests = std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>;

    fn canned_server(
        build: impl FnOnce(&str) -> Vec<(String, u16, String)>,
    ) -> (String, SeenRequests) {
        use std::sync::{Arc, Mutex};
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let origin = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let routes = build(&origin);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let mut content_length = 0usize;
                loop {
                    let n = stream.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf);
                    if let Some(head_end) = text.find("\r\n\r\n") {
                        for line in text[..head_end].lines() {
                            if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                                content_length = v.trim().parse().unwrap_or(0);
                            }
                        }
                        if buf.len() >= head_end + 4 + content_length {
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&buf).into_owned();
                let path = text
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_string();
                let body = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
                seen2.lock().unwrap().push((path.clone(), body));
                let (status, payload) = routes
                    .iter()
                    .find(|(p, _, _)| *p == path)
                    .map(|(_, s, b)| (*s, b.clone()))
                    .unwrap_or((404, "{}".to_string()));
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                        payload.len()
                    )
                    .as_bytes(),
                );
            }
        });
        (origin, seen)
    }

    #[tokio::test]
    async fn http_discovery_registration_exchange_refresh() {
        let (origin, seen) = canned_server(|origin| {
            vec![
                (
                    "/.well-known/oauth-protected-resource/mcp".into(),
                    200,
                    format!(
                        r#"{{"resource":"{origin}/mcp","authorization_servers":["{origin}"]}}"#
                    ),
                ),
                (
                    "/.well-known/oauth-authorization-server".into(),
                    200,
                    format!(
                        r#"{{"issuer":"{origin}",
                            "authorization_endpoint":"{origin}/authorize",
                            "token_endpoint":"{origin}/token",
                            "registration_endpoint":"{origin}/register",
                            "response_types_supported":["code"],
                            "grant_types_supported":["authorization_code","refresh_token"],
                            "code_challenge_methods_supported":["S256"]}}"#
                    ),
                ),
                ("/register".into(), 201, r#"{"client_id":"dyn-client"}"#.into()),
                (
                    "/token".into(),
                    200,
                    r#"{"access_token":"at-http","token_type":"Bearer","expires_in":3600,"refresh_token":"rt-http"}"#
                        .into(),
                ),
            ]
        });
        let client = reqwest::Client::new();

        // Full discovery chain from the resource URL.
        let (resource, meta) = discover_for_resource(&client, &format!("{origin}/mcp"))
            .await
            .unwrap();
        assert_eq!(resource.resource, format!("{origin}/mcp"));
        assert_eq!(meta.issuer, origin);
        assert_eq!(meta.token_endpoint, format!("{origin}/token"));

        let registered = register_client(
            &client,
            &meta,
            &ClientRegistrationRequest::new("Better OpenCode", "http://127.0.0.1:9/callback", &[]),
        )
        .await
        .unwrap();
        assert_eq!(registered.client_id, "dyn-client");
        assert!(registered.client_secret.is_none());

        let pkce = Pkce::generate().unwrap();
        let tokens = exchange_code(
            &client,
            &meta,
            "code-9",
            "http://127.0.0.1:9/callback",
            &registered.client_id,
            &pkce,
            Some(&resource.resource),
            None,
        )
        .await
        .unwrap();
        assert_eq!(tokens.access_token, "at-http");
        assert_eq!(tokens.refresh_token.as_deref(), Some("rt-http"));
        assert!(tokens.expires_at_unix.is_some());
        assert!(!tokens.is_expired());

        let refreshed = refresh_tokens(
            &client,
            &meta,
            &tokens,
            &registered.client_id,
            None,
            &[],
            None,
        )
        .await
        .unwrap();
        assert_eq!(refreshed.access_token, "at-http");

        // Verify what actually went over the wire.
        let seen = seen.lock().unwrap();
        let register_body = &seen.iter().find(|(p, _)| p == "/register").unwrap().1;
        assert!(
            register_body.contains(r#""token_endpoint_auth_method":"none""#),
            "{register_body}"
        );
        let token_bodies: Vec<&String> = seen
            .iter()
            .filter(|(p, _)| p == "/token")
            .map(|(_, b)| b)
            .collect();
        assert_eq!(token_bodies.len(), 2);
        assert!(
            token_bodies[0].contains("grant_type=authorization_code"),
            "{}",
            token_bodies[0]
        );
        assert!(token_bodies[0].contains(&format!("code_verifier={}", pkce.verifier)));
        assert!(!token_bodies[0].contains("client_secret"));
        assert!(
            token_bodies[1].contains("grant_type=refresh_token"),
            "{}",
            token_bodies[1]
        );
        assert!(token_bodies[1].contains("refresh_token=rt-http"));
    }

    #[tokio::test]
    async fn http_fetch_authorization_server_metadata_direct() {
        // Round 262: the configured metadata URL
        // is fetched as-is (no protected-resource
        // discovery first) and validated; an
        // unsafe URL refuses before any request.
        let (origin, seen) = canned_server(|origin| {
            vec![(
                "/custom/meta.json".into(),
                200,
                format!(
                    r#"{{"issuer":"{origin}",
                        "authorization_endpoint":"{origin}/authorize",
                        "token_endpoint":"{origin}/token",
                        "scopes_supported":["read"],
                        "response_types_supported":["code"],
                        "grant_types_supported":["authorization_code","refresh_token"],
                        "code_challenge_methods_supported":["S256"]}}"#
                ),
            )]
        });
        let client = reqwest::Client::new();
        let meta =
            fetch_authorization_server_metadata(&client, &format!("{origin}/custom/meta.json"))
                .await
                .unwrap();
        assert_eq!(meta.issuer, origin);
        assert_eq!(meta.scopes_supported, vec!["read"]);
        assert_eq!(seen.lock().unwrap().len(), 1);

        let err = fetch_authorization_server_metadata(
            &client,
            "http://auth.example/meta.json?token=<redacted>",
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(err.contains("auth_server_metadata_url"), "{err}");
        assert!(!err.contains("meta-secret"), "{err}");
    }

    #[tokio::test]
    async fn http_token_error_surfaces() {
        let (origin, _seen) = canned_server(|_| {
            vec![(
                "/token".into(),
                400,
                r#"{"error":"invalid_grant","error_description":"code expired"}"#.into(),
            )]
        });
        let mut meta = metadata();
        meta.token_endpoint = format!("{origin}/token");
        let client = reqwest::Client::new();
        let pkce = Pkce::generate().unwrap();
        let err = exchange_code(
            &client,
            &meta,
            "c",
            "http://127.0.0.1/cb",
            "client",
            &pkce,
            None,
            None,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("invalid_grant"), "{err}");
        assert!(err.to_string().contains("code expired"), "{err}");
    }
}
