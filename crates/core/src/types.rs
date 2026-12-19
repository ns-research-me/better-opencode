//! Shared wire/UI types: chat messages, tool calls, model picker entries.
//!
//! All types are `Serialize`/`Deserialize` so the Tauri shell can pass them
//! to the frontend as-is. `Message::tool_calls` uses the core shape
//! (`{id, name, arguments: <parsed JSON>}`); conversion to/from the OpenAI
//! wire shape (`function.arguments` as a JSON *string*) lives in
//! [`crate::provider`].
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}
/// One model-issued tool call, fully assembled (streaming deltas are
/// accumulated into this by `provider::SseStreamParser`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// Parsed JSON arguments (usually an object). If the provider sent
    /// arguments that were not valid JSON, this is `Value::String(raw)`
    /// so the tool layer can report the problem back to the model.
    pub arguments: serde_json::Value,
}
/// One image attached to a user message, carried as base64 so it can
/// persist in the session store's JSON payload and be sent to a
/// vision-capable model as an OpenAI-style `image_url` data URL
/// (see `crate::provider::message_to_wire`). Whether the selected
/// model actually accepts images is the provider's call — a
/// text-only model will reject the request and that error surfaces
/// as the turn error; nothing here claims vision support.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImageAttachment {
    /// `image/png` | `image/jpeg` | `image/gif` | `image/webp`.
    pub media_type: String,
    /// Standard base64 of the image bytes (no data-URL prefix).
    pub data_base64: String,
    /// Original file name, for display only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl ImageAttachment {
    /// `data:<media_type>;base64,<data>` — the OpenAI vision wire form.
    pub fn data_url(&self) -> String {
        format!("data:{};base64,{}", self.media_type, self.data_base64)
    }

    /// Short human label (`name (image/png)` / just the media type).
    pub fn label(&self) -> String {
        match self.name.as_deref().filter(|n| !n.trim().is_empty()) {
            Some(name) => format!("{name} ({})", self.media_type),
            None => self.media_type.clone(),
        }
    }
}

/// Attachment caps, enforced in core (the UI mirrors them, but the
/// backend re-checks — a hand-crafted invoke gets the same limits).
pub const MAX_IMAGES_PER_MESSAGE: usize = 4;
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_IMAGES_TOTAL_BYTES: usize = 10 * 1024 * 1024;
pub const SUPPORTED_IMAGE_MEDIA_TYPES: [&str; 4] =
    ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// OpenCode `attachment.image` defaults (round 291): images over
/// 2000x2000 or 5,242,880 base64 bytes are resized there, or
/// rejected when `auto_resize` is false. This build has no image
/// resize codec, so a *configured* limit is enforced by refusal
/// (stated on every surface) instead of silently sending an
/// oversized image; with nothing configured the caps above stand
/// alone, exactly as before round 291.
pub const DEFAULT_IMAGE_MAX_WIDTH: u32 = 2000;
pub const DEFAULT_IMAGE_MAX_HEIGHT: u32 = 2000;
pub const DEFAULT_IMAGE_MAX_BASE64_BYTES: usize = 5_242_880;
/// Validation bounds for configured values: generous, but a
/// config typo cannot ask for a gigapixel / gigabyte payload.
pub const MAX_CONFIGURED_IMAGE_DIMENSION: u32 = 100_000;
pub const MAX_CONFIGURED_IMAGE_BASE64_BYTES: usize = 64 * 1024 * 1024;

/// Effective `attachment.image` settings (round 291), merged in
/// `crate::merged_config`: trusted/user layers field-for-field
/// (later wins), project config tighten-only. Each field carries
/// its source layer; numbers and layer names only, safe to report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImageAttachmentSettings {
    pub auto_resize: Option<bool>,
    pub auto_resize_source: Option<String>,
    pub max_width: Option<u32>,
    pub max_width_source: Option<String>,
    pub max_height: Option<u32>,
    pub max_height_source: Option<String>,
    pub max_base64_bytes: Option<usize>,
    pub max_base64_bytes_source: Option<String>,
}

