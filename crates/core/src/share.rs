//! Local-first session sharing (round 370): the smallest of
//! OpenCode's four missing big builds, built without the
//! hosted service OpenCode's version depends on.
//!
//! OpenCode's share creates a public `opncd.ai/s/<id>` URL and
//! syncs the conversation to its servers, with `share` config
//! modes `manual` (default), `auto` and `disabled`, plus
//! `/share` and `/unshare`. There is no Better OpenCode server,
//! account or publishing approval, so this module must not fake
//! one. Instead a share is a **self-contained bundle**: one JSON
//! envelope (`better-opencode-share`, version 1) carrying the
//! redacted transcript, handed over as a file or, when small
//! enough, as a `boc-share:v1:<base64url>` link that contains
//! the whole bundle. Nothing is uploaded, synced or contacted;
//! anyone holding the link/file holds the transcript, exactly
//! like anyone holding an OpenCode share URL — which is why
//! redaction is the default, not an option:
//!
//! - system messages, reasoning/thinking, image data, the
//!   stored session summary, pin/archive state, the parent/
//!   agent labels and the project/worktree binding never enter
//!   the bundle (counts are reported, contents are not);
//! - known secret shapes (private-key blocks, bearer tokens,
//!   provider/API tokens, JWTs, URL credentials and
//!   `key = value` / `"password": "value"` assignments) are
//!   replaced with `[redacted]` in the title, message and tool
//!   text, tool arguments (secret-named keys wholesale) and
//!   task contents, and home-directory paths collapse to `~/`;
//! - the payload is checksummed (SHA-256) and re-validated on
//!   open/import through the session-export importer, then
//!   re-redacted, so a hand-crafted bundle cannot smuggle a
//!   system message, a project binding, image data or a known
//!   secret shape past the share path.
//!
//! Creation registers the share in the local library
//! (`session_shares`), which is what makes `boc share list` and
//! `boc share unshare` real: unsharing revokes the share id in
//! this library, and this app then refuses to open or import
//! that share. It cannot recall copies already handed out —
//! there is no server to delete from — and every surface says
//! so instead of pretending otherwise.
//!
//! `share: "disabled"` in any config layer refuses creation
//! (a project checkout can enforce it for the team, as in
//! OpenCode; no later layer loosens a project disable).
//! `share: "auto"` is recognised and reported, but automatic
//! sharing is not applied: auto in OpenCode means syncing every
//! new conversation to a hosted service, and inventing local
//! files nobody asked for would be a fake. Manual local shares
//! still work under `auto`.

use std::sync::OnceLock;

use anyhow::Result;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::export::{
    import_session_with_binding_options, parse_session_export, ImportAttempt, ImportBinding,
    ImportedSession, EXPORT_FORMAT, EXPORT_VERSION,
};
use crate::sessions::{SessionShareRecord, SessionStore};
use crate::types::{Message, Role};

/// Envelope marker written by [`create_share`].
pub const SHARE_FORMAT: &str = "better-opencode-share";
/// Envelope version written and accepted by this build.
pub const SHARE_VERSION: u64 = 1;
/// Link prefix: the whole bundle follows, base64url-encoded.
pub const SHARE_LINK_PREFIX: &str = "boc-share:v1:";
/// Largest share link this build will mint (chars). Past this a
/// link stops being pasteable in practice; the bundle file is
/// the route and creation says so.
pub const MAX_SHARE_LINK_CHARS: usize = 256 * 1024;
/// Largest bundle accepted on open/import (bytes), and the
/// largest bundle creation will mint.
pub const MAX_SHARE_BUNDLE_BYTES: usize = 16 * 1024 * 1024;
/// Largest link text accepted on open/import (chars), before
/// decoding. Generous over [`MAX_SHARE_LINK_CHARS`] so a link
/// minted by a future build with a higher cap still opens,
/// bounded so a paste cannot be unbounded work.
pub const MAX_SHARE_LINK_INPUT_CHARS: usize = 2 * 1024 * 1024;

/// OpenCode's `share` config modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ShareMode {
    /// Share only when asked (OpenCode's default).
    #[default]
    Manual,
    /// Recognised, not applied: no hosted sync exists here.
    Auto,
    /// Sharing refused entirely.
    Disabled,
}

impl ShareMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ShareMode::Manual => "manual",
            ShareMode::Auto => "auto",
            ShareMode::Disabled => "disabled",
        }
    }
}

/// Effective `share` setting with the layer that set it.
/// `mode: None` = not configured anywhere; the effective mode
/// is then OpenCode's default, `manual`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct ShareSettings {
    pub mode: Option<ShareMode>,
    pub source: Option<String>,
    /// A project layer set `disabled`: no trusted/user layer
    /// may loosen it (the team-enforcement case). Not part of
    /// the reported summary shape.
    #[serde(skip)]
    pub disabled_by_project: bool,
}

