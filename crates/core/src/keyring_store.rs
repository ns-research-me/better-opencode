//! Secret storage: OS keyring first, clearly-labelled in-memory
//! fallback for tests/headless runs. **Never plaintext on disk.**
//!
//! [`OsKeyringStore`] uses the platform credential store via the
//! `keyring` crate: macOS Keychain, Windows Credential Manager, and
//! the Secret Service (gnome-keyring/kwallet) on Linux. It builds and
//! runs on headless Linux too — but with no Secret Service on the
//! session bus its operations fail, which is exactly what
//! [`open_secret_store`] probes for.
//!
//! [`InMemorySecretStore`] is the fallback: process-local only,
//! secrets are lost on exit. It exists for tests and headless runs
//! and is labelled as such everywhere (`is_persistent() == false`,
//! [`SecretStore::backend_label`], and [`OpenedStore::warning`]) so a
//! UI can never silently present it as durable storage. There is
//! deliberately **no file-backed plaintext fallback**.
//!
//! Callers store: MCP OAuth tokens ([`StoredTokens`] JSON), any
//! server-issued OAuth client secret, and provider API keys. Config
//! files hold only non-secret identifiers (client_id, issuer, scopes).

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use anyhow::{bail, Context, Result};

use crate::oauth::StoredTokens;

/// Keyring "service" name for everything this app stores.
pub const SERVICE: &str = "better-opencode";

/// A place secrets can live. Implementations must never log values.
pub trait SecretStore: Send + Sync {
    fn set(&self, service: &str, account: &str, secret: &str) -> Result<()>;
    /// `Ok(None)` when no such entry exists.
    fn get(&self, service: &str, account: &str) -> Result<Option<String>>;
    /// Deleting a missing entry is success.
    fn delete(&self, service: &str, account: &str) -> Result<()>;
    /// Human label naming the backend and its durability.
    fn backend_label(&self) -> &'static str;
    /// True only if secrets survive process exit (OS keyring).
    fn is_persistent(&self) -> bool;
}

fn validate_names(service: &str, account: &str) -> Result<()> {
    for (what, value) in [("service", service), ("account", account)] {
        if value.is_empty() || value.chars().any(|c| c.is_control()) {
            bail!("invalid keyring {what} name: {value:?}");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// OS keyring
// ---------------------------------------------------------------------------

/// Platform credential store (Keychain / Credential Manager /
/// Secret Service) via the `keyring` crate.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsKeyringStore;

impl OsKeyringStore {
    fn entry(service: &str, account: &str) -> Result<keyring::Entry> {
        validate_names(service, account)?;
        keyring::Entry::new(service, account)
            .with_context(|| format!("opening OS keyring entry {service}/{account}"))
    }

    /// Probe whether the OS keyring actually works right now (store
    /// initialisation + a read of a never-written probe account).
    /// Headless Linux without a Secret Service fails here.
    pub fn probe() -> Result<()> {
        if let Err(e) = keyring::Entry::store_status() {
            bail!("OS keyring unavailable: {e}");
        }
        match Self::entry(SERVICE, "__boc_probe__")?.get_password() {
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => bail!("OS keyring unavailable: {e}"),
        }
    }
}

impl SecretStore for OsKeyringStore {
    fn set(&self, service: &str, account: &str, secret: &str) -> Result<()> {
        Self::entry(service, account)?
            .set_password(secret)
            .with_context(|| format!("storing secret in OS keyring ({service}/{account})"))
    }

    fn get(&self, service: &str, account: &str) -> Result<Option<String>> {
        match Self::entry(service, account)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e).with_context(|| format!("reading OS keyring ({service}/{account})")),
        }
    }

    fn delete(&self, service: &str, account: &str) -> Result<()> {
        match Self::entry(service, account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => {
                Err(e).with_context(|| format!("deleting OS keyring entry ({service}/{account})"))
            }
        }
    }

    fn backend_label(&self) -> &'static str {
        "OS keyring (persistent)"
    }

    fn is_persistent(&self) -> bool {
        true
    }
}

// ---------------------------------------------------------------------------
// In-memory fallback (tests / headless) — NOT persistent, labelled so
// ---------------------------------------------------------------------------

/// Process-local secret store. **Secrets are lost when the process
/// exits.** For tests and headless runs only; never present this to a
/// user as saved credentials.
#[derive(Default)]
pub struct InMemorySecretStore {
    entries: Mutex<HashMap<(String, String), String>>,
}