impl ImageAttachmentSettings {
    /// Nothing configured in any layer: no dimension/base64 cap
    /// beyond the built-in byte caps applies.
    pub fn is_empty(&self) -> bool {
        self.auto_resize.is_none()
            && self.max_width.is_none()
            && self.max_height.is_none()
            && self.max_base64_bytes.is_none()
    }
    pub fn effective_auto_resize(&self) -> bool {
        self.auto_resize.unwrap_or(true)
    }
    pub fn effective_max_width(&self) -> u32 {
        self.max_width.unwrap_or(DEFAULT_IMAGE_MAX_WIDTH)
    }
    pub fn effective_max_height(&self) -> u32 {
        self.max_height.unwrap_or(DEFAULT_IMAGE_MAX_HEIGHT)
    }
    pub fn effective_max_base64_bytes(&self) -> usize {
        self.max_base64_bytes
            .unwrap_or(DEFAULT_IMAGE_MAX_BASE64_BYTES)
    }
    /// One-line summary for doctor / dry-run / Settings. Names
    /// configured vs default per field; never a value beyond the
    /// configured numbers themselves.
    pub fn describe(&self) -> String {
        if self.is_empty() {
            return "attachment.image/media.image not configured (built-in caps only:                     5 MiB per image, 10 MiB per message, no dimension cap)"
                .to_string();
        }
        let field = |name: &str, value: String, source: &Option<String>| match source {
            Some(source) => format!("{name} {value} (from {source})"),
            None => format!("{name} {value} (OpenCode default)"),
        };
        format!(
            "attachment.image/media.image {}, {}, {}, {} \u{2014} oversized images are refused, not resized (no resize codec here)",
            field(
                "auto_resize",
                self.effective_auto_resize().to_string(),
                &self.auto_resize_source
            ),
            field(
                "max_width",
                self.effective_max_width().to_string(),
                &self.max_width_source
            ),
            field(
                "max_height",
                self.effective_max_height().to_string(),
                &self.max_height_source
            ),
            field(
                "max_base64_bytes",
                self.effective_max_base64_bytes().to_string(),
                &self.max_base64_bytes_source
            ),
        )
    }
}

/// Pixel dimensions from an image header, without decoding:
/// PNG IHDR, GIF logical screen, JPEG SOF segment, WebP
/// VP8/VP8L/VP8X header. `None` for a truncated/malformed header
/// (the magic bytes alone do not prove a readable image).
pub fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    match sniff_image_media_type(bytes)? {
        "image/png" => {
            // IHDR is the first chunk: length(4) type(4) then
            // width/height as big-endian u32.
            if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
                return None;
            }
            let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
            let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
            (w > 0 && h > 0).then_some((w, h))
        }
        "image/gif" => {
            if bytes.len() < 10 {
                return None;
            }
            let w = u32::from(u16::from_le_bytes(bytes[6..8].try_into().ok()?));
            let h = u32::from(u16::from_le_bytes(bytes[8..10].try_into().ok()?));
            (w > 0 && h > 0).then_some((w, h))
        }
        "image/jpeg" => jpeg_dimensions(bytes),
        "image/webp" => webp_dimensions(bytes),
        _ => None,
    }
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2usize; // past SOI
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xff {
            return None;
        }
        // Skip padding 0xff bytes; a stuffed 0x00 is scan data.
        let mut marker = bytes[i + 1];
        while marker == 0xff {
            i += 1;
            marker = *bytes.get(i + 1)?;
        }
        if marker == 0x00 || marker == 0xd9 {
            return None;
        }
        // Standalone markers carry no length (TEM, RSTn, SOI).
        if marker == 0x01 || (0xd0..=0xd8).contains(&marker) {
            i += 2;
            continue;
        }
        let len = usize::from(u16::from_be_bytes(bytes[i + 2..i + 4].try_into().ok()?));
        if len < 2 || i + 2 + len > bytes.len() {
            return None;
        }
        // SOF0..SOF15 except DHT (c4), JPG (c8), DAC (cc):
        // precision(1) height(2) width(2) after the length.
        if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
            if len < 7 {
                return None;
            }
            let h = u32::from(u16::from_be_bytes(bytes[i + 5..i + 7].try_into().ok()?));
            let w = u32::from(u16::from_be_bytes(bytes[i + 7..i + 9].try_into().ok()?));
            return (w > 0 && h > 0).then_some((w, h));
        }
        if marker == 0xda {
            return None; // scan data before any SOF: malformed
        }
        i += 2 + len;
    }
    None
}

fn webp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 21 {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" => {
            if bytes.len() < 30 {
                return None;
            }
            let w = 1 + u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]);
            let h = 1 + u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]);
            Some((w, h))
        }
        b"VP8L" => {
            // 0x2f signature, then 14 bits width-1, 14 bits height-1.
            if bytes.len() < 25 || bytes[20] != 0x2f {
                return None;
            }
            let bits = u32::from_le_bytes(bytes[21..25].try_into().ok()?);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        b"VP8 " => {
            // Frame tag(3) start code 9d 01 2a, then 14-bit
            // width/height each preceded by 2 scale bits.
            if bytes.len() < 30 || bytes[23..26] != [0x9d, 0x01, 0x2a] {
                return None;
            }
            let w = u32::from(u16::from_le_bytes(bytes[26..28].try_into().ok()?)) & 0x3fff;
            let h = u32::from(u16::from_le_bytes(bytes[28..30].try_into().ok()?)) & 0x3fff;
            (w > 0 && h > 0).then_some((w, h))
        }
        _ => None,
    }
}

