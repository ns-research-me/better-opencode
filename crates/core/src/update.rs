//! Auto-update *check* — honest stub, check-only.
//!
//! What is real here: semantic-version parsing/comparison, update
//! manifest parsing, endpoint validation, and (when an endpoint is
//! configured) one HTTPS GET of a JSON manifest with a timeout and
//! a size cap, evaluated against the running version.
//!
//! What is **not** real, and is never claimed to be: downloading or
//! installing an update, update signing/verification, a release
//! server, or a background/periodic check. There is no default
//! endpoint — the project has no published release channel yet —
//! so out of the box every check returns
//! [`UpdateStatus::NotConfigured`] without touching the network.
//! The UI says exactly that instead of "you're up to date".
//!
//! To point the check at a manifest you host yourself, set
//! `BOC_UPDATE_URL` or `"update_url"` in `config.json` to an HTTPS
//! URL (plain HTTP is accepted only for localhost, for testing)
//! serving JSON like:
//!
//! ```json
//! { "version": "0.2.0", "notes": "…", "url": "https://…/releases/0.2.0",
//!   "published_at": "2026-12-17T00:00:00Z" }
//! ```
//!
//! `body`/`download_url`/`html_url`/`pub_date` are accepted as
//! aliases, as is a Tauri-updater-shaped manifest (its `platforms`
//! download URLs are ignored — this stub cannot install anything,
//! signed or otherwise). When a real updater lands it needs, at
//! minimum: a decided app name/identifier, a signing keypair with
//! the public key pinned in the app, signed artifacts per platform,
//! and a hosted manifest — see `docs/RELEASING.md`. Until then
//! `can_install` is always `false`.
//!
//! Round 239 adds OpenCode's `update` mode
//! (`"disable"` / `"notify"` / `"auto"`, default
//! `"notify"`, project values ignored) and the
//! legacy v1 `autoupdate` spelling (`true` /
//! `false` / `"notify"`), merged live from trusted
//! layers in `crate::merged_config`. `disable`
//! means no check and no network at all — even an
//! explicitly requested check reports `disabled`
//! instead of contacting the endpoint. `auto` is
//! honoured only as far as this build honestly
//! can: it checks and notifies like `notify`,
//! because automatic installation needs the
//! signing/release-channel decisions that are
//! still parked; the result message says so
//! instead of pretending an install happened.

use std::cmp::Ordering;
use std::time::Duration;

use serde::Serialize;

/// Version of this build (workspace `version` in Cargo.toml).
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Env var that overrides `config.json`'s `update_url`.
pub const UPDATE_URL_ENV: &str = "BOC_UPDATE_URL";

const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_MANIFEST_BYTES: usize = 256 * 1024;

/// A parsed `major.minor.patch[-prerelease][+build]` version.
/// Missing minor/patch default to 0; build metadata is ignored for
/// ordering, per semver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Vec<String>,
}

impl Version {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
        let (core, _build) = match raw.split_once('+') {
            Some((core, build)) if !build.is_empty() => (core, Some(build)),
            Some(_) => return None,
            None => (raw, None),
        };
        let (core, prerelease) = match core.split_once('-') {
            Some((core, pre)) => {
                if pre.is_empty()
                    || !pre.split('.').all(|id| {
                        !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    })
                {
                    return None;
                }
                (core, pre.split('.').map(str::to_string).collect())
            }
            None => (core, Vec::new()),
        };
        let mut parts = core.split('.');
        let major = parse_part(parts.next()?)?;
        let minor = match parts.next() {
            Some(p) => parse_part(p)?,
            None => 0,
        };
        let patch = match parts.next() {
            Some(p) => parse_part(p)?,
            None => 0,
        };
        if parts.next().is_some() {
            return None;
        }
        Some(Version {
            major,
            minor,
            patch,
            prerelease,
        })
    }
}

