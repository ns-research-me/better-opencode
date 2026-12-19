//! Provider authentication status (round 356, parity row 39).
//!
//! OpenCode's `opencode auth list` (alias `ls`) lists the
//! authenticated providers from its credentials file, and
//! `opencode auth logout` clears a provider from that file
//! (public CLI documentation, page text read 2026-12-18).
//! Here credentials live in three places, checked in the
//! same order a chat turn resolves its key: a named
//! environment variable, the OS keyring (where Settings
//! saves keys), then a literal key in the user's own
//! config. This module reports **presence and source
//! only** — a key value is never returned, stored in a
//! status, or formatted into a label, and an invalid
//! configured env-var name (which may be a key pasted into
//! the wrong field) is neither looked up nor named.
//!
//! Honest limits: `auth login` is not built (interactive
//! secret entry and subscription/OAuth provider flows stay
//! parked; keys are added in Settings, by environment
//! variable, or in config), and logout clears only the OS
//! keyring entry — an environment variable or a literal
//! config key still authenticates the provider afterwards
//! and is named as such, never silently left behind. A
//! keyring that cannot be read reports `unknown`, never
//! `absent`: a key saved in Settings must not read as
//! logged out just because this terminal cannot open the
//! keyring.

use crate::config::AppConfig;
use crate::provider::{resolved_providers, ResolvedProvider};

/// Whether the OS keyring holds a non-empty key for a
/// provider, as far as this process can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyringPresence {
    Present,
    Absent,
    /// The keyring could not be read here; presence is
    /// genuinely unknown, not absent.
    Unknown,
}

/// The source a chat turn would take its key from, in
/// resolution order, or why there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthKeySource {
    /// First set non-empty variable in the chain; the
    /// name only, never the value.
    Env(String),
    Keyring,
    ConfigLiteral,
    /// No env/config key and the keyring read cleanly
    /// with no entry.
    None,
    /// No env/config key and the keyring could not be
    /// read, so a saved key may exist unseen.
    Unknown,
}

impl AuthKeySource {
    /// Stable machine label for JSON surfaces.
    pub fn label(&self) -> &'static str {
        match self {
            AuthKeySource::Env(_) => "env",
            AuthKeySource::Keyring => "keyring",
            AuthKeySource::ConfigLiteral => "config",
            AuthKeySource::None => "none",
            AuthKeySource::Unknown => "unknown",
        }
    }

    /// Human label naming the source, never a value.
    pub fn describe(&self) -> String {
        match self {
            AuthKeySource::Env(name) => format!("env {name}"),
            AuthKeySource::Keyring => "OS keyring".to_string(),
            AuthKeySource::ConfigLiteral => "literal key in config.json".to_string(),
            AuthKeySource::None => "none found".to_string(),
            AuthKeySource::Unknown => {
                "unknown (OS keyring unavailable here; no env/config key)".to_string()
            }
        }
    }
}

/// One provider's authentication status. Presence and
/// source labels only; no key value ever lands here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderAuthStatus {
    pub provider_id: String,
    pub name: String,
    pub configured: bool,
    pub config_only: bool,
    /// False when config disables the provider
    /// (`disabled_providers`, an `enabled_providers`
    /// allowlist, or a `provider.use` policy): a key may
    /// be present, but the provider is never contacted.
    pub enabled: bool,
    pub disabled_reason: Option<String>,
    /// Valid credential variable names in declared order
    /// (names only; an invalid configured name is dropped
    /// un-echoed, as everywhere else).
    pub env_chain: Vec<String>,
    /// First set non-empty variable in the chain.
    pub env_var: Option<String>,
    pub keyring: KeyringPresence,
    pub config_literal: bool,
    pub source: AuthKeySource,
}

impl ProviderAuthStatus {
    /// `Some(true)` a key is present, `Some(false)` none
    /// is, `None` the keyring could not be checked and no
    /// env/config key covers it.
    pub fn authenticated(&self) -> Option<bool> {
        match self.source {
            AuthKeySource::Env(_) | AuthKeySource::Keyring | AuthKeySource::ConfigLiteral => {
                Some(true)
            }
            AuthKeySource::None => Some(false),
            AuthKeySource::Unknown => None,
        }
    }

    /// Other present sources behind the primary one, in
    /// resolution order — what would still authenticate
    /// this provider if the primary source went away
    /// (the logout warning surface).
    pub fn also_present(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !matches!(self.source, AuthKeySource::Env(_)) {
            if let Some(name) = &self.env_var {
                out.push(format!("env {name}"));
            }
        }
        if self.source != AuthKeySource::Keyring && self.keyring == KeyringPresence::Present {
            out.push("OS keyring".to_string());
        }
        if self.source != AuthKeySource::ConfigLiteral && self.config_literal {
            out.push("literal key in config.json".to_string());
        }
        out
    }
}

/// Status for one resolved provider. `env` and `keyring`
/// are injected so tests never touch the process
/// environment or a real keyring; the keyring closure
/// answers presence only.
pub fn provider_auth_status(
    config: &AppConfig,
    resolved: &ResolvedProvider,
    env: &dyn Fn(&str) -> Option<String>,
    keyring: &dyn Fn(&str) -> anyhow::Result<bool>,
) -> ProviderAuthStatus {
    let env_chain: Vec<String> = resolved
        .preset
        .api_key_env_chain()
        .into_iter()
        .map(str::to_string)
        .collect();
    let env_var = env_chain
        .iter()
        .find(|name| env(name).is_some_and(|value| !value.trim().is_empty()))
        .cloned();
    let keyring_presence = match keyring(&resolved.preset.id) {
        Ok(true) => KeyringPresence::Present,
        Ok(false) => KeyringPresence::Absent,
        Err(_) => KeyringPresence::Unknown,
    };
    let config_literal = resolved.literal_api_key.is_some();
    let source = if let Some(name) = &env_var {
        AuthKeySource::Env(name.clone())
    } else if keyring_presence == KeyringPresence::Present {
        AuthKeySource::Keyring
    } else if config_literal {
        AuthKeySource::ConfigLiteral
    } else if keyring_presence == KeyringPresence::Unknown {
        AuthKeySource::Unknown
    } else {
        AuthKeySource::None
    };
    ProviderAuthStatus {
        provider_id: resolved.preset.id.clone(),
        name: resolved.preset.name.clone(),
        configured: resolved.configured,
        config_only: resolved.config_only,
        enabled: config.provider_enabled(&resolved.preset.id),
        disabled_reason: config.provider_disabled_reason(&resolved.preset.id),
        env_chain,
        env_var,
        keyring: keyring_presence,
        config_literal,
        source,
    }
}