/// Refuse one image over the configured `attachment.image`
/// limits (round 291). `base64_len` is the encoded payload size
/// OpenCode's `max_base64_bytes` measures. The refusal names the
/// field, the limit and its source, and states the no-resize
/// deviation; image content is never echoed.
fn check_image_limits(
    settings: &ImageAttachmentSettings,
    label: &str,
    bytes: &[u8],
    base64_len: usize,
) -> Result<(), String> {
    if settings.is_empty() {
        return Ok(());
    }
    let resize_note = if settings.effective_auto_resize() {
        "auto_resize is on, but this build has no image resize codec, so it refuses instead of resizing"
    } else {
        "auto_resize is off, so oversized images are rejected"
    };
    if base64_len > settings.effective_max_base64_bytes() {
        return Err(format!(
            "{label}: base64 payload is {base64_len} bytes; attachment.image.max_base64_bytes limit is {} (from {}) \u{2014} {resize_note}",
            settings.effective_max_base64_bytes(),
            settings
                .max_base64_bytes_source
                .as_deref()
                .unwrap_or("the OpenCode default"),
        ));
    }
    let Some((width, height)) = image_dimensions(bytes) else {
        return Err(format!(
            "{label}: image dimensions could not be read from its header, so the configured attachment.image limits cannot be verified \u{2014} refused"
        ));
    };
    if width > settings.effective_max_width() || height > settings.effective_max_height() {
        return Err(format!(
            "{label}: image is {width}x{height}; attachment.image limits are {}x{} (max_width from {}, max_height from {}) \u{2014} {resize_note}",
            settings.effective_max_width(),
            settings.effective_max_height(),
            settings
                .max_width_source
                .as_deref()
                .unwrap_or("the OpenCode default"),
            settings
                .max_height_source
                .as_deref()
                .unwrap_or("the OpenCode default"),
        ));
    }
    Ok(())
}

/// Sniff an image's media type from its magic bytes. `None` for
/// anything that is not PNG/JPEG/GIF/WebP — the extension and the
/// caller-declared type are never trusted on their own.
pub fn sniff_image_media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn sanitize_image_name(name: Option<&str>) -> Option<String> {
    let cleaned: String = name?
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    let cleaned = cleaned.trim().to_string();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Build an attachment from raw bytes (CLI `--image`, tests): the
/// media type is sniffed, never taken from the file name.
pub fn image_attachment_from_bytes(
    bytes: &[u8],
    name: Option<&str>,
) -> Result<ImageAttachment, String> {
    image_attachment_from_bytes_with_limits(bytes, name, None)
}

/// [`image_attachment_from_bytes`] plus the configured
/// `attachment.image` limits (round 291), checked before the
/// attachment exists so a refused image is never stored or sent.
pub fn image_attachment_from_bytes_with_limits(
    bytes: &[u8],
    name: Option<&str>,
    settings: Option<&ImageAttachmentSettings>,
) -> Result<ImageAttachment, String> {
    use base64::Engine;
    let media_type = sniff_image_media_type(bytes).ok_or_else(|| {
        "not a supported image (PNG, JPEG, GIF or WebP, checked by file content)".to_string()
    })?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(format!(
            "image is {} bytes; the limit is {MAX_IMAGE_BYTES} bytes (5 MiB) per image",
            bytes.len()
        ));
    }
    if let Some(settings) = settings {
        let label = sanitize_image_name(name)
            .map(|n| format!("image {n} ({media_type})"))
            .unwrap_or_else(|| format!("image ({media_type})"));
        check_image_limits(settings, &label, bytes, bytes.len().div_ceil(3) * 4)?;
    }
    Ok(ImageAttachment {
        media_type: media_type.to_string(),
        data_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        name: sanitize_image_name(name),
    })
}

/// Validate attachments arriving from a caller (UI invoke, stored
/// transcript): count/size caps, media-type allowlist, base64 that
/// actually decodes, and magic bytes matching the declared type —
/// so a renamed executable or a lying `media_type` is refused
/// before anything is stored or sent to a provider.
pub fn validate_image_attachments(images: &[ImageAttachment]) -> Result<(), String> {
    validate_image_attachments_with_limits(images, None)
}