fn parse_part(part: &str) -> Option<u64> {
    if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(
                || match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater, // release > prerelease
                    (false, true) => Ordering::Less,
                    (false, false) => cmp_prerelease(&self.prerelease, &other.prerelease),
                },
            )
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn cmp_prerelease(a: &[String], b: &[String]) -> Ordering {
    for (x, y) in a.iter().zip(b.iter()) {
        let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(xn), Ok(yn)) => xn.cmp(&yn),
            (Ok(_), Err(_)) => Ordering::Less, // numeric < alphanumeric
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

/// The subset of an update manifest this stub understands.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateManifest {
    pub version: String,
    pub notes: Option<String>,
    /// Human-facing release page (never auto-downloaded).
    pub url: Option<String>,
    pub published_at: Option<String>,
}

pub fn parse_manifest(text: &str) -> Result<UpdateManifest, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("manifest is not valid JSON: {e}"))?;
    let obj = value
        .as_object()
        .ok_or_else(|| "manifest is not a JSON object".to_string())?;
    let version = obj
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "manifest has no \"version\" string".to_string())?;
    if Version::parse(version).is_none() {
        return Err(format!(
            "manifest version {version:?} is not a valid version"
        ));
    }
    let pick = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| obj.get(*k).and_then(|v| v.as_str()))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    Ok(UpdateManifest {
        version: version.to_string(),
        notes: pick(&["notes", "body"]),
        url: pick(&["url", "html_url", "download_url"]),
        published_at: pick(&["published_at", "pub_date"]),
    })
}

/// OpenCode `update` mode (round 239).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMode {
    /// Skip update checks entirely (no network).
    Disable,
    /// Check and show available updates (default).
    Notify,
    /// OpenCode: install automatically. Here:
    /// check + notify only — installation is not
    /// implemented (no signing/release channel).
    Auto,
}

impl UpdateMode {
    pub fn as_str(self) -> &'static str {
        match self {
            UpdateMode::Disable => "disable",
            UpdateMode::Notify => "notify",
            UpdateMode::Auto => "auto",
        }
    }
}

/// Effective `update`/`autoupdate` setting with
/// the layer that set it. `mode: None` = not
/// configured anywhere; the effective mode is
/// then OpenCode's default, `notify`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct UpdateSettings {
    pub mode: Option<UpdateMode>,
    pub source: Option<String>,
}

impl UpdateSettings {
    pub fn effective_mode(&self) -> UpdateMode {
        self.mode.unwrap_or(UpdateMode::Notify)
    }
    pub fn checks_enabled(&self) -> bool {
        self.effective_mode() != UpdateMode::Disable
    }
}