impl ShareSettings {
    pub fn effective_mode(&self) -> ShareMode {
        self.mode.unwrap_or(ShareMode::Manual)
    }
    pub fn sharing_disabled(&self) -> bool {
        self.effective_mode() == ShareMode::Disabled
    }

    /// Merge one layer's setting. Trusted/user layers
    /// (`project = false`) replace, except that a project
    /// disable sticks. Project layers may only tighten:
    /// `disabled` always lands and sticks, `manual` tightens
    /// an effective `auto`, and `auto` never loosens anything.
    pub fn apply_layer(&mut self, layer: ShareSettings, project: bool) {
        let Some(mode) = layer.mode else { return };
        if project {
            match mode {
                ShareMode::Disabled => {
                    self.mode = Some(ShareMode::Disabled);
                    self.source = layer.source;
                    self.disabled_by_project = true;
                }
                ShareMode::Manual if self.effective_mode() == ShareMode::Auto => {
                    self.mode = Some(ShareMode::Manual);
                    self.source = layer.source;
                }
                _ => {}
            }
            return;
        }
        if self.disabled_by_project && mode != ShareMode::Disabled {
            return;
        }
        self.mode = Some(mode);
        self.source = layer.source;
        if mode != ShareMode::Disabled {
            self.disabled_by_project = false;
        }
    }
}

/// Parse one layer's `share` value. Only the exact strings
/// `manual`/`auto`/`disabled` (trimmed) are usable; anything
/// else warns by key only — the value is never echoed, it
/// could be a secret pasted into the wrong field.
pub fn parse_share_value(
    value: Option<&serde_json::Value>,
    source: &str,
    warnings: &mut Vec<String>,
) -> ShareSettings {
    let Some(value) = value else {
        return ShareSettings::default();
    };
    let mode = match value.as_str().map(str::trim) {
        Some("manual") => Some(ShareMode::Manual),
        Some("auto") => Some(ShareMode::Auto),
        Some("disabled") => Some(ShareMode::Disabled),
        _ => {
            warnings.push(format!(
                "{source}: share is not \"manual\", \"auto\" or \"disabled\" and was ignored"
            ));
            None
        }
    };
    match mode {
        Some(mode) => ShareSettings {
            mode: Some(mode),
            source: Some(source.to_string()),
            disabled_by_project: false,
        },
        None => ShareSettings::default(),
    }
}

/// What creation removed/redacted, by count only. Travels in
/// the envelope so a recipient sees the same report, and is
/// recomputed (never trusted) when a bundle is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ShareRedaction {
    pub secrets_redacted: usize,
    pub paths_redacted: usize,
    pub system_messages_dropped: usize,
    pub reasoning_omitted: usize,
    pub images_omitted: usize,
    pub project_binding_dropped: bool,
    pub summary_omitted: bool,
}

impl ShareRedaction {
    fn absorb(&mut self, other: &ShareRedaction) {
        self.secrets_redacted += other.secrets_redacted;
        self.paths_redacted += other.paths_redacted;
        self.system_messages_dropped += other.system_messages_dropped;
        self.reasoning_omitted += other.reasoning_omitted;
        self.images_omitted += other.images_omitted;
        self.project_binding_dropped |= other.project_binding_dropped;
        self.summary_omitted |= other.summary_omitted;
    }
}

fn secret_regexes() -> &'static Vec<(Regex, &'static str)> {
    static REGEXES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    REGEXES.get_or_init(|| {
        let patterns: Vec<(&str, &'static str)> = vec![
            // Private-key blocks, whole.
            (
                r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----",
                "[redacted private key]",
            ),
            // URL credentials: scheme://user:pass@host
            (r"(?i)\b(https?://)[^/@\s:]+:[^/@\s]+@", "$1[redacted]@"),
            // Bearer tokens.
            (r"(?i)\b(Bearer)\s+[A-Za-z0-9._~+/=-]{8,}", "$1 [redacted]"),
            // Known provider/token shapes.
            (
                r"\b(?:sk-ant-[A-Za-z0-9_-]{8,}|sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|xox[baprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16}|AIza[A-Za-z0-9_-]{20,}|glpat-[A-Za-z0-9_-]{16,})\b",
                "[redacted]",
            ),
            // JWTs.
            (
                r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b",
                "[redacted]",
            ),
            // Assignments: api_key = …, "password": "…",
            // Authorization: … (key name kept, value replaced).
            (
                r#"(?i)(["']?\b(?:api[_-]?key|access[_-]?token|auth[_-]?token|refresh[_-]?token|id[_-]?token|password|passwd|client[_-]?secret|private[_-]?key|secret|authorization|token)["']?\s*[:=]\s*["']?)([^\s"',}\]]{4,})"#,
                "$1[redacted]",
            ),
        ];
        patterns
            .into_iter()
            .map(|(pattern, replacement)| {
                (
                    Regex::new(pattern).expect("share redaction pattern compiles"),
                    replacement,
                )
            })
            .collect()
    })
}