/// [`validate_image_attachments`] plus the configured
/// `attachment.image` limits (round 291) per image.
pub fn validate_image_attachments_with_limits(
    images: &[ImageAttachment],
    settings: Option<&ImageAttachmentSettings>,
) -> Result<(), String> {
    use base64::Engine;
    if images.len() > MAX_IMAGES_PER_MESSAGE {
        return Err(format!(
            "too many images: {} attached, the limit is {MAX_IMAGES_PER_MESSAGE} per message",
            images.len()
        ));
    }
    let mut total = 0usize;
    for (i, image) in images.iter().enumerate() {
        let label = image.label();
        if !SUPPORTED_IMAGE_MEDIA_TYPES.contains(&image.media_type.as_str()) {
            return Err(format!(
                "image {} ({label}): unsupported media type {:?} (use PNG, JPEG, GIF or WebP)",
                i + 1,
                image.media_type
            ));
        }
        // Reject absurd payloads before decoding them.
        if image.data_base64.len() > (MAX_IMAGE_BYTES * 4 / 3) + 1024 {
            return Err(format!(
                "image {} ({label}): too large; the limit is {MAX_IMAGE_BYTES} bytes (5 MiB) per image",
                i + 1
            ));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(image.data_base64.trim())
            .map_err(|_| format!("image {} ({label}): data is not valid base64", i + 1))?;
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(format!(
                "image {} ({label}): {} bytes; the limit is {MAX_IMAGE_BYTES} bytes (5 MiB) per image",
                i + 1,
                bytes.len()
            ));
        }
        match sniff_image_media_type(&bytes) {
            Some(sniffed) if sniffed == image.media_type => {}
            Some(sniffed) => {
                return Err(format!(
                    "image {} ({label}): declared {} but the file content is {sniffed}",
                    i + 1,
                    image.media_type
                ))
            }
            None => {
                return Err(format!(
                    "image {} ({label}): file content is not a PNG, JPEG, GIF or WebP image",
                    i + 1
                ))
            }
        }
        if let Some(settings) = settings {
            check_image_limits(
                settings,
                &format!("image {} ({label})", i + 1),
                &bytes,
                image.data_base64.trim().len(),
            )?;
        }
        total += bytes.len();
        if total > MAX_IMAGES_TOTAL_BYTES {
            return Err(format!(
                "images total over {MAX_IMAGES_TOTAL_BYTES} bytes (10 MiB) for one message"
            ));
        }
    }
    Ok(())
}

/// Decoded bytes of one attachment, after the same validation
/// every caller-supplied image gets (round 377: ACP image
/// blocks stage these bytes to a private temp file so the turn
/// child can take them through the existing `--image` path,
/// which re-validates and applies configured limits). The
/// base64 must be canonical standard form — no whitespace, no
/// data-URL prefix, padding only at the end — so a payload
/// that merely decodes under a lenient reader still refuses.
pub fn image_attachment_bytes(image: &ImageAttachment) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let data = &image.data_base64;
    let canonical = !data.is_empty()
        && data.len().is_multiple_of(4)
        && data.bytes().enumerate().all(|(i, b)| {
            b.is_ascii_alphanumeric()
                || b == b'+'
                || b == b'/'
                || (b == b'=' && i + 2 >= data.len())
        })
        && !data[..data.len().saturating_sub(2)].contains('=');
    if !canonical {
        return Err(format!(
            "image ({}): data is not canonical base64",
            image.label()
        ));
    }
    validate_image_attachments(std::slice::from_ref(image))?;
    base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| format!("image ({}): data is not valid base64", image.label()))
}

/// Round 382: a message identifier is a bounded,
/// printable token (`msg_<uuid>` when this app assigns
/// one). Anything else — whitespace, control
/// characters, an oversize string from an untrusted
/// import or provider — is not a usable ID and is
/// replaced or dropped, never echoed into a custom
/// tool's context or environment.
pub const MAX_MESSAGE_ID_CHARS: usize = 128;

pub fn valid_message_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_MESSAGE_ID_CHARS
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