impl InMemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl fmt::Debug for InMemorySecretStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.entries.lock().map(|m| m.len()).unwrap_or(0);
        f.debug_struct("InMemorySecretStore")
            .field("entries", &count)
            .field("persistent", &false)
            .finish()
    }
}

impl SecretStore for InMemorySecretStore {
    fn set(&self, service: &str, account: &str, secret: &str) -> Result<()> {
        validate_names(service, account)?;
        self.entries
            .lock()
            .expect("in-memory store lock poisoned")
            .insert((service.into(), account.into()), secret.into());
        Ok(())
    }

    fn get(&self, service: &str, account: &str) -> Result<Option<String>> {
        validate_names(service, account)?;
        Ok(self
            .entries
            .lock()
            .expect("in-memory store lock poisoned")
            .get(&(service.into(), account.into()))
            .cloned())
    }

    fn delete(&self, service: &str, account: &str) -> Result<()> {
        validate_names(service, account)?;
        self.entries
            .lock()
            .expect("in-memory store lock poisoned")
            .remove(&(service.into(), account.into()));
        Ok(())
    }

    fn backend_label(&self) -> &'static str {
        "IN-MEMORY ONLY (not persistent — secrets lost on exit)"
    }

    fn is_persistent(&self) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// Opening the default store
// ---------------------------------------------------------------------------

/// Result of [`open_secret_store`]: the store plus, when the fallback
/// was used, a warning the UI must surface.
pub struct OpenedStore {
    pub store: Box<dyn SecretStore>,
    /// `Some(..)` iff the in-memory fallback is in use.
    pub warning: Option<String>,
}

impl fmt::Debug for OpenedStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenedStore")
            .field("backend", &self.store.backend_label())
            .field("persistent", &self.store.is_persistent())
            .field("warning", &self.warning)
            .finish()
    }
}

/// Open the OS keyring if it works. If it doesn't (headless Linux, no
/// Secret Service, locked keychain, …) and
/// `allow_in_memory_fallback` is set, return the in-memory store with
/// a warning; otherwise return the probe error. Never falls back to
/// plaintext files.
pub fn open_secret_store(allow_in_memory_fallback: bool) -> Result<OpenedStore> {
    match OsKeyringStore::probe() {
        Ok(()) => Ok(OpenedStore {
            store: Box::new(OsKeyringStore),
            warning: None,
        }),
        Err(e) if allow_in_memory_fallback => Ok(OpenedStore {
            store: Box::new(InMemorySecretStore::new()),
            warning: Some(format!(
                "OS keyring unavailable ({e:#}); using IN-MEMORY secret storage — \
                 sign-ins and API keys will NOT be saved and are lost when the app exits."
            )),
        }),
        Err(e) => Err(e),
    }
}

// ---------------------------------------------------------------------------
// Typed helpers + account naming
// ---------------------------------------------------------------------------

/// Keyring account for an MCP server's OAuth tokens.
pub fn mcp_tokens_account(server_id: &str) -> String {
    format!("mcp:{server_id}:oauth-tokens")
}

/// Keyring account for a server-issued OAuth client secret (only when
/// dynamic registration issued one; public clients normally have none).
pub fn mcp_client_secret_account(server_id: &str) -> String {
    format!("mcp:{server_id}:oauth-client-secret")
}

/// Keyring account for a model provider's API key.
pub fn provider_api_key_account(provider_id: &str) -> String {
    format!("provider:{provider_id}:api-key")
}

pub fn store_mcp_tokens(
    store: &dyn SecretStore,
    server_id: &str,
    tokens: &StoredTokens,
) -> Result<()> {
    let json = serde_json::to_string(tokens).context("serializing OAuth tokens")?;
    store.set(SERVICE, &mcp_tokens_account(server_id), &json)
}

pub fn load_mcp_tokens(store: &dyn SecretStore, server_id: &str) -> Result<Option<StoredTokens>> {
    match store.get(SERVICE, &mcp_tokens_account(server_id))? {
        Some(json) => Ok(Some(serde_json::from_str(&json).with_context(|| {
            format!("stored OAuth tokens for {server_id} are corrupt")
        })?)),
        None => Ok(None),
    }
}