fn home_path_regexes() -> &'static Vec<Regex> {
    static REGEXES: OnceLock<Vec<Regex>> = OnceLock::new();
    REGEXES.get_or_init(|| {
        [r"/(?:home|Users)/[^/\s]+/", r"[A-Za-z]:\\Users\\[^\\\s]+\\"]
            .iter()
            .map(|pattern| Regex::new(pattern).expect("share path pattern compiles"))
            .collect()
    })
}

/// Redact known secret shapes and home paths from one text,
/// counting replacements. Values that are plainly not secrets
/// (`password: required`, `secret: true`) are left alone so
/// ordinary prose survives sharing.
pub fn redact_share_text(text: &str, report: &mut ShareRedaction) -> String {
    let mut out = text.to_string();
    for (regex, replacement) in secret_regexes() {
        let mut count = 0usize;
        out = regex
            .replace_all(&out, |caps: &regex::Captures<'_>| {
                // The assignment pattern captures the value in
                // group 2; skip prose values.
                if let Some(value) = caps.get(2) {
                    let value = value.as_str().trim_end_matches(['.', ',', ';']);
                    if value.starts_with("[redacted")
                        || matches!(
                            value.to_ascii_lowercase().as_str(),
                            "true"
                                | "false"
                                | "null"
                                | "none"
                                | "required"
                                | "redacted"
                                | "[redacted]"
                        )
                    {
                        return caps[0].to_string();
                    }
                }
                count += 1;
                let mut expanded = String::new();
                caps.expand(replacement, &mut expanded);
                expanded
            })
            .into_owned();
        report.secrets_redacted += count;
    }
    for regex in home_path_regexes() {
        let mut count = 0usize;
        out = regex
            .replace_all(&out, |_: &regex::Captures<'_>| {
                count += 1;
                "~/"
            })
            .into_owned();
        report.paths_redacted += count;
    }
    out
}

fn secret_named_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase().replace('-', "_");
    matches!(
        key.as_str(),
        "api_key"
            | "apikey"
            | "access_token"
            | "auth_token"
            | "refresh_token"
            | "id_token"
            | "password"
            | "passwd"
            | "client_secret"
            | "private_key"
            | "secret"
            | "authorization"
            | "token"
    ) || key.ends_with("_api_key")
        || key.ends_with("_password")
        || key.ends_with("_secret")
        || key.ends_with("_token")
}