/// A fresh assistant-message ID (round 382).
pub fn new_message_id() -> String {
    format!("msg_{}", uuid::Uuid::new_v4())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Message {
    /// Round 382: stable ID of an assistant message,
    /// assigned by the agent loop before any tool it
    /// issued runs, so a custom tool's
    /// `context.messageID` names the very message in
    /// the returned (and, when the caller persists
    /// the turn, stored) transcript. Absent in older
    /// stored payloads and on user/system/tool
    /// messages this app constructs (`serde(default)`,
    /// skipped when `None`, so plain messages
    /// serialize exactly as before). Never sent to
    /// the provider (`provider::message_to_wire`
    /// builds its object field by field).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub role: Role,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Images attached to a user message (vision input). Stored
    /// with the session, so reload/edit/regenerate keep them;
    /// absent in older stored payloads (`serde(default)`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageAttachment>,
    /// Reasoning/thinking text a provider streamed beside this
    /// assistant message (`reasoning_content` / `reasoning`,
    /// round 87). Stored with the session so the transcript can
    /// show it (collapsed) after reload and exports can carry
    /// it; absent in older stored payloads (`serde(default)`)
    /// and skipped when `None`, so plain messages serialize
    /// exactly as before. Display/storage only: it is never
    /// sent back on the wire (`provider::message_to_wire`
    /// omits it — echoing reasoning is provider-specific and
    /// some endpoints reject unknown fields), never searched,
    /// and not counted toward the compaction context estimate
    /// (it is not part of the next request).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
}
impl Message {
    pub fn user(s: impl Into<String>) -> Self {
        Self {
            id: None,
            role: Role::User,
            content: s.into(),
            tool_calls: vec![],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        }
    }
    pub fn user_with_images(s: impl Into<String>, images: Vec<ImageAttachment>) -> Self {
        Self {
            images,
            ..Self::user(s)
        }
    }
    pub fn system(s: impl Into<String>) -> Self {
        Self {
            id: None,
            role: Role::System,
            content: s.into(),
            tool_calls: vec![],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        }
    }
    pub fn assistant(s: impl Into<String>) -> Self {
        Self {
            id: None,
            role: Role::Assistant,
            content: s.into(),
            tool_calls: vec![],
            tool_call_id: None,
            images: vec![],
            reasoning: None,
        }
    }
    /// Assistant message carrying the reasoning text the provider
    /// streamed beside it. Empty/whitespace-only reasoning is
    /// `None` — a provider that sent blank fragments produced
    /// nothing worth storing or showing.
    pub fn assistant_with_reasoning(s: impl Into<String>, reasoning: Option<String>) -> Self {
        Self {
            reasoning: reasoning.filter(|r| !r.trim().is_empty()),
            ..Self::assistant(s)
        }
    }
    pub fn tool(id: impl Into<String>, s: impl Into<String>) -> Self {
        Self {
            id: None,
            role: Role::Tool,
            content: s.into(),
            tool_calls: vec![],
            tool_call_id: Some(id.into()),
            images: vec![],
            reasoning: None,
        }
    }
    /// Round 382: give this message a usable ID —
    /// keep a valid existing one (a resumed/forked
    /// assistant message keeps its identity),
    /// replace a missing or malformed one with a
    /// fresh `msg_<uuid>`. Returns the ID.
    pub fn ensure_id(&mut self) -> &str {
        if !self.id.as_deref().is_some_and(valid_message_id) {
            self.id = Some(new_message_id());
        }
        self.id.as_deref().expect("id just ensured")
    }
}
/// How a turn may act on the project.
///
/// * `Build` (default): every registered tool is offered to the model
///   and gated by the usual permission rules.
/// * `Plan`: read-only investigation. Only tools that declare
///   themselves read-only (`Tool::read_only` — `read_file`, `search`,
///   `git_status`, `git_diff`) are offered to the model, and the
///   agent loop refuses to execute anything else even if a model
///   asks for it anyway (a tool it was never offered, or an MCP tool:
///   MCP tools never declare read-only, because a server's
///   `readOnlyHint` annotation is a claim, not a guarantee — see
///   `crate::mcp::client`). The model is told to investigate and
///   produce a plan instead of making changes.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AgentMode {
    Plan,
    #[default]
    Build,
}