/// Whether any sign-in material (OAuth tokens or a client
/// secret) is stored for a server — presence only, values are
/// never parsed or returned, so even corrupt tokens count (and
/// can still be deleted). Round 55: `boc mcp remove
/// --forget-sign-in` reports honestly whether there was a
/// sign-in to forget.
pub fn has_mcp_sign_in(store: &dyn SecretStore, server_id: &str) -> Result<bool> {
    Ok(store
        .get(SERVICE, &mcp_tokens_account(server_id))?
        .is_some()
        || store
            .get(SERVICE, &mcp_client_secret_account(server_id))?
            .is_some())
}

pub fn delete_mcp_tokens(store: &dyn SecretStore, server_id: &str) -> Result<()> {
    store.delete(SERVICE, &mcp_tokens_account(server_id))?;
    store.delete(SERVICE, &mcp_client_secret_account(server_id))
}

pub fn store_mcp_client_secret(
    store: &dyn SecretStore,
    server_id: &str,
    secret: &str,
) -> Result<()> {
    store.set(SERVICE, &mcp_client_secret_account(server_id), secret)
}

pub fn load_mcp_client_secret(store: &dyn SecretStore, server_id: &str) -> Result<Option<String>> {
    store.get(SERVICE, &mcp_client_secret_account(server_id))
}

pub fn store_provider_api_key(
    store: &dyn SecretStore,
    provider_id: &str,
    api_key: &str,
) -> Result<()> {
    store.set(SERVICE, &provider_api_key_account(provider_id), api_key)
}

pub fn load_provider_api_key(store: &dyn SecretStore, provider_id: &str) -> Result<Option<String>> {
    store.get(SERVICE, &provider_api_key_account(provider_id))
}

pub fn delete_provider_api_key(store: &dyn SecretStore, provider_id: &str) -> Result<()> {
    store.delete(SERVICE, &provider_api_key_account(provider_id))
}

/// Whether a non-empty provider API key is stored —
/// presence only, the value is read, checked and dropped,
/// never returned (round 356, `boc auth list`). An empty
/// or whitespace entry counts as absent, matching key
/// resolution at chat time; an unreadable keyring is an
/// error, so callers report `unknown`, never `absent`.
pub fn has_provider_api_key(store: &dyn SecretStore, provider_id: &str) -> Result<bool> {
    Ok(load_provider_api_key(store, provider_id)?.is_some_and(|key| !key.trim().is_empty()))
}