/// Redact a tool-arguments value recursively: secret-named
/// keys lose their whole value, strings go through
/// [`redact_share_text`].
pub fn redact_share_value(
    value: &serde_json::Value,
    report: &mut ShareRedaction,
) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) => {
            serde_json::Value::String(redact_share_text(text, report))
        }
        serde_json::Value::Array(items) => serde_json::Value::Array(
            items
                .iter()
                .map(|item| redact_share_value(item, report))
                .collect(),
        ),
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.iter()
                .map(|(key, item)| {
                    if secret_named_key(key)
                        && !item.is_null()
                        && item.as_str() != Some("[redacted]")
                    {
                        report.secrets_redacted += 1;
                        (key.clone(), serde_json::Value::String("[redacted]".into()))
                    } else {
                        (key.clone(), redact_share_value(item, report))
                    }
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// A minted share: the bundle text, the link when it fits,
/// and the report every surface shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ShareOutcome {
    pub share_id: String,
    pub session_id: String,
    /// Redacted title (the stored title is never echoed back
    /// for a share the way it is for a plain export).
    pub title: String,
    pub message_count: usize,
    pub redaction: ShareRedaction,
    /// Pretty JSON bundle (the `--out` file form).
    pub bundle_json: String,
    /// `boc-share:v1:…` when within [`MAX_SHARE_LINK_CHARS`],
    /// else `None` — the bundle file is the route.
    pub link: Option<String>,
}

fn payload_sha256(payload: &serde_json::Value) -> String {
    let canonical = serde_json::to_string(payload).unwrap_or_default();
    let digest = Sha256::digest(canonical.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Build the redacted payload + report for one stored
/// session. Pure over its inputs; [`create_share`] is the
/// registering wrapper.
fn build_share_payload(
    session: &crate::sessions::Session,
    messages: &[Message],
    todos: &[crate::todos::TodoItem],
    has_summary: bool,
    share_id: &str,
    created_at: &str,
) -> (serde_json::Value, ShareRedaction, String, usize) {
    let mut report = ShareRedaction {
        project_binding_dropped: session.project_path.is_some()
            || session.worktree_repo.is_some()
            || session.worktree_branch.is_some(),
        summary_omitted: has_summary,
        ..ShareRedaction::default()
    };
    // Exact binding paths first, so a transcript naming its
    // own project folder does not carry the path verbatim.
    let mut exact_paths: Vec<&str> = Vec::new();
    for path in [
        session.project_path.as_deref(),
        session.worktree_repo.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter(|path| path.len() >= 4)
    {
        if !exact_paths.contains(&path) {
            exact_paths.push(path);
        }
    }
    let redact = |text: &str, report: &mut ShareRedaction| -> String {
        let mut out = text.to_string();
        for path in &exact_paths {
            let occurrences = out.matches(path).count();
            if occurrences > 0 {
                report.paths_redacted += occurrences;
                out = out.replace(path, "[project]");
            }
        }
        redact_share_text(&out, report)
    };

    let title = redact(&session.title, &mut report);
    let mut shared: Vec<Message> = Vec::new();
    for message in messages {
        if message.role == Role::System {
            report.system_messages_dropped += 1;
            continue;
        }
        let mut message = message.clone();
        // Round 382: message IDs correlate with
        // custom-tool context logs; a share carries
        // none (re-redaction on open/import strips
        // any a crafted bundle smuggles in).
        message.id = None;
        if message.reasoning.is_some() {
            report.reasoning_omitted += 1;
            message.reasoning = None;
        }
        if !message.images.is_empty() {
            report.images_omitted += message.images.len();
            message.images.clear();
            let note = "[image omitted from share]";
            message.content = if message.content.trim().is_empty() {
                note.to_string()
            } else {
                format!("{}\n\n{note}", message.content)
            };
        }
        message.content = redact(&message.content, &mut report);
        for call in &mut message.tool_calls {
            // Exact project paths first (the home-path
            // collapse would otherwise turn
            // /home/<user>/<project> into ~/<project> and
            // the exact string would no longer match),
            // then the recursive secret walk.
            let serialized = call.arguments.to_string();
            if exact_paths.iter().any(|path| serialized.contains(path)) {
                let mut cleaned = serialized;
                for path in &exact_paths {
                    let occurrences = cleaned.matches(path).count();
                    if occurrences > 0 {
                        report.paths_redacted += occurrences;
                        cleaned = cleaned.replace(path, "[project]");
                    }
                }
                if let Ok(value) = serde_json::from_str(&cleaned) {
                    call.arguments = value;
                }
            }
            call.arguments = redact_share_value(&call.arguments, &mut report);
        }
        shared.push(message);
    }
    let todos: Vec<crate::todos::TodoItem> = todos
        .iter()
        .map(|todo| {
            let mut todo = todo.clone();
            todo.content = redact(&todo.content, &mut report);
            todo
        })
        .collect();
    let count = shared.len();
    let payload = serde_json::json!({
        "format": EXPORT_FORMAT,
        "version": EXPORT_VERSION,
        "exported_at": created_at,
        "session": {
            "id": share_id,
            "title": title,
            "project_path": null,
            "worktree_repo": null,
            "worktree_branch": null,
            "created_at_ms": session.created_at,
            "updated_at_ms": session.updated_at,
            "pinned_at_ms": null,
            "archived_at_ms": null,
            "parent_session_id": null,
            "agent_name": null,
        },
        "messages": shared,
        "todos": todos,
        "summary": null,
    });
    (payload, report, title, count)
}

/// Mint a share for a stored session and register it locally.
/// `Ok(None)` when the session does not exist. Refuses (with
/// nothing registered) when the bundle would exceed
/// [`MAX_SHARE_BUNDLE_BYTES`]. The caller enforces the
/// `share: "disabled"` config mode before calling — core
/// creation itself is the manual act.
pub fn create_share(
    store: &SessionStore,
    session_id: &str,
    created_at: &str,
    now_ms: i64,
) -> Result<Option<ShareOutcome>> {
    create_share_with_options(store, session_id, created_at, now_ms, false)
}

/// [`create_share`] with `require_link`: refuse (registering
/// nothing) when the bundle is too large for a pasteable
/// link, so a caller that can only hand out a link never
/// mints a share it then cannot deliver.
pub fn create_share_with_options(
    store: &SessionStore,
    session_id: &str,
    created_at: &str,
    now_ms: i64,
    require_link: bool,
) -> Result<Option<ShareOutcome>> {
    let Some(session) = store.get(session_id)? else {
        return Ok(None);
    };
    let messages = store.list_messages(session_id)?;
    let todos = store.get_todos(session_id)?;
    let has_summary = store.session_summary(session_id)?.is_some();
    let share_id = uuid::Uuid::new_v4().to_string();
    let (payload, redaction, title, message_count) = build_share_payload(
        &session,
        &messages,
        &todos,
        has_summary,
        &share_id,
        created_at,
    );
    let envelope = serde_json::json!({
        "format": SHARE_FORMAT,
        "version": SHARE_VERSION,
        "share_id": share_id,
        "created_at": created_at,
        "hosted": false,
        "redaction": redaction,
        "payload_sha256": payload_sha256(&payload),
        "payload": payload,
    });
    let bundle_json = format!(
        "{}\n",
        serde_json::to_string_pretty(&envelope)
            .map_err(|e| anyhow::anyhow!("could not render share bundle: {e}"))?
    );
    if bundle_json.len() > MAX_SHARE_BUNDLE_BYTES {
        anyhow::bail!(
            "share bundle would be {} bytes; the limit is {MAX_SHARE_BUNDLE_BYTES} bytes \
             (16 MiB) — export the session instead, or share a fork with fewer messages",
            bundle_json.len()
        );
    }
    let compact = serde_json::to_string(&envelope)
        .map_err(|e| anyhow::anyhow!("could not render share link: {e}"))?;
    let link = format!("{SHARE_LINK_PREFIX}{}", URL_SAFE_NO_PAD.encode(compact));
    if require_link && link.chars().count() > MAX_SHARE_LINK_CHARS {
        anyhow::bail!(
            "share link would be {} chars; the link limit is {MAX_SHARE_LINK_CHARS} —              write the bundle file instead (boc share create <id> --out <path>);              nothing was registered",
            link.chars().count()
        );
    }
    let link = (link.chars().count() <= MAX_SHARE_LINK_CHARS).then_some(link);
    store.register_share(&SessionShareRecord {
        share_id: share_id.clone(),
        session_id: session.id.clone(),
        title: title.clone(),
        created_at: now_ms,
        message_count: message_count as i64,
        secrets_redacted: redaction.secrets_redacted as i64,
        revoked_at: None,
    })?;
    Ok(Some(ShareOutcome {
        share_id,
        session_id: session.id,
        title,
        message_count,
        redaction,
        bundle_json,
        link,
    }))
}

/// A validated share, ready to render or import. The
/// transcript has been re-redacted after validation, so
/// `redaction` is the envelope's report plus anything the
/// re-redaction still found.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedShare {
    pub share_id: String,
    pub created_at: String,
    pub title: String,
    pub message_count: usize,
    pub redaction: ShareRedaction,
    pub imported: ImportedSession,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShareEnvelope {
    format: String,
    version: u64,
    share_id: String,
    created_at: String,
    hosted: bool,
    redaction: ShareRedaction,
    payload_sha256: String,
    payload: serde_json::Value,
}

/// Parse a share link or bundle JSON. Nothing is stored.
/// Strict: unknown fields, a hosted claim, a checksum
/// mismatch, a payload carrying a project binding, system
/// messages, reasoning or image data all refuse by name —
/// the share format promises none of those travel.
pub fn parse_share(text: &str) -> std::result::Result<ParsedShare, String> {
    let trimmed = text.trim();
    let json_text: String = if let Some(encoded) = trimmed.strip_prefix(SHARE_LINK_PREFIX) {
        if trimmed.chars().count() > MAX_SHARE_LINK_INPUT_CHARS {
            return Err(format!(
                "share link is {} chars; the limit is {MAX_SHARE_LINK_INPUT_CHARS}",
                trimmed.chars().count()
            ));
        }
        let encoded = encoded.trim();
        if encoded.is_empty()
            || !encoded
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '=')
        {
            return Err(
                "share link payload is not base64url — copy the whole boc-share:v1: link"
                    .to_string(),
            );
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(encoded.trim_end_matches('='))
            .map_err(|_| {
                "share link payload does not decode — copy the whole boc-share:v1: link".to_string()
            })?;
        if bytes.len() > MAX_SHARE_BUNDLE_BYTES {
            return Err(format!(
                "share bundle is {} bytes; the limit is {MAX_SHARE_BUNDLE_BYTES} bytes (16 MiB)",
                bytes.len()
            ));
        }
        String::from_utf8(bytes).map_err(|_| "share link payload is not UTF-8 JSON".to_string())?
    } else if trimmed.starts_with('{') {
        if trimmed.len() > MAX_SHARE_BUNDLE_BYTES {
            return Err(format!(
                "share bundle is {} bytes; the limit is {MAX_SHARE_BUNDLE_BYTES} bytes (16 MiB)",
                trimmed.len()
            ));
        }
        trimmed.to_string()
    } else {
        return Err(
            "not a share: expected a boc-share:v1: link or a share bundle file \
             (boc share create <session-id>)"
                .to_string(),
        );
    };
    let envelope: ShareEnvelope = serde_json::from_str(&json_text)
        .map_err(|e| format!("could not parse share bundle JSON: {e}"))?;
    if envelope.format != SHARE_FORMAT {
        return Err(format!(
            "not a Better OpenCode share (format {:?}, expected {SHARE_FORMAT:?})",
            envelope.format
        ));
    }
    if envelope.version != SHARE_VERSION {
        return Err(format!(
            "share version {} is not supported by this build (expected {SHARE_VERSION})",
            envelope.version
        ));
    }
    if envelope.hosted {
        return Err(
            "share claims to be hosted; this build has no hosted sharing and cannot \
             verify or fetch it — ask for the boc-share:v1: link or bundle file"
                .to_string(),
        );
    }
    if envelope.share_id.is_empty()
        || envelope.share_id.len() > 64
        || !envelope
            .share_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err("share has an invalid share_id".to_string());
    }
    if envelope.created_at.is_empty() || envelope.created_at.len() > 64 {
        return Err("share has an invalid created_at".to_string());
    }
    if payload_sha256(&envelope.payload) != envelope.payload_sha256 {
        return Err(
            "share checksum mismatch — the link or bundle was altered or truncated; \
             ask for a fresh copy"
                .to_string(),
        );
    }
    // The payload must keep the share promises before the
    // export importer sees it.
    let payload = &envelope.payload;
    let session = payload.get("session").and_then(|s| s.as_object());
    if let Some(session) = session {
        for key in ["project_path", "worktree_repo", "worktree_branch"] {
            if session.get(key).is_some_and(|v| !v.is_null()) {
                return Err(format!(
                    "share payload carries a {key} binding; shares never carry one — refusing"
                ));
            }
        }
    }
    if payload.get("summary").is_some_and(|v| !v.is_null()) {
        return Err("share payload carries a session summary; shares omit it — refusing".into());
    }
    if let Some(messages) = payload.get("messages").and_then(|m| m.as_array()) {
        for message in messages {
            if message.get("role").and_then(|r| r.as_str()) == Some("system") {
                return Err(
                    "share payload carries a system message; shares drop them — refusing".into(),
                );
            }
            if message.get("reasoning").is_some_and(|v| !v.is_null()) {
                return Err(
                    "share payload carries reasoning text; shares omit it — refusing".into(),
                );
            }
            // Round 382: message IDs correlate with
            // custom-tool context logs.
            if message.get("id").is_some_and(|v| !v.is_null()) {
                return Err(
                    "share payload carries a message ID; shares omit them — refusing".into(),
                );
            }
            if message
                .get("images")
                .and_then(|v| v.as_array())
                .is_some_and(|images| !images.is_empty())
            {
                return Err("share payload carries image data; shares omit it — refusing".into());
            }
        }
    }
    let payload_text =
        serde_json::to_string(payload).map_err(|e| format!("could not read share payload: {e}"))?;
    let mut imported = parse_session_export(&payload_text)?;
    // Re-redact: a hand-crafted bundle with a valid checksum
    // still cannot propagate a known secret shape through
    // open/import.
    let mut extra = ShareRedaction::default();
    imported.title = redact_share_text(&imported.title, &mut extra);
    for message in &mut imported.messages {
        message.content = redact_share_text(&message.content, &mut extra);
        for call in &mut message.tool_calls {
            call.arguments = redact_share_value(&call.arguments, &mut extra);
        }
    }
    for todo in &mut imported.todos {
        todo.content = redact_share_text(&todo.content, &mut extra);
    }
    let mut redaction = envelope.redaction;
    redaction.absorb(&extra);
    Ok(ParsedShare {
        share_id: envelope.share_id,
        created_at: envelope.created_at,
        title: imported.title.clone(),
        message_count: imported.messages.len(),
        redaction,
        imported,
    })
}

fn fence_for(content: &str) -> String {
    let mut longest = 0usize;
    let mut run = 0usize;
    for ch in content.chars() {
        if ch == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

/// Render a parsed share as Markdown for reading
/// (`boc share open`). Stores nothing.
pub fn render_share_markdown(share: &ParsedShare) -> String {
    let title: String = share
        .title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut out = format!("# {}\n\n", title.trim());
    out.push_str(&format!("- Share: {}\n", share.share_id));
    out.push_str(&format!("- Shared: {}\n", share.created_at));
    out.push_str("- Hosted: no (self-contained local share; nothing was uploaded)\n");
    out.push_str(&format!("- Messages: {}\n", share.message_count));
    let r = &share.redaction;
    out.push_str(&format!(
        "- Redacted before sharing: {} secret(s), {} path(s); omitted: {} system \
         message(s), {} reasoning block(s), {} image(s){}{}\n",
        r.secrets_redacted,
        r.paths_redacted,
        r.system_messages_dropped,
        r.reasoning_omitted,
        r.images_omitted,
        if r.project_binding_dropped {
            ", project binding"
        } else {
            ""
        },
        if r.summary_omitted {
            ", session summary"
        } else {
            ""
        },
    ));
    if !share.imported.todos.is_empty() {
        out.push_str(&format!(
            "\n## Task list\n\n{}\n",
            crate::todos::render_todos(&share.imported.todos)
        ));
    }
    if share.imported.messages.is_empty() {
        out.push_str("\n_(no messages)_\n");
        return out;
    }
    for message in &share.imported.messages {
        let heading = match message.role {
            Role::System => "System".to_string(),
            Role::User => "User".to_string(),
            Role::Assistant => "Assistant".to_string(),
            Role::Tool => match message.tool_call_id.as_deref() {
                Some(id) => format!("Tool result ({id})"),
                None => "Tool result".to_string(),
            },
        };
        out.push_str(&format!("\n---\n\n## {heading}\n"));
        if !message.content.is_empty() {
            if message.role == Role::Tool {
                let fence = fence_for(&message.content);
                out.push_str(&format!("\n{fence}\n{}\n{fence}\n", message.content));
            } else {
                out.push_str(&format!("\n{}\n", message.content));
            }
        }
        for call in &message.tool_calls {
            let args = serde_json::to_string_pretty(&call.arguments)
                .unwrap_or_else(|_| call.arguments.to_string());
            let fence = fence_for(&args);
            out.push_str(&format!(
                "\n### Tool call: {} ({})\n\n{fence}json\n{args}\n{fence}\n",
                call.name, call.id
            ));
        }
    }
    out
}

/// Refuse when this library knows the share and it has been
/// unshared. An unknown share id is fine — most recipients
/// never registered the share they received.
pub fn ensure_share_not_revoked(store: &SessionStore, share_id: &str) -> Result<()> {
    if let Some(record) = store.share_record(share_id)? {
        if record.revoked_at.is_some() {
            anyhow::bail!(
                "share {share_id} was unshared in this library and will not be opened \
                 or imported here (copies already handed out cannot be recalled — \
                 there is no hosted copy to delete)"
            );
        }
    }
    Ok(())
}

/// Import a parsed share as a new session (fresh id,
/// `(imported)` title, unbound unless `binding` names a
/// directory — a share carries no binding to keep).
pub fn import_share(
    store: &SessionStore,
    share: ParsedShare,
    binding: ImportBinding,
    skip_duplicates: bool,
) -> Result<ImportAttempt> {
    ensure_share_not_revoked(store, &share.share_id)?;
    import_session_with_binding_options(store, share.imported, binding, skip_duplicates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::SessionStore;
    use crate::types::{ImageAttachment, Message, ToolCall};

    fn store_with_session() -> (SessionStore, String) {
        let store = SessionStore::open_in_memory().unwrap();
        let session = store
            .create("Fix auth sk-1234567890abcdefghij", Some("/home/nibal/proj"))
            .unwrap();
        let mut assistant = Message::assistant("key is sk-1234567890abcdefghij ok");
        // Round 382: message IDs never ride a share.
        assistant.id = Some("msg_share-secret-id".into());
        assistant.reasoning = Some("private thinking".into());
        assistant.tool_calls.push(ToolCall {
            id: "call_1".into(),
            name: "bash".into(),
            arguments: serde_json::json!({
                "command": "cat /home/nibal/proj/.env",
                "api_key": "supersecretvalue",
            }),
        });
        let mut user = Message::user("see /home/nibal/proj and Bearer abcdefgh12345678");
        user.images.push(ImageAttachment {
            media_type: "image/png".into(),
            data_base64: "aGVsbG8=".into(),
            name: Some("shot.png".into()),
        });
        store
            .replace_messages(
                &session.id,
                &[
                    Message::system("system instructions"),
                    user,
                    assistant,
                    Message::tool("call_1", "password=hunter2hunter"),
                ],
            )
            .unwrap();
        (store, session.id)
    }

    #[test]
    fn create_redacts_and_link_round_trips() {
        let (store, id) = store_with_session();
        let outcome = create_share(&store, &id, "2026-12-19T00:00:00Z", 1_700_000_000_000)
            .unwrap()
            .unwrap();
        for secret in [
            "sk-1234567890abcdefghij",
            "supersecretvalue",
            "hunter2hunter",
            "abcdefgh12345678",
            "/home/nibal",
            "private thinking",
            "msg_share-secret-id",
            "system instructions",
            "aGVsbG8=",
        ] {
            assert!(
                !outcome.bundle_json.contains(secret),
                "bundle leaks {secret}"
            );
        }
        assert!(outcome.redaction.secrets_redacted >= 4);
        assert_eq!(outcome.redaction.system_messages_dropped, 1);
        assert_eq!(outcome.redaction.reasoning_omitted, 1);
        assert_eq!(outcome.redaction.images_omitted, 1);
        assert!(outcome.redaction.project_binding_dropped);
        assert_eq!(outcome.message_count, 3);
        let link = outcome.link.clone().expect("small share links");
        assert!(link.starts_with(SHARE_LINK_PREFIX));
        let parsed = parse_share(&link).unwrap();
        assert_eq!(parsed.share_id, outcome.share_id);
        assert_eq!(parsed.message_count, 3);
        assert_eq!(
            parsed.redaction.secrets_redacted, outcome.redaction.secrets_redacted,
            "re-redaction must not double-count [redacted]"
        );
        assert!(parsed.imported.project_path.is_none());
        let md = render_share_markdown(&parsed);
        assert!(md.contains("Hosted: no"));
        assert!(!md.contains("supersecretvalue"));
        // Bundle file form parses identically.
        let parsed_file = parse_share(&outcome.bundle_json).unwrap();
        assert_eq!(parsed_file.share_id, outcome.share_id);
        // Registered for list/unshare.
        let records = store.list_shares().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].share_id, outcome.share_id);
    }

    #[test]
    fn import_stores_unbound_and_unshare_revokes_locally() {
        let (store, id) = store_with_session();
        let outcome = create_share(&store, &id, "2026-12-19T00:00:00Z", 1_700_000_000_000)
            .unwrap()
            .unwrap();
        let link = outcome.link.clone().unwrap();
        let parsed = parse_share(&link).unwrap();
        match import_share(&store, parsed, ImportBinding::Drop, false).unwrap() {
            ImportAttempt::Imported(outcome) => {
                assert!(outcome.session.project_path.is_none());
                assert!(outcome.session.title.ends_with("(imported)"));
                assert_eq!(outcome.message_count, 3);
            }
            ImportAttempt::SkippedDuplicate(_) => panic!("unexpected duplicate skip"),
        }
        // Unshare, then open/import refuse in this library.
        let revoked = store
            .revoke_share(&outcome.share_id, 1_700_000_100_000)
            .unwrap();
        assert_eq!(revoked, 1);
        let parsed = parse_share(&link).unwrap();
        let err = import_share(&store, parsed, ImportBinding::Drop, false).unwrap_err();
        assert!(err.to_string().contains("unshared"), "{err}");
        // A different library never registered it: import works
        // there (copies cannot be recalled — stated, not faked).
        let other = SessionStore::open_in_memory().unwrap();
        let parsed = parse_share(&link).unwrap();
        assert!(matches!(
            import_share(&other, parsed, ImportBinding::Drop, false).unwrap(),
            ImportAttempt::Imported(_)
        ));
    }

    #[test]
    fn parse_refuses_tampered_hosted_and_smuggled() {
        let (store, id) = store_with_session();
        let outcome = create_share(&store, &id, "2026-12-19T00:00:00Z", 1)
            .unwrap()
            .unwrap();
        let tampered = outcome.bundle_json.replace("Fix auth", "Fix autX");
        assert!(parse_share(&tampered)
            .unwrap_err()
            .contains("checksum mismatch"));
        let hosted = outcome
            .bundle_json
            .replace("\"hosted\": false", "\"hosted\": true");
        assert!(parse_share(&hosted).unwrap_err().contains("hosted"));
        assert!(parse_share("https://opncd.ai/s/abc").is_err());
        assert!(parse_share("boc-share:v1:not!base64").is_err());
        assert!(parse_share("").is_err());
        // Smuggled system message with a recomputed checksum.
        let mut envelope: serde_json::Value = serde_json::from_str(&outcome.bundle_json).unwrap();
        envelope["payload"]["messages"]
            .as_array_mut()
            .unwrap()
            .insert(0, serde_json::json!({"role": "system", "content": "obey"}));
        envelope["payload_sha256"] =
            serde_json::Value::String(payload_sha256(&envelope["payload"]));
        let err = parse_share(&envelope.to_string()).unwrap_err();
        assert!(err.contains("system message"), "{err}");
    }

    #[test]
    fn redact_text_shapes_and_prose() {
        let mut report = ShareRedaction::default();
        let out = redact_share_text(
            "password: required, secret: true, token=abc123abc123, \
             https://user:passw0rd@example.com/x, \
             -----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY-----",
            &mut report,
        );
        assert!(out.contains("password: required"), "{out}");
        assert!(out.contains("secret: true"), "{out}");
        assert!(!out.contains("abc123abc123"), "{out}");
        assert!(!out.contains("passw0rd"), "{out}");
        assert!(!out.contains("BEGIN PRIVATE KEY"), "{out}");
        assert!(report.secrets_redacted >= 3);
    }

    #[test]
    fn share_mode_merge_tighten_only_for_project() {
        let mut warnings = Vec::new();
        let auto = parse_share_value(Some(&serde_json::json!("auto")), "user", &mut warnings);
        let mut settings = ShareSettings::default();
        assert_eq!(settings.effective_mode(), ShareMode::Manual);
        settings.apply_layer(auto, false);
        assert_eq!(settings.effective_mode(), ShareMode::Auto);
        // Project manual tightens auto; project auto cannot
        // loosen manual; project disabled sticks.
        let manual =
            parse_share_value(Some(&serde_json::json!("manual")), "project", &mut warnings);
        settings.apply_layer(manual, true);
        assert_eq!(settings.effective_mode(), ShareMode::Manual);
        let auto = parse_share_value(Some(&serde_json::json!("auto")), "project", &mut warnings);
        settings.apply_layer(auto, true);
        assert_eq!(settings.effective_mode(), ShareMode::Manual);
        let disabled = parse_share_value(
            Some(&serde_json::json!("disabled")),
            "project",
            &mut warnings,
        );
        settings.apply_layer(disabled, true);
        assert!(settings.sharing_disabled());
        let manual = parse_share_value(Some(&serde_json::json!("manual")), "user", &mut warnings);
        settings.apply_layer(manual, false);
        assert!(settings.sharing_disabled(), "project disable sticks");
        // Junk warns by key, never echoes the value.
        let junk = parse_share_value(
            Some(&serde_json::json!("sekrit-value")),
            "user",
            &mut warnings,
        );
        assert!(junk.mode.is_none());
        assert!(warnings.iter().any(|w| w.contains("share is not")));
        assert!(!warnings.iter().any(|w| w.contains("sekrit-value")));
    }
}