impl AgentMode {
    /// Wire/UI name (`"plan"` / `"build"`).
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentMode::Plan => "plan",
            AgentMode::Build => "build",
        }
    }

    /// Parse a wire/UI name. Absent/empty means the default
    /// (`Build`, so older callers that send no mode keep working);
    /// an unknown non-empty name is `None`, so callers can reject it
    /// rather than silently building.
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        match raw.map(str::trim) {
            None | Some("") | Some("build") => Some(AgentMode::Build),
            Some("plan") => Some(AgentMode::Plan),
            Some(_) => None,
        }
    }

    pub fn is_plan(&self) -> bool {
        matches!(self, AgentMode::Plan)
    }

    /// Instruction appended to the system prompt in plan mode.
    pub const PLAN_SYSTEM_SUFFIX: &'static str = "PLAN MODE: you are in read-only plan mode. \
        You may inspect the project with the read-only tools available to you, but you cannot \
        edit files, run shell commands, or call mutating tools — they are not available this \
        turn and attempts will be refused. Investigate as needed, then present a concrete, \
        step-by-step plan for the change (files to touch, what to change in each, how to \
        verify). Do not claim you made changes. Tell the user to switch to Build mode when \
        they want the plan carried out.";

    /// `base` system prompt with this mode's instruction applied.
    /// Build mode returns `base` unchanged; plan mode appends the
    /// plan instruction once (idempotent if already present).
    pub fn apply_to_system_prompt(&self, base: &str) -> String {
        match self {
            AgentMode::Build => base.to_string(),
            AgentMode::Plan => {
                if base.contains(Self::PLAN_SYSTEM_SUFFIX) {
                    base.to_string()
                } else if base.trim().is_empty() {
                    Self::PLAN_SYSTEM_SUFFIX.to_string()
                } else {
                    format!("{base}\n\n{}", Self::PLAN_SYSTEM_SUFFIX)
                }
            }
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Round 316: one context-tiered price band
/// (OpenCode `cost.tiers[]` with
/// `tier: {type: "context", size}` and the v1
/// `cost.context_over_200k` spelling, which is
/// the band above 200000 prompt tokens). Rates
/// are USD per million tokens; the band applies
/// to the whole request when prompt tokens are
/// above `context_over_tokens`, replacing base
/// input/output and any cache rate it declares
/// (an undeclared cache rate keeps the base
/// cache/input rule). `cost.multipliers` stays
/// not applied — its time semantics are not
/// verified here.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelCostTier {
    pub context_over_tokens: u64,
    pub input_price_per_million: f64,
    pub output_price_per_million: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_price_per_million: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_price_per_million: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub provider: String,
    #[serde(default)]
    pub context: Option<u64>,
    /// Published output-token limit, when known (round
    /// 83; e.g. Experiential Labs' 128000). `None` = not
    /// published — never guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
    #[serde(default)]
    pub free: bool,
    /// Provider-reported USD price per million input tokens, when
    /// the provider publishes one (OpenRouter `pricing.prompt`).
    /// `None` = not published — cost stays unknown, never guessed
    /// (see `crate::usage`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_price_per_million: Option<f64>,
    /// Provider-reported USD price per million output tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_price_per_million: Option<f64>,
    /// Round 226: the merged config's default model
    /// (`"model"` in trusted OpenCode layers, or user
    /// `default_model`). The desktop picker selects it
    /// when the user has no saved selection; absent
    /// elsewhere, never guessed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_default: bool,
    /// Round 315: configured input-token limit
    /// (OpenCode `models.<id>.limit.input`), when
    /// declared. Automatic compaction measures
    /// against the smaller of this and `context`,
    /// matching OpenCode's stated rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_limit: Option<u64>,
    /// Round 315: configured cache-read price,
    /// USD per million tokens (OpenCode
    /// `cost.cache_read` / nested
    /// `cost.text.input.cache.read`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_price_per_million: Option<f64>,
    /// Round 315: configured cache-write price,
    /// USD per million tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_price_per_million: Option<f64>,
    /// Round 315: configured tool support
    /// (`capabilities.tools`); `Some(false)`
    /// withholds tool definitions on the wire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools_supported: Option<bool>,
    /// Round 315: configured temperature support
    /// (`capabilities.temperature`);
    /// `Some(false)` withholds the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_supported: Option<bool>,
    /// Round 315: configured input modalities
    /// (`capabilities.input`); empty = undeclared,
    /// never guessed. A declared list without
    /// `image` refuses image attachments before
    /// anything is sent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub input_modalities: Vec<String>,
    /// Round 315: configured output modalities
    /// (`capabilities.output`); empty =
    /// undeclared. Displayed, not enforced —
    /// this client only ever asks for text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output_modalities: Vec<String>,
    /// Round 316: configured context-tiered
    /// pricing bands, sorted by threshold.
    /// Empty = flat pricing only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cost_tiers: Vec<ModelCostTier>,
    /// Round 328: configured model family
    /// (OpenCode `models.<id>.family`, used for
    /// grouping related models). `None` =
    /// undeclared; the model keeps its own place
    /// in the listing, never guessed into a group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// Round 328: configured release date
    /// (OpenCode `models.<id>.releaseDate`,
    /// `YYYY-MM-DD` or `YYYY-MM`), listed beside
    /// the model. It does not sort the listing —
    /// no release-date order is verified here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_date: Option<String>,
}

impl ModelInfo {
    /// Round 315: the window automatic compaction
    /// measures against — `limit.input` capped at
    /// `limit.context` when both are known,
    /// whichever is known otherwise.
    pub fn effective_context(&self) -> Option<u64> {
        match (self.context, self.input_limit) {
            (Some(context), Some(input)) => Some(context.min(input)),
            (context, input) => context.or(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_mode_parse_and_serde() {
        assert_eq!(AgentMode::default(), AgentMode::Build);
        assert_eq!(AgentMode::parse(None), Some(AgentMode::Build));
        assert_eq!(AgentMode::parse(Some("")), Some(AgentMode::Build));
        assert_eq!(AgentMode::parse(Some("build")), Some(AgentMode::Build));
        assert_eq!(AgentMode::parse(Some(" plan ")), Some(AgentMode::Plan));
        assert_eq!(AgentMode::parse(Some("yolo")), None);
        assert_eq!(serde_json::to_string(&AgentMode::Plan).unwrap(), "\"plan\"");
        assert_eq!(
            serde_json::from_str::<AgentMode>("\"build\"").unwrap(),
            AgentMode::Build
        );
        assert!(AgentMode::Plan.is_plan());
        assert!(!AgentMode::Build.is_plan());
    }

    #[test]
    fn plan_suffix_applied_once_build_unchanged() {
        assert_eq!(AgentMode::Build.apply_to_system_prompt("base"), "base");
        let once = AgentMode::Plan.apply_to_system_prompt("base");
        assert!(once.starts_with("base\n\nPLAN MODE:"));
        assert_eq!(AgentMode::Plan.apply_to_system_prompt(&once), once);
        assert_eq!(
            AgentMode::Plan.apply_to_system_prompt(""),
            AgentMode::PLAN_SYSTEM_SUFFIX
        );
    }

    /// Minimal byte strings with real magic headers (content past
    /// the header is filler — validation sniffs, it does not decode
    /// pixels; the provider does that).
    pub(crate) fn fake_png() -> Vec<u8> {
        let mut v = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        v.extend_from_slice(b"filler");
        v
    }

    #[test]
    fn image_sniffing_and_validation() {
        assert_eq!(sniff_image_media_type(&fake_png()), Some("image/png"));
        assert_eq!(
            sniff_image_media_type(&[0xff, 0xd8, 0xff, 0xe0]),
            Some("image/jpeg")
        );
        assert_eq!(sniff_image_media_type(b"GIF89a...."), Some("image/gif"));
        assert_eq!(
            sniff_image_media_type(b"RIFF\x04\x00\x00\x00WEBP"),
            Some("image/webp")
        );
        assert_eq!(sniff_image_media_type(b"MZ\x90\x00"), None);
        assert_eq!(sniff_image_media_type(b""), None);

        let png = image_attachment_from_bytes(&fake_png(), Some("shot.png")).unwrap();
        assert_eq!(png.media_type, "image/png");
        assert!(png.data_url().starts_with("data:image/png;base64,"));
        assert!(validate_image_attachments(std::slice::from_ref(&png)).is_ok());
        assert!(validate_image_attachments(&[]).is_ok());

        // Lying media type, non-image bytes, bad base64, unsupported
        // type and too many images are all refused.
        let mut lying = png.clone();
        lying.media_type = "image/jpeg".into();
        assert!(validate_image_attachments(&[lying])
            .unwrap_err()
            .contains("file content is image/png"));
        let mut junk = png.clone();
        junk.data_base64 = "aGVsbG8=".into(); // "hello"
        assert!(validate_image_attachments(&[junk]).is_err());
        let mut bad64 = png.clone();
        bad64.data_base64 = "!!!not-base64!!!".into();
        assert!(validate_image_attachments(&[bad64])
            .unwrap_err()
            .contains("not valid base64"));
        let mut svg = png.clone();
        svg.media_type = "image/svg+xml".into();
        assert!(validate_image_attachments(&[svg])
            .unwrap_err()
            .contains("unsupported media type"));
        let many = vec![png; MAX_IMAGES_PER_MESSAGE + 1];
        assert!(validate_image_attachments(&many)
            .unwrap_err()
            .contains("too many images"));
        assert!(image_attachment_from_bytes(b"hello", Some("x.png")).is_err());
    }

    fn png_with_dimensions(width: u32, height: u32) -> Vec<u8> {
        let mut v = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        v.extend_from_slice(&13u32.to_be_bytes());
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&width.to_be_bytes());
        v.extend_from_slice(&height.to_be_bytes());
        v.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
        v
    }

    #[test]
    fn image_dimensions_from_headers() {
        // Round 291: header-only dimension parsing for the four
        // supported formats; truncated/malformed headers read None.
        assert_eq!(
            image_dimensions(&png_with_dimensions(640, 480)),
            Some((640, 480))
        );
        assert_eq!(image_dimensions(&fake_png()), None);
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&320u16.to_le_bytes());
        gif.extend_from_slice(&200u16.to_le_bytes());
        assert_eq!(image_dimensions(&gif), Some((320, 200)));
        // JPEG: SOI, APP0 segment, SOF0 with height then width.
        let mut jpg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00];
        jpg.extend_from_slice(&[0xff, 0xc0, 0x00, 0x0b, 0x08]);
        jpg.extend_from_slice(&600u16.to_be_bytes());
        jpg.extend_from_slice(&800u16.to_be_bytes());
        jpg.extend_from_slice(&[1, 1, 0x11, 0]);
        assert_eq!(image_dimensions(&jpg), Some((800, 600)));
        assert_eq!(image_dimensions(&[0xff, 0xd8, 0xff, 0xe0]), None);
        // WebP VP8X: canvas size stored minus one, 24-bit LE.
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&22u32.to_le_bytes());
        webp.extend_from_slice(b"WEBPVP8X");
        webp.extend_from_slice(&10u32.to_le_bytes());
        webp.extend_from_slice(&[0, 0, 0, 0]);
        webp.extend_from_slice(&1023u32.to_le_bytes()[..3]);
        webp.extend_from_slice(&767u32.to_le_bytes()[..3]);
        assert_eq!(image_dimensions(&webp), Some((1024, 768)));
        // WebP VP8L: 0x2f then packed 14-bit (w-1, h-1).
        let mut lossless = b"RIFF".to_vec();
        lossless.extend_from_slice(&17u32.to_le_bytes());
        lossless.extend_from_slice(b"WEBPVP8L");
        lossless.extend_from_slice(&5u32.to_le_bytes());
        lossless.push(0x2f);
        lossless.extend_from_slice(&((99u32) | (49u32 << 14)).to_le_bytes());
        assert_eq!(image_dimensions(&lossless), Some((100, 50)));
    }

    #[test]
    fn configured_image_limits_refuse_instead_of_resizing() {
        // Round 291: unconfigured settings change nothing; a
        // configured limit refuses by field+source (no resize
        // codec), unspecified fields take OpenCode defaults.
        let big = png_with_dimensions(3000, 100);
        assert!(image_attachment_from_bytes(&big, Some("big.png")).is_ok());
        let settings = ImageAttachmentSettings {
            max_width: Some(1000),
            max_width_source: Some("user".into()),
            ..Default::default()
        };
        let err = image_attachment_from_bytes_with_limits(&big, Some("big.png"), Some(&settings))
            .unwrap_err();
        assert!(err.contains("3000x100"), "{err}");
        assert!(err.contains("1000x2000"), "{err}");
        assert!(err.contains("max_width from user"), "{err}");
        assert!(err.contains("no image resize codec"), "{err}");
        // Base64 cap and unreadable dimensions refuse too.
        let tiny = ImageAttachmentSettings {
            auto_resize: Some(false),
            max_base64_bytes: Some(16),
            max_base64_bytes_source: Some("global (opencode)".into()),
            ..Default::default()
        };
        let ok_png = image_attachment_from_bytes(&png_with_dimensions(10, 10), None).unwrap();
        let err = validate_image_attachments_with_limits(&[ok_png], Some(&tiny)).unwrap_err();
        assert!(err.contains("max_base64_bytes"), "{err}");
        assert!(err.contains("auto_resize is off"), "{err}");
        let headerless = image_attachment_from_bytes(&fake_png(), Some("x.png")).unwrap();
        let err =
            validate_image_attachments_with_limits(&[headerless], Some(&settings)).unwrap_err();
        assert!(err.contains("could not be read"), "{err}");
        // Empty settings describe as not configured.
        assert!(ImageAttachmentSettings::default()
            .describe()
            .contains("not configured"));
        assert!(settings.describe().contains("max_width 1000 (from user)"));
    }

    #[test]
    fn image_attachment_bytes_round_trip_and_canonical_base64() {
        // Round 377: ACP staging decodes through core so the
        // sniff/cap validation is the one every surface uses.
        let png = image_attachment_from_bytes(&fake_png(), Some("shot.png")).unwrap();
        assert_eq!(image_attachment_bytes(&png).unwrap(), fake_png());
        for bad in [
            "",
            "aGVsbG8",
            "aGVs bG8=",
            "data:image/png;base64,aGVsbG8=",
            "aGVsbG8=\n",
        ] {
            let mut image = png.clone();
            image.data_base64 = bad.to_string();
            let err = image_attachment_bytes(&image).unwrap_err();
            assert!(err.contains("canonical base64"), "{bad:?} -> {err}");
            assert!(
                !err.contains(bad) || bad.is_empty(),
                "payload echoed: {err}"
            );
        }
        // Canonical base64 of non-image bytes still refuses on
        // the sniff, not just the encoding.
        let mut junk = png.clone();
        junk.data_base64 = "aGVsbG8=".to_string();
        assert!(image_attachment_bytes(&junk).is_err());
    }

    #[test]
    fn message_images_serde_back_compat() {
        // Older stored payloads have no `images` field.
        let old: Message = serde_json::from_str(r#"{"role":"user","content":"hi"}"#).unwrap();
        assert!(old.images.is_empty());
        // Empty images are not serialized (payloads stay as before).
        assert!(!serde_json::to_string(&Message::user("hi"))
            .unwrap()
            .contains("images"));
        let png = image_attachment_from_bytes(&fake_png(), Some("a.png")).unwrap();
        let msg = Message::user_with_images("look", vec![png]);
        let round: Message = serde_json::from_str(&serde_json::to_string(&msg).unwrap()).unwrap();
        assert_eq!(round, msg);
    }
}