/// Parse one layer's `update` + legacy
/// `autoupdate` values (round 239). A usable
/// current-spelling `update` wins within the
/// layer; an unusable one warns by key only
/// (the value is never echoed — it could be a
/// secret pasted into the wrong field) and the
/// legacy spelling still applies. `autoupdate`:
/// `true` = auto, `false` = disable,
/// `"notify"` = notify.
pub fn parse_update_values(
    update: Option<&serde_json::Value>,
    autoupdate: Option<&serde_json::Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> UpdateSettings {
    let mut mode = None;
    if let Some(value) = autoupdate {
        mode = match value {
            serde_json::Value::Bool(true) => Some(UpdateMode::Auto),
            serde_json::Value::Bool(false) => Some(UpdateMode::Disable),
            serde_json::Value::String(text) if text.trim() == "notify" => Some(UpdateMode::Notify),
            _ => {
                warnings.push(
                    "autoupdate is not true, false or \"notify\" and was ignored".to_string(),
                );
                None
            }
        };
    }
    if let Some(value) = update {
        match value.as_str().map(str::trim) {
            Some("disable") => mode = Some(UpdateMode::Disable),
            Some("notify") => mode = Some(UpdateMode::Notify),
            Some("auto") => mode = Some(UpdateMode::Auto),
            _ => warnings.push(
                "update is not \"disable\", \"notify\" or \"auto\" and was ignored".to_string(),
            ),
        }
    }
    match mode {
        Some(mode) => UpdateSettings {
            mode: Some(mode),
            source: Some(source.to_string()),
        },
        None => UpdateSettings::default(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStatus {
    /// No endpoint configured — nothing was checked. This is the
    /// out-of-the-box state and must not be shown as "up to date".
    NotConfigured,
    UpToDate,
    UpdateAvailable,
    /// Endpoint configured but the check failed (network, HTTP
    /// status, bad manifest, invalid endpoint).
    CheckFailed,
    /// Round 239: `update: "disable"` (or legacy
    /// `autoupdate: false`) — no check was made and
    /// no network was touched.
    Disabled,
}

/// One check's outcome, shaped for the UI/CLI as-is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateCheck {
    pub status: UpdateStatus,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub notes: Option<String>,
    pub url: Option<String>,
    pub published_at: Option<String>,
    pub endpoint_configured: bool,
    /// Round 239: effective `update` mode
    /// (`disable`/`notify`/`auto`; `auto` still
    /// only checks + notifies here).
    pub mode: UpdateMode,
    /// Layer that set the mode, or `null` when it
    /// is the default (`notify`).
    pub mode_source: Option<String>,
    /// Always `false` in this stub: there is no installer, no
    /// signing key and no release channel yet.
    pub can_install: bool,
    /// Plain-language explanation, including the stub's limits.
    pub message: String,
}

const STUB_NOTE: &str =
    "Update download/install is not implemented yet (no signing key, no release channel) — this is a check only.";

fn base(status: UpdateStatus, current: &str, configured: bool, message: String) -> UpdateCheck {
    base_with_settings(
        status,
        current,
        configured,
        message,
        &UpdateSettings::default(),
    )
}

fn base_with_settings(
    status: UpdateStatus,
    current: &str,
    configured: bool,
    message: String,
    settings: &UpdateSettings,
) -> UpdateCheck {
    UpdateCheck {
        status,
        current_version: current.to_string(),
        latest_version: None,
        notes: None,
        url: None,
        published_at: None,
        endpoint_configured: configured,
        mode: settings.effective_mode(),
        mode_source: settings.source.clone(),
        can_install: false,
        message,
    }
}

/// Note appended when the mode is `auto`: the
/// check ran, but nothing was (or will be)
/// installed automatically by this build.
const AUTO_NOTE: &str = "update mode is \"auto\", but automatic installation is not implemented yet (no signing key, no release channel), so this behaved as \"notify\": check only, nothing downloaded or installed.";

/// Resolve the effective endpoint: `BOC_UPDATE_URL` wins over the
/// config value. Empty/placeholder values count as unconfigured.
pub fn resolve_endpoint(env_value: Option<String>, config_value: Option<&str>) -> Option<String> {
    let candidate = env_value
        .filter(|v| !v.trim().is_empty())
        .or_else(|| config_value.map(str::to_string))?;
    let candidate = candidate.trim().to_string();
    if candidate.is_empty()
        || candidate.contains("REPLACE")
        || candidate.contains("example.com")
        || candidate.contains("example.invalid")
    {
        return None;
    }
    Some(candidate)
}

/// Validate an endpoint before any network use: HTTPS with a host,
/// no embedded credentials; HTTP only for loopback (local testing).
pub fn validate_endpoint(endpoint: &str) -> Result<url::Url, String> {
    let parsed =
        url::Url::parse(endpoint).map_err(|e| format!("update URL is not a valid URL: {e}"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("update URL must not contain credentials".to_string());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "update URL has no host".to_string())?;
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if matches!(host, "localhost" | "127.0.0.1" | "::1") => Ok(parsed),
        "http" => Err(
            "update URL must use https (http is only allowed for localhost testing)".to_string(),
        ),
        other => Err(format!(
            "update URL scheme {other:?} is not allowed; use https"
        )),
    }
}

/// Compare a manifest against the running version. Pure — no I/O.
pub fn evaluate(current: &str, manifest: &UpdateManifest) -> UpdateCheck {
    let (Some(current_v), Some(latest_v)) =
        (Version::parse(current), Version::parse(&manifest.version))
    else {
        return base(
            UpdateStatus::CheckFailed,
            current,
            true,
            format!(
                "Could not compare versions (running {current:?}, manifest {:?}). {STUB_NOTE}",
                manifest.version
            ),
        );
    };
    let mut check = if latest_v > current_v {
        base(
            UpdateStatus::UpdateAvailable,
            current,
            true,
            format!(
                "Version {} is available (you run {current}). {STUB_NOTE}",
                manifest.version
            ),
        )
    } else {
        base(
            UpdateStatus::UpToDate,
            current,
            true,
            format!(
                "The configured manifest lists {}, which is not newer than {current}. {STUB_NOTE}",
                manifest.version
            ),
        )
    };
    check.latest_version = Some(manifest.version.clone());
    check.notes = manifest.notes.clone();
    check.url = manifest.url.clone();
    check.published_at = manifest.published_at.clone();
    check
}

/// Run one check. Never errors: every outcome is an [`UpdateCheck`]
/// the UI can show verbatim. With no endpoint this returns
/// `NotConfigured` immediately and makes no network request.
pub async fn check_for_updates(endpoint: Option<&str>, current: &str) -> UpdateCheck {
    check_for_updates_with_settings(endpoint, current, &UpdateSettings::default()).await
}

/// [`check_for_updates`] honouring the merged
/// `update`/`autoupdate` mode (round 239):
/// `disable` returns [`UpdateStatus::Disabled`]
/// before any endpoint validation or network;
/// `auto` checks and notifies, with the
/// no-install note in the message.
pub async fn check_for_updates_with_settings(
    endpoint: Option<&str>,
    current: &str,
    settings: &UpdateSettings,
) -> UpdateCheck {
    let auto_note = if settings.effective_mode() == UpdateMode::Auto {
        format!(" {AUTO_NOTE}")
    } else {
        String::new()
    };
    if !settings.checks_enabled() {
        return base_with_settings(
            UpdateStatus::Disabled,
            current,
            endpoint.map(str::trim).is_some_and(|e| !e.is_empty()),
            format!(
                "Update checks are disabled by config (update: \"disable\"{}) — nothing was checked and no network request was made; this does not mean {current} is the latest version. {STUB_NOTE}",
                settings
                    .source
                    .as_deref()
                    .map(|source| format!(", from {source}"))
                    .unwrap_or_default()
            ),
            settings,
        );
    }
    let Some(endpoint) = endpoint.map(str::trim).filter(|e| !e.is_empty()) else {
        return base_with_settings(
            UpdateStatus::NotConfigured,
            current,
            false,
            format!(
                "No update endpoint is configured, so nothing was checked — this does not mean {current} is the latest version. {STUB_NOTE} Set BOC_UPDATE_URL or \"update_url\" in config.json to a manifest you host to enable the check.{auto_note}"
            ),
            settings,
        );
    };
    let url = match validate_endpoint(endpoint) {
        Ok(url) => url,
        Err(message) => {
            return base_with_settings(
                UpdateStatus::CheckFailed,
                current,
                true,
                format!("{message}. {STUB_NOTE}{auto_note}"),
                settings,
            )
        }
    };
    let mut check = match fetch_manifest(&url).await {
        Ok(manifest) => evaluate(current, &manifest),
        Err(message) => base(
            UpdateStatus::CheckFailed,
            current,
            true,
            format!("Update check failed: {message}. {STUB_NOTE}"),
        ),
    };
    check.mode = settings.effective_mode();
    check.mode_source = settings.source.clone();
    if !auto_note.is_empty() {
        check.message.push_str(&auto_note);
    }
    check
}

async fn fetch_manifest(url: &url::Url) -> Result<UpdateManifest, String> {
    let client = reqwest::Client::builder()
        .timeout(CHECK_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(3))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(url.clone())
        .header("accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "manifest request returned HTTP {}",
            response.status()
        ));
    }
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if body.len() + chunk.len() > MAX_MANIFEST_BYTES {
            return Err(format!(
                "manifest exceeds the {MAX_MANIFEST_BYTES}-byte limit"
            ));
        }
        body.extend_from_slice(&chunk);
    }
    let text = String::from_utf8(body).map_err(|_| "manifest is not UTF-8".to_string())?;
    parse_manifest(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ordering() {
        let v = |s: &str| Version::parse(s).unwrap();
        assert!(v("0.2.0") > v("0.1.9"));
        assert!(v("1.0.0") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.2") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-alpha.1") < v("1.0.0-alpha.beta"));
        assert!(v("1.0.0-alpha") < v("1.0.0-alpha.1"));
        assert_eq!(v("v1.2"), v("1.2.0"));
        assert_eq!(v("1.2.3+build.9"), v("1.2.3"));
        assert!(Version::parse("").is_none());
        assert!(Version::parse("1.2.3.4").is_none());
        assert!(Version::parse("x.y.z").is_none());
        assert!(Version::parse("1.0.0-").is_none());
    }

    #[test]
    fn manifest_aliases_and_validation() {
        let m = parse_manifest(
            r#"{"version":"0.2.0","body":"notes here","html_url":"https://h/r","pub_date":"2026-12-17"}"#,
        )
        .unwrap();
        assert_eq!(m.notes.as_deref(), Some("notes here"));
        assert_eq!(m.url.as_deref(), Some("https://h/r"));
        // Tauri-updater shape: version/notes/pub_date read, platform
        // download URLs deliberately ignored.
        let m = parse_manifest(
            r#"{"version":"0.3.0","notes":"n","pub_date":"2026-12-17T00:00:00Z","platforms":{"windows-x86_64":{"url":"https://h/app.msi","signature":"…"}}}"#,
        )
        .unwrap();
        assert_eq!(m.version, "0.3.0");
        assert_eq!(m.url, None);
        assert!(parse_manifest("{}").is_err());
        assert!(parse_manifest(r#"{"version":"soon"}"#).is_err());
        assert!(parse_manifest("not json").is_err());
    }

    #[test]
    fn evaluate_available_and_up_to_date() {
        let manifest = parse_manifest(r#"{"version":"0.2.0","notes":"faster"}"#).unwrap();
        let check = evaluate("0.1.0", &manifest);
        assert_eq!(check.status, UpdateStatus::UpdateAvailable);
        assert_eq!(check.latest_version.as_deref(), Some("0.2.0"));
        assert!(!check.can_install);
        assert!(check.message.contains("not implemented"));

        let check = evaluate("0.2.0", &manifest);
        assert_eq!(check.status, UpdateStatus::UpToDate);
        let check = evaluate("0.3.0", &manifest);
        assert_eq!(check.status, UpdateStatus::UpToDate);
    }

    #[test]
    fn endpoint_resolution_and_validation() {
        assert_eq!(resolve_endpoint(None, None), None);
        assert_eq!(resolve_endpoint(Some("  ".into()), Some("")), None);
        assert_eq!(
            resolve_endpoint(None, Some("https://example.com/latest.json")),
            None,
            "placeholder hosts count as unconfigured"
        );
        assert_eq!(
            resolve_endpoint(
                Some("https://updates.test/latest.json".into()),
                Some("https://other.test/x.json")
            )
            .as_deref(),
            Some("https://updates.test/latest.json"),
            "env wins over config"
        );
        assert!(validate_endpoint("https://updates.test/latest.json").is_ok());
        assert!(validate_endpoint("http://localhost:8080/latest.json").is_ok());
        assert!(validate_endpoint("http://updates.test/latest.json").is_err());
        assert!(validate_endpoint("https://user:pass@updates.test/x").is_err());
        assert!(validate_endpoint("file:///etc/passwd").is_err());
        assert!(validate_endpoint("not a url").is_err());
    }

    #[tokio::test]
    async fn unconfigured_check_is_honest_and_offline() {
        let check = check_for_updates(None, CURRENT_VERSION).await;
        assert_eq!(check.status, UpdateStatus::NotConfigured);
        assert!(!check.endpoint_configured);
        assert!(!check.can_install);
        assert!(check.message.contains("nothing was checked"));
        assert!(check.message.contains("does not mean"));
    }

    #[tokio::test]
    async fn invalid_endpoint_fails_before_network() {
        // Non-loopback http is refused by validation, so this makes
        // no network request.
        let check = check_for_updates(Some("http://updates.test/latest.json"), "0.1.0").await;
        assert_eq!(check.status, UpdateStatus::CheckFailed);
        assert!(check.endpoint_configured);
        assert!(check.message.contains("https"));
    }

    #[test]
    fn update_mode_parse_current_wins_legacy_and_invalid_never_echoed() {
        // Round 239: current spelling, legacy
        // spelling, precedence, invalid values.
        let mut warnings = Vec::new();
        let s = parse_update_values(
            Some(&serde_json::json!("disable")),
            Some(&serde_json::json!(true)),
            "user",
            &mut warnings,
        );
        assert_eq!(
            s.mode,
            Some(UpdateMode::Disable),
            "update wins over autoupdate"
        );
        assert_eq!(s.source.as_deref(), Some("user"));
        assert!(!s.checks_enabled());
        assert!(warnings.is_empty());
        for (legacy, mode) in [
            (serde_json::json!(true), UpdateMode::Auto),
            (serde_json::json!(false), UpdateMode::Disable),
            (serde_json::json!("notify"), UpdateMode::Notify),
        ] {
            let s = parse_update_values(None, Some(&legacy), "global (opencode)", &mut warnings);
            assert_eq!(s.mode, Some(mode));
        }
        // Unusable current value warns by key only
        // and the legacy spelling still applies;
        // the secret-looking value never echoes.
        let s = parse_update_values(
            Some(&serde_json::json!("sekrit-value")),
            Some(&serde_json::json!(false)),
            "user",
            &mut warnings,
        );
        assert_eq!(s.mode, Some(UpdateMode::Disable));
        assert!(warnings.iter().any(|w| w.contains("update is not")));
        assert!(!warnings.join(" ").contains("sekrit"));
        let s = parse_update_values(
            None,
            Some(&serde_json::json!("sekrit-legacy")),
            "user",
            &mut warnings,
        );
        assert_eq!(s, UpdateSettings::default());
        assert!(!warnings.join(" ").contains("sekrit"));
        // Absent = OpenCode default notify.
        assert_eq!(
            UpdateSettings::default().effective_mode(),
            UpdateMode::Notify
        );
        assert!(UpdateSettings::default().checks_enabled());
    }

    #[tokio::test]
    async fn disabled_mode_makes_no_check_and_auto_only_notifies() {
        // Round 239: disable wins before endpoint
        // validation/network — a non-loopback http
        // endpoint would fail validation if the
        // check ran, so Disabled proves it did not.
        let disabled = UpdateSettings {
            mode: Some(UpdateMode::Disable),
            source: Some("user".to_string()),
        };
        let check = check_for_updates_with_settings(
            Some("http://updates.test/latest.json"),
            "0.1.0",
            &disabled,
        )
        .await;
        assert_eq!(check.status, UpdateStatus::Disabled);
        assert_eq!(check.mode, UpdateMode::Disable);
        assert_eq!(check.mode_source.as_deref(), Some("user"));
        assert!(check.endpoint_configured);
        assert!(!check.can_install);
        assert!(check.message.contains("no network request was made"));
        // Auto with no endpoint: honest not-configured
        // plus the no-install note; never installs.
        let auto = UpdateSettings {
            mode: Some(UpdateMode::Auto),
            source: Some("global (opencode)".to_string()),
        };
        let check = check_for_updates_with_settings(None, "0.1.0", &auto).await;
        assert_eq!(check.status, UpdateStatus::NotConfigured);
        assert_eq!(check.mode, UpdateMode::Auto);
        assert!(!check.can_install);
        assert!(check
            .message
            .contains("automatic installation is not implemented"));
        assert!(check.message.contains("nothing downloaded or installed"));
    }
}