/// Round 356 (`boc auth logout --yes`): delete the stored
/// provider API key, reporting whether one existed. The
/// presence check runs first, so an unreadable keyring
/// errors before anything is deleted and never reads as
/// a successful logout; environment variables and literal
/// config keys are not touched here (the caller names
/// them as still authenticating).
pub fn logout_provider_api_key(store: &dyn SecretStore, provider_id: &str) -> Result<bool> {
    if !has_provider_api_key(store, provider_id)? {
        return Ok(false);
    }
    delete_provider_api_key(store, provider_id)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tokens() -> StoredTokens {
        StoredTokens {
            access_token: "access-123".into(),
            refresh_token: Some("refresh-456".into()),
            token_type: "Bearer".into(),
            scope: Some("read".into()),
            expires_at_unix: Some(1_900_000_000),
        }
    }

    #[test]
    fn in_memory_crud_and_labelling() {
        let store = InMemorySecretStore::new();
        assert!(!store.is_persistent());
        assert!(store.backend_label().contains("IN-MEMORY"));
        assert!(store.backend_label().contains("not persistent"));

        assert_eq!(store.get(SERVICE, "a").unwrap(), None);
        store.set(SERVICE, "a", "s3cr3t").unwrap();
        assert_eq!(store.get(SERVICE, "a").unwrap().as_deref(), Some("s3cr3t"));
        // Service namespacing.
        assert_eq!(store.get("other", "a").unwrap(), None);
        store.set(SERVICE, "a", "rotated").unwrap();
        assert_eq!(store.get(SERVICE, "a").unwrap().as_deref(), Some("rotated"));
        store.delete(SERVICE, "a").unwrap();
        assert_eq!(store.get(SERVICE, "a").unwrap(), None);
        store.delete(SERVICE, "a").unwrap(); // missing delete is ok
                                             // Debug must not leak values.
        store.set(SERVICE, "b", "hunter2").unwrap();
        assert!(!format!("{store:?}").contains("hunter2"));
        // Invalid names rejected.
        assert!(store.set("", "a", "x").is_err());
        assert!(store.set(SERVICE, "a\nb", "x").is_err());
    }

    #[test]
    fn typed_helpers_round_trip() {
        let store = InMemorySecretStore::new();
        assert_eq!(load_mcp_tokens(&store, "github").unwrap(), None);

        // Sign-in presence (round 55): absent, then present via
        // tokens, then via client secret alone, then gone.
        assert!(!has_mcp_sign_in(&store, "github").unwrap());
        store_mcp_tokens(&store, "github", &sample_tokens()).unwrap();
        assert!(has_mcp_sign_in(&store, "github").unwrap());
        let loaded = load_mcp_tokens(&store, "github").unwrap().unwrap();
        assert_eq!(loaded, sample_tokens());
        assert_eq!(mcp_tokens_account("github"), "mcp:github:oauth-tokens");

        store_mcp_client_secret(&store, "github", "issued-secret").unwrap();
        assert_eq!(
            load_mcp_client_secret(&store, "github").unwrap().as_deref(),
            Some("issued-secret")
        );
        // Deleting tokens also removes the client secret.
        delete_mcp_tokens(&store, "github").unwrap();
        assert_eq!(load_mcp_tokens(&store, "github").unwrap(), None);
        assert_eq!(load_mcp_client_secret(&store, "github").unwrap(), None);
        assert!(!has_mcp_sign_in(&store, "github").unwrap());
        // Corrupt stored tokens still count as a sign-in to
        // forget (presence only, never parsed).
        store
            .set(SERVICE, &mcp_tokens_account("github"), "not-json")
            .unwrap();
        assert!(has_mcp_sign_in(&store, "github").unwrap());
        delete_mcp_tokens(&store, "github").unwrap();
        assert!(!has_mcp_sign_in(&store, "github").unwrap());

        store_provider_api_key(&store, "openai", "sk-test").unwrap();
        assert_eq!(
            load_provider_api_key(&store, "openai").unwrap().as_deref(),
            Some("sk-test")
        );
        delete_provider_api_key(&store, "openai").unwrap();
        assert_eq!(load_provider_api_key(&store, "openai").unwrap(), None);
    }

    #[test]
    fn provider_key_presence_and_logout() {
        // Round 356: presence only (empty counts absent),
        // logout reports whether an entry existed and
        // leaves other providers alone.
        let store = InMemorySecretStore::new();
        assert!(!has_provider_api_key(&store, "acme").unwrap());
        assert!(!logout_provider_api_key(&store, "acme").unwrap());
        store_provider_api_key(&store, "acme", "  ").unwrap();
        assert!(!has_provider_api_key(&store, "acme").unwrap());
        store_provider_api_key(&store, "acme", "acme-secret").unwrap();
        store_provider_api_key(&store, "beta", "beta-secret").unwrap();
        assert!(has_provider_api_key(&store, "acme").unwrap());
        assert!(logout_provider_api_key(&store, "acme").unwrap());
        assert!(!has_provider_api_key(&store, "acme").unwrap());
        assert!(has_provider_api_key(&store, "beta").unwrap());
        assert!(!logout_provider_api_key(&store, "acme").unwrap());
    }

    #[test]
    fn corrupt_stored_tokens_error_without_leaking() {
        let store = InMemorySecretStore::new();
        store
            .set(SERVICE, &mcp_tokens_account("x"), "{not json")
            .unwrap();
        let err = load_mcp_tokens(&store, "x").unwrap_err();
        assert!(err.to_string().contains("corrupt"), "{err}");
    }

    #[test]
    fn open_secret_store_is_honest_about_backend() {
        // On this headless VM there is no Secret Service, so the
        // fallback (with warning) is expected; on a desktop the OS
        // keyring may answer. Either way the labelling must match.
        let opened = open_secret_store(true).unwrap();
        if opened.store.is_persistent() {
            assert!(opened.warning.is_none());
            assert!(opened.store.backend_label().contains("OS keyring"));
        } else {
            let warning = opened.warning.expect("fallback must carry a warning");
            assert!(warning.contains("IN-MEMORY"), "{warning}");
            assert!(warning.contains("NOT be saved"), "{warning}");
            // And it works as a store.
            opened.store.set(SERVICE, "probe-test", "v").unwrap();
            assert_eq!(
                opened.store.get(SERVICE, "probe-test").unwrap().as_deref(),
                Some("v")
            );
        }
        // Strict mode: either a real keyring, or an error — never a
        // silent in-memory store.
        if let Ok(opened) = open_secret_store(false) {
            assert!(opened.store.is_persistent());
        }
    }
}