/// Status for every resolvable provider, in picker order
/// (built-ins, then config-only providers).
pub fn auth_statuses(
    config: &AppConfig,
    env: &dyn Fn(&str) -> Option<String>,
    keyring: &dyn Fn(&str) -> anyhow::Result<bool>,
) -> Vec<ProviderAuthStatus> {
    resolved_providers(config)
        .iter()
        .map(|resolved| provider_auth_status(config, resolved, env, keyring))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProviderConfig;

    fn config_with_acme() -> AppConfig {
        let mut config = AppConfig::default();
        config.providers.push(ProviderConfig {
            id: "acme".to_string(),
            name: Some("Acme".to_string()),
            base_url: Some("https://acme.example/v1".to_string()),
            api_key_env: Some("ACME_API_KEY".to_string()),
            api_key: Some("literal-secret-value".to_string()),
            models: vec!["acme-1".to_string()],
            ..Default::default()
        });
        config
    }

    fn acme(statuses: &[ProviderAuthStatus]) -> &ProviderAuthStatus {
        statuses
            .iter()
            .find(|s| s.provider_id == "acme")
            .expect("acme resolvable")
    }

    #[test]
    fn resolution_order_env_then_keyring_then_config() {
        let config = config_with_acme();
        // Env wins over keyring and literal; both are
        // still named as also present (logout honesty).
        let statuses = auth_statuses(
            &config,
            &|name| (name == "ACME_API_KEY").then(|| " env-secret ".to_string()),
            &|_| Ok(true),
        );
        let status = acme(&statuses);
        assert_eq!(status.source, AuthKeySource::Env("ACME_API_KEY".into()));
        assert_eq!(status.authenticated(), Some(true));
        assert_eq!(
            status.also_present(),
            vec![
                "OS keyring".to_string(),
                "literal key in config.json".to_string()
            ]
        );
        let debug = format!("{status:?}");
        assert!(!debug.contains("env-secret"), "{debug}");
        assert!(!debug.contains("literal-secret-value"), "{debug}");

        // Blank env falls through to the keyring.
        let statuses = auth_statuses(
            &config,
            &|_| Some("   ".to_string()),
            &|id| Ok(id == "acme"),
        );
        let status = acme(&statuses);
        assert_eq!(status.source, AuthKeySource::Keyring);
        assert_eq!(
            status.also_present(),
            vec!["literal key in config.json".to_string()]
        );

        // No env, no keyring entry: the literal key.
        let statuses = auth_statuses(&config, &|_| None, &|_| Ok(false));
        let status = acme(&statuses);
        assert_eq!(status.source, AuthKeySource::ConfigLiteral);
        assert!(status.also_present().is_empty());
    }

    #[test]
    fn unreadable_keyring_is_unknown_never_absent() {
        let mut config = config_with_acme();
        config.providers[0].api_key = None;
        let statuses = auth_statuses(&config, &|_| None, &|_| {
            anyhow::bail!("keyring unavailable")
        });
        let status = acme(&statuses);
        assert_eq!(status.keyring, KeyringPresence::Unknown);
        assert_eq!(status.source, AuthKeySource::Unknown);
        assert_eq!(status.authenticated(), None);
        // An env key still authenticates even when the
        // keyring cannot be read.
        let statuses = auth_statuses(
            &config,
            &|name| (name == "ACME_API_KEY").then(|| "k".to_string()),
            &|_| anyhow::bail!("keyring unavailable"),
        );
        assert_eq!(acme(&statuses).authenticated(), Some(true));
        // Clean keyring, nothing anywhere: none.
        let statuses = auth_statuses(&config, &|_| None, &|_| Ok(false));
        let status = acme(&statuses);
        assert_eq!(status.source, AuthKeySource::None);
        assert_eq!(status.authenticated(), Some(false));
    }

    #[test]
    fn disabled_provider_keeps_key_status_and_reason() {
        let mut config = config_with_acme();
        config.disabled_providers.push("acme".to_string());
        let statuses = auth_statuses(&config, &|_| None, &|_| Ok(false));
        let status = acme(&statuses);
        assert!(!status.enabled);
        assert!(status
            .disabled_reason
            .as_deref()
            .is_some_and(|r| r.contains("disabled_providers")));
        assert_eq!(status.authenticated(), Some(true));
    }

    #[test]
    fn experiential_chain_is_the_exact_preset_variable() {
        let config = AppConfig::default();
        let statuses = auth_statuses(&config, &|_| None, &|_| Ok(false));
        let el = statuses
            .iter()
            .find(|s| s.provider_id == crate::provider::EXPERIENTIAL_LABS_PRESET_ID)
            .expect("experiential preset resolvable");
        assert_eq!(el.env_chain, vec!["EXPERIENTIAL_LABS_API_KEY".to_string()]);
        assert_eq!(el.source, AuthKeySource::None);
    }
}
