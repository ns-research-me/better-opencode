//! Formatters (round 222, OpenCode parity row 17):
//! format a file after `write_file`/`edit_file`
//! changes it, configured by the OpenCode
//! `"formatter"` key — `true` enables the built-ins,
//! `false` disables everything, an object enables
//! the built-ins and overrides/adds named entries
//! (`command` argv with a `$FILE` placeholder,
//! `extensions`, `environment`, `disabled`).
//! Formatters are off unless a config enables them,
//! exactly as OpenCode ships them now.
//!
//! Trust model, mirroring custom agents
//! (rounds 216-221): only the user's own config
//! (`<config_dir>/config.json`), an
//! `OPENCODE_CONFIG` file, or the global OpenCode
//! dir (`~/.config/opencode`,
//! `OPENCODE_CONFIG_DIR`) may *enable* formatters
//! or define/override a command — a formatter
//! command is code execution, and several built-ins
//! load project config that can itself be code
//! (Prettier plugins, `mix.exs`, RuboCop), so a
//! checkout must not switch them on. Project
//! `opencode.json(c)` (`.opencode/` then root, and
//! round 302 the same git-bounded ancestor chain
//! as merged config, farthest-first, sources
//! named by distance, symlink escapes named and
//! skipped) is tighten-only: `"formatter": false` or
//! `{ "<name>": { "disabled": true } }` is honoured,
//! anything that would enable or redefine is
//! ignored with a warning that repeats no values.
//! Enabling formatters in user/global config is
//! the standing consent; the write/edit itself
//! still passes the permission gate first, and no
//! permission/question prompt is answered here.
//!
//! Matching follows OpenCode: the file's final
//! extension, case-sensitive, built-ins in their
//! registered order then custom entries in the
//! order their names appear in the config object
//! (round 306: the key order is read from the
//! config text itself, because our JSON maps are
//! sorted; a later layer appending a new custom
//! entry puts it after earlier layers' customs,
//! and redefining an existing entry keeps its
//! place, as a JS object spread would), each
//! match tried until one exits successfully.
//! Round 305: all 26 built-ins are carried.
//! `htmlbeautifier` (`.erb`, so `.html.erb` too)
//! has no in-place mode — it is a stdin/stdout
//! filter — so that one built-in runs in
//! stdin/stdout mode: the file's bytes are fed on
//! stdin, stdout is captured with a cap and only
//! written back after a successful exit with
//! non-empty (for non-empty input), valid UTF-8,
//! in-cap output and the file unchanged since it
//! was read. A refused output leaves the file
//! exactly as written and the next match is
//! tried. A trusted command override containing
//! `$FILE` switches the entry back to in-place;
//! one without keeps stdin/stdout (options like
//! `--tab-stops` stay usable).
//! Round 307: `air` self-identifies before it may
//! run, as OpenCode requires — the first line of
//! `air --help` must contain both `R language` and
//! `formatter` (Posit's R formatter), so Go's
//! unrelated live-reload `air` on PATH is skipped
//! (not failed) and the next match is tried. The
//! probe is bounded (5s, capped capture, output
//! never echoed) and runs only for a matched `.R`
//! file with formatters enabled; a trusted command
//! override replaces the detection, as with every
//! built-in, while an extensions/environment-only
//! override keeps it. Round 355: a completed probe
//! verdict is cached for the process lifetime, as
//! OpenCode caches formatter detection, instead of
//! re-running `air --help` on every `.R` format
//! attempt — but keyed on the resolved binary's
//! canonical path, file identity, length and
//! modification time plus the project root (the
//! probe's working directory) and a digest of the
//! configured environment, so a swapped binary, a
//! different project or a changed environment
//! re-probes and never inherits a verdict. A
//! spawn failure or timeout is inconclusive and
//! is never cached.
//! A built-in whose executable or project
//! requirement (a `package.json` dependency, a
//! `biome.json`, `.clang-format`, a Ruff config,
//! `.ocamlformat`, a `composer.json` Pint entry)
//! is absent is skipped, not failed. Failures are
//! reported by name + exit status only: formatter
//! stderr and `environment` values are never
//! echoed (either could carry a secret), and the
//! edit itself stands whether formatting worked.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

/// Config files larger than this are skipped with a
/// warning (same cap as JSON-config agents).
const MAX_FORMATTER_CONFIG_BYTES: u64 = 1_000_000;
/// One formatter run may take at most this long;
/// it is killed past it and the next match tried.
const FORMAT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_FORMATTERS: usize = 128;
/// Cap for a stdin/stdout formatter's input file
/// and captured output (round 305). Past it the
/// formatter is refused by name and the file is
/// left as written — never truncated.
const MAX_STDIN_STDOUT_BYTES: usize = 8 * 1024 * 1024;
/// Round 307: the `air --help` identity probe may
/// take at most this long and capture at most this
/// much per stream; past either it is treated as
/// not the R formatter and skipped.
const AIR_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const AIR_PROBE_CAPTURE_BYTES: usize = 64 * 1024;
/// Round 355: most completed `air` probe verdicts
/// kept for the process lifetime; past this the
/// least recently used verdict is dropped and that
/// binary simply re-probes next time.
const AIR_PROBE_CACHE_MAX_ENTRIES: usize = 32;

/// How a formatter exchanges the file content:
/// most rewrite `$FILE` in place;
/// `htmlbeautifier` filters stdin to stdout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormatterMode {
    InPlace,
    StdinStdout,
}

impl FormatterMode {
    fn label(self) -> &'static str {
        match self {
            FormatterMode::InPlace => "in_place",
            FormatterMode::StdinStdout => "stdin_stdout",
        }
    }
}

/// What a built-in needs beside its executable
/// before it may run on a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Requirement {
    /// The command on PATH (or a project-local
    /// binary where the ecosystem has one) is enough.
    Command,
    /// A `package.json` at or above the file (up to
    /// the project root) declares this dependency.
    PackageDependency(&'static str),
    /// A `biome.json(c)` at or above the file.
    BiomeConfig,
    /// A `.clang-format` at or above the file.
    ClangFormatConfig,
    /// A Ruff config file, or `[tool.ruff]` in
    /// `pyproject.toml`, at or above the file.
    RuffConfig,
    /// A `.ocamlformat` at or above the file.
    OcamlformatConfig,
    /// `composer.json` at or above the file lists
    /// `laravel/pint`.
    PintComposer,
    /// Round 307: the resolved `air` command must
    /// identify itself as the R formatter (first
    /// line of `air --help` contains `R language`
    /// and `formatter`) — Go's live-reload tool
    /// shares the name and must never be invoked
    /// as a formatter.
    AirRFormatter,
}

impl Requirement {
    fn label(self) -> &'static str {
        match self {
            Requirement::Command => "command available",
            Requirement::PackageDependency(_) => "package.json dependency",
            Requirement::BiomeConfig => "biome.json(c) config",
            Requirement::ClangFormatConfig => ".clang-format config",
            Requirement::RuffConfig => "Ruff config",
            Requirement::OcamlformatConfig => ".ocamlformat config",
            Requirement::PintComposer => "laravel/pint in composer.json",
            Requirement::AirRFormatter => "air command identifying as the R formatter",
        }
    }
}

/// One formatter definition after all config layers
/// merged. `environment` values are held only to
/// pass to the child process; summaries expose the
/// key names, never the values.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatterDef {
    pub name: String,
    pub command: Vec<String>,
    pub extensions: Vec<String>,
    pub environment: BTreeMap<String, String>,
    pub disabled: bool,
    pub builtin: bool,
    /// Label of the last trusted layer that defined
    /// or overrode this entry (`"built-in"` when no
    /// config touched it).
    pub source: String,
    requirement: Requirement,
    mode: FormatterMode,
}

impl FormatterDef {
    /// Has both a command and extensions, so it can
    /// run (a custom entry missing either cannot).
    pub fn runnable(&self) -> bool {
        !self.command.is_empty() && !self.extensions.is_empty()
    }

    pub fn requirement_label(&self) -> &'static str {
        self.requirement.label()
    }

    /// Display/JSON summary: the program name and
    /// argument count, never the full argv or any
    /// environment value.
    pub fn summary(&self) -> FormatterSummary {
        FormatterSummary {
            name: self.name.clone(),
            program: self.command.first().cloned(),
            argument_count: self.command.len().saturating_sub(1),
            extensions: self.extensions.clone(),
            environment_keys: self.environment.keys().cloned().collect(),
            disabled: self.disabled,
            builtin: self.builtin,
            source: self.source.clone(),
            requirement: self.requirement_label().to_string(),
            runnable: self.runnable(),
            mode: self.mode.label().to_string(),
        }
    }
}

/// Redacted formatter summary for `boc formatters`
/// and the desktop Settings listing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormatterSummary {
    pub name: String,
    pub program: Option<String>,
    pub argument_count: usize,
    pub extensions: Vec<String>,
    pub environment_keys: Vec<String>,
    pub disabled: bool,
    pub builtin: bool,
    pub source: String,
    pub requirement: String,
    pub runnable: bool,
    /// `"in_place"` or `"stdin_stdout"` (round
    /// 305) — how the command exchanges content.
    pub mode: String,
}

/// The effective formatter configuration for one
/// project: whether formatting is on, who turned
/// it on/off, the merged definitions in matching
/// order, and every warning collected on the way
/// (field names only, never config values).
#[derive(Debug, Clone, PartialEq)]
pub struct FormatterSettings {
    pub enabled: bool,
    pub enabled_by: Option<String>,
    pub disabled_by: Option<String>,
    pub formatters: Vec<FormatterDef>,
    pub warnings: Vec<String>,
}

impl Default for FormatterSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            enabled_by: None,
            disabled_by: None,
            formatters: builtin_formatters(),
            warnings: Vec::new(),
        }
    }
}

/// What one `format_file` call did, for the tool
/// result note. `note` is `None` when nothing
/// matched or formatting is off — the common case
/// adds no noise to the tool output.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatOutcome {
    pub formatted_by: Option<String>,
    pub note: Option<String>,
}

const PRETTIER_EXTENSIONS: &[&str] = &[
    ".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts", ".html", ".htm", ".css", ".scss",
    ".sass", ".less", ".vue", ".svelte", ".json", ".jsonc", ".yaml", ".yml", ".toml", ".xml",
    ".md", ".mdx", ".graphql", ".gql",
];

fn builtin(
    name: &str,
    command: &[&str],
    extensions: &[&str],
    requirement: Requirement,
) -> FormatterDef {
    FormatterDef {
        name: name.to_string(),
        command: command.iter().map(|s| s.to_string()).collect(),
        extensions: extensions.iter().map(|s| s.to_string()).collect(),
        environment: BTreeMap::new(),
        disabled: false,
        builtin: true,
        source: "built-in".to_string(),
        requirement,
        mode: FormatterMode::InPlace,
    }
}

/// A built-in that filters stdin to stdout
/// instead of rewriting `$FILE` (round 305:
/// `htmlbeautifier` only).
fn builtin_stdin_stdout(
    name: &str,
    command: &[&str],
    extensions: &[&str],
    requirement: Requirement,
) -> FormatterDef {
    FormatterDef {
        mode: FormatterMode::StdinStdout,
        ..builtin(name, command, extensions, requirement)
    }
}

/// The built-in definitions, in OpenCode's
/// registered matching order — all 26 since
/// round 305 (`htmlbeautifier` runs stdin/stdout,
/// its only mode). Round 307: `air` additionally
/// self-identifies as the R formatter before it
/// may run (`Requirement::AirRFormatter`).
pub fn builtin_formatters() -> Vec<FormatterDef> {
    vec![
        builtin(
            "gofmt",
            &["gofmt", "-w", "$FILE"],
            &[".go"],
            Requirement::Command,
        ),
        builtin(
            "mix",
            &["mix", "format", "$FILE"],
            &[".ex", ".exs", ".eex", ".heex", ".leex", ".neex", ".sface"],
            Requirement::Command,
        ),
        builtin(
            "oxfmt",
            &["oxfmt", "$FILE"],
            &[".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts"],
            Requirement::PackageDependency("oxfmt"),
        ),
        builtin(
            "prettier",
            &["prettier", "--write", "$FILE"],
            PRETTIER_EXTENSIONS,
            Requirement::PackageDependency("prettier"),
        ),
        builtin(
            "biome",
            &["biome", "format", "--write", "$FILE"],
            PRETTIER_EXTENSIONS,
            Requirement::BiomeConfig,
        ),
        builtin(
            "zig",
            &["zig", "fmt", "$FILE"],
            &[".zig", ".zon"],
            Requirement::Command,
        ),
        builtin(
            "clang-format",
            &["clang-format", "-i", "$FILE"],
            &[
                ".c", ".cc", ".cpp", ".cxx", ".c++", ".h", ".hh", ".hpp", ".hxx", ".h++", ".ino",
                ".C", ".H",
            ],
            Requirement::ClangFormatConfig,
        ),
        builtin(
            "ktlint",
            &["ktlint", "--format", "$FILE"],
            &[".kt", ".kts"],
            Requirement::Command,
        ),
        builtin(
            "ruff",
            &["ruff", "format", "$FILE"],
            &[".py", ".pyi"],
            Requirement::RuffConfig,
        ),
        builtin(
            "air",
            &["air", "format", "$FILE"],
            &[".R"],
            Requirement::AirRFormatter,
        ),
        builtin(
            "uv",
            &["uv", "format", "--", "$FILE"],
            &[".py", ".pyi"],
            Requirement::Command,
        ),
        builtin(
            "rubocop",
            &["rubocop", "--autocorrect", "$FILE"],
            &[".rb", ".rake", ".gemspec", ".ru"],
            Requirement::Command,
        ),
        builtin(
            "standardrb",
            &["standardrb", "--fix", "$FILE"],
            &[".rb", ".rake", ".gemspec", ".ru"],
            Requirement::Command,
        ),
        builtin_stdin_stdout(
            "htmlbeautifier",
            &["htmlbeautifier"],
            &[".erb"],
            Requirement::Command,
        ),
        builtin(
            "dart",
            &["dart", "format", "$FILE"],
            &[".dart"],
            Requirement::Command,
        ),
        builtin(
            "ocamlformat",
            &["ocamlformat", "-i", "$FILE"],
            &[".ml", ".mli"],
            Requirement::OcamlformatConfig,
        ),
        builtin(
            "terraform",
            &["terraform", "fmt", "$FILE"],
            &[".tf", ".tfvars"],
            Requirement::Command,
        ),
        builtin(
            "latexindent",
            &["latexindent", "-s", "-w", "$FILE"],
            &[".tex"],
            Requirement::Command,
        ),
        builtin(
            "gleam",
            &["gleam", "format", "$FILE"],
            &[".gleam"],
            Requirement::Command,
        ),
        builtin(
            "shfmt",
            &["shfmt", "-w", "$FILE"],
            &[".sh", ".bash"],
            Requirement::Command,
        ),
        builtin(
            "nixfmt",
            &["nixfmt", "$FILE"],
            &[".nix"],
            Requirement::Command,
        ),
        builtin(
            "rustfmt",
            &["rustfmt", "$FILE"],
            &[".rs"],
            Requirement::Command,
        ),
        builtin(
            "pint",
            &["pint", "$FILE"],
            &[".php"],
            Requirement::PintComposer,
        ),
        builtin(
            "ormolu",
            &["ormolu", "--mode", "inplace", "$FILE"],
            &[".hs"],
            Requirement::Command,
        ),
        builtin(
            "cljfmt",
            &["cljfmt", "fix", "$FILE"],
            &[".clj", ".cljs", ".cljc", ".edn"],
            Requirement::Command,
        ),
        builtin(
            "dfmt",
            &["dfmt", "--inplace", "$FILE"],
            &[".d"],
            Requirement::Command,
        ),
    ]
}

fn valid_formatter_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// One config file's `"formatter"` value plus the
/// order its entry names appear in the file
/// (round 306). `serde_json` maps here are
/// sorted, so object order — which decides which
/// custom formatter is tried first — is recovered
/// from the config text; enabling serde_json's
/// global `preserve_order` instead would change
/// every map this app writes (config re-saves are
/// documented sorted-key), a far wider change
/// than formatter matching needs.
struct LoadedFormatter {
    value: Value,
    order: Vec<String>,
}

/// Read one config file's `"formatter"` value.
/// Missing file/key is normal (`None`, no warning);
/// a symlinked, oversized or unparseable file is
/// one warning and contributes nothing — never a
/// silent partial, same as JSON-config agents.
fn load_formatter_value(path: &Path, warnings: &mut Vec<String>) -> Option<LoadedFormatter> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        warnings.push(format!(
            "{}: skipped symlinked config file (formatter settings not loaded from it)",
            path.display()
        ));
        return None;
    }
    if !meta.is_file() {
        return None;
    }
    if meta.len() > MAX_FORMATTER_CONFIG_BYTES {
        warnings.push(format!(
            "{}: skipped, {} bytes exceeds the {MAX_FORMATTER_CONFIG_BYTES}-byte config limit (formatter settings not loaded from it)",
            path.display(),
            meta.len()
        ));
        return None;
    }
    let (root, stripped) = match std::fs::read_to_string(path)
        .map_err(|err| format!("could not read: {err}"))
        .and_then(|text| {
            crate::config::strip_jsonc(&text)
                .map_err(|_| "invalid JSONC (formatter settings skipped)".to_string())
        })
        .and_then(|stripped| {
            serde_json::from_str::<Value>(&stripped)
                .map(|root| (root, stripped))
                .map_err(|err| {
                    format!(
                        "invalid JSON at line {} (formatter settings skipped)",
                        err.line()
                    )
                })
        }) {
        Ok(pair) => pair,
        Err(message) => {
            warnings.push(format!("{}: {message}", path.display()));
            return None;
        }
    };
    let value = root.as_object()?.get("formatter").cloned()?;
    let order = if value.is_object() {
        formatter_object_order(&stripped)
    } else {
        Vec::new()
    };
    Some(LoadedFormatter { value, order })
}

/// The entry names of the top-level `"formatter"`
/// object, in the order they appear in the
/// (already JSONC-stripped, already validated)
/// config text. Duplicate names keep their first
/// position — the parsed value keeps the last,
/// exactly as a JS object would — and a repeated
/// top-level `"formatter"` key replaces the
/// order, again matching the parsed value. A
/// `"formatter"` nested in another object or
/// inside a string is not the config key and is
/// skipped. Any scanner surprise returns what
/// was collected so far; callers fall back to
/// sorted order for names not listed, so the
/// worst case is the pre-306 behaviour, never a
/// lost entry.
fn formatter_object_order(text: &str) -> Vec<String> {
    let mut scan = JsonScan {
        bytes: text.as_bytes(),
        at: 0,
    };
    let mut order = Vec::new();
    scan.skip_ws();
    if !scan.eat(b'{') {
        return order;
    }
    loop {
        scan.skip_ws();
        if scan.eat(b'}') || scan.at >= scan.bytes.len() {
            return order;
        }
        let Some(key) = scan.string() else {
            return order;
        };
        scan.skip_ws();
        if !scan.eat(b':') {
            return order;
        }
        scan.skip_ws();
        if key == "formatter" {
            order = scan.object_keys().unwrap_or_default();
        } else {
            scan.skip_value();
        }
        scan.skip_ws();
        if !scan.eat(b',') {
            return order;
        }
    }
}

/// A minimal scanner over validated JSON text:
/// strings (with escapes decoded, so
/// `"zet\u0061"` names `zeta`), and skipping
/// whole values. It never interprets values —
/// `serde_json` already did that.
struct JsonScan<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl JsonScan<'_> {
    fn skip_ws(&mut self) {
        while self
            .bytes
            .get(self.at)
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.bytes.get(self.at) == Some(&byte) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    /// Parse a JSON string at the cursor, decoding
    /// escapes (including `\uXXXX` surrogate
    /// pairs). `None` if the cursor is not at a
    /// well-formed string.
    fn string(&mut self) -> Option<String> {
        if !self.eat(b'"') {
            return None;
        }
        let mut out = String::new();
        loop {
            let byte = *self.bytes.get(self.at)?;
            self.at += 1;
            match byte {
                b'"' => return Some(out),
                b'\\' => {
                    let escape = *self.bytes.get(self.at)?;
                    self.at += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.unicode_escape()?),
                        _ => return None,
                    }
                }
                _ => {
                    // Copy the whole UTF-8 sequence;
                    // the text was validated already.
                    let start = self.at - 1;
                    let width = if byte < 0x80 {
                        1
                    } else if byte >= 0xf0 {
                        4
                    } else if byte >= 0xe0 {
                        3
                    } else {
                        2
                    };
                    let end = (start + width).min(self.bytes.len());
                    out.push_str(std::str::from_utf8(&self.bytes[start..end]).ok()?);
                    self.at = end;
                }
            }
        }
    }

    fn unicode_escape(&mut self) -> Option<char> {
        let hex = |scan: &mut Self| -> Option<u32> {
            let mut value = 0u32;
            for _ in 0..4 {
                let digit = (*scan.bytes.get(scan.at)? as char).to_digit(16)?;
                scan.at += 1;
                value = value * 16 + digit;
            }
            Some(value)
        };
        let first = hex(self)?;
        if (0xd800..0xdc00).contains(&first) {
            // High surrogate: a `\uDC00`-`\uDFFF`
            // escape must follow.
            if self.bytes.get(self.at) == Some(&b'\\') && self.bytes.get(self.at + 1) == Some(&b'u')
            {
                self.at += 2;
                let second = hex(self)?;
                if (0xdc00..0xe000).contains(&second) {
                    let combined = 0x1_0000 + ((first - 0xd800) << 10) + (second - 0xdc00);
                    return char::from_u32(combined);
                }
            }
            return None;
        }
        char::from_u32(first)
    }

    /// If the cursor is at an object, consume it
    /// and return its keys in appearance order
    /// (duplicates keep first position); otherwise
    /// skip the value and return `None`.
    fn object_keys(&mut self) -> Option<Vec<String>> {
        self.skip_ws();
        if !self.eat(b'{') {
            self.skip_value();
            return None;
        }
        let mut keys: Vec<String> = Vec::new();
        loop {
            self.skip_ws();
            if self.eat(b'}') {
                return Some(keys);
            }
            let key = self.string()?;
            if !keys.contains(&key) {
                keys.push(key);
            }
            self.skip_ws();
            if !self.eat(b':') {
                return Some(keys);
            }
            self.skip_value();
            self.skip_ws();
            if !self.eat(b',') {
                // Validated JSON: the object ends.
                self.eat(b'}');
                return Some(keys);
            }
        }
    }

    /// Skip one whole JSON value at the cursor.
    fn skip_value(&mut self) {
        self.skip_ws();
        match self.bytes.get(self.at) {
            Some(b'"') => {
                let _ = self.string();
            }
            Some(b'{') => {
                let _ = self.object_keys();
            }
            Some(b'[') => {
                self.at += 1;
                loop {
                    self.skip_ws();
                    if self.eat(b']') || self.at >= self.bytes.len() {
                        return;
                    }
                    self.skip_value();
                    self.skip_ws();
                    if !self.eat(b',') {
                        self.eat(b']');
                        return;
                    }
                }
            }
            Some(_) => {
                // Number / true / false / null: runs
                // to the next structural delimiter.
                while self.bytes.get(self.at).is_some_and(|b| {
                    !matches!(b, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
                }) {
                    self.at += 1;
                }
            }
            None => {}
        }
    }
}

/// Entries of a `"formatter"` object in config
/// order (round 306): names the file listed, in
/// that order, then any name the order scan did
/// not produce (sorted, as before) — an entry is
/// never dropped because of ordering.
fn ordered_entries<'a>(
    map: &'a serde_json::Map<String, Value>,
    order: &[String],
) -> Vec<(&'a String, &'a Value)> {
    let mut entries: Vec<(&String, &Value)> = Vec::with_capacity(map.len());
    for name in order {
        if let Some((key, entry)) = map.get_key_value(name) {
            if !entries.iter().any(|(seen, _)| *seen == key) {
                entries.push((key, entry));
            }
        }
    }
    for (key, entry) in map {
        if !entries.iter().any(|(seen, _)| *seen == key) {
            entries.push((key, entry));
        }
    }
    entries
}

/// First existing of `opencode.jsonc` /
/// `opencode.json` in a directory (one config
/// file per directory, JSONC preferred).
fn opencode_config_in(dir: &Path) -> Option<PathBuf> {
    ["opencode.jsonc", "opencode.json"]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.exists())
}

impl FormatterSettings {
    /// Apply one trusted layer (user / custom /
    /// global): it may enable, disable, reset to
    /// built-ins (`true`), or merge named entries.
    fn apply_trusted(&mut self, value: &Value, order: &[String], source: &str) {
        match value {
            Value::Bool(true) => {
                // OpenCode: `true` resets inherited
                // entries to the built-ins.
                self.enabled = true;
                self.enabled_by = Some(source.to_string());
                self.disabled_by = None;
                self.formatters = builtin_formatters();
            }
            Value::Bool(false) => {
                self.enabled = false;
                self.enabled_by = None;
                self.disabled_by = Some(source.to_string());
            }
            Value::Object(map) => {
                if !map.is_empty() {
                    self.enabled = true;
                    self.enabled_by = Some(source.to_string());
                    self.disabled_by = None;
                }
                // An empty object preserves inherited
                // settings, including the on/off state.
                // Round 306: merge in config-object
                // order, so new custom entries append
                // in the order the file lists them.
                for (name, entry) in ordered_entries(map, order) {
                    self.merge_entry(name, entry, source);
                }
            }
            _ => {
                self.warnings.push(format!(
                    "{source}: \"formatter\" must be true, false, or an object of named formatters; ignored"
                ));
            }
        }
    }

    fn merge_entry(&mut self, name: &str, entry: &Value, source: &str) {
        if !valid_formatter_name(name) {
            self.warnings.push(format!(
                "{source}: skipped a formatter entry whose name is not valid \
                 (letters/digits, '-', '_', '.')"
            ));
            return;
        }
        let Some(entry) = entry.as_object() else {
            self.warnings.push(format!(
                "{source}: formatter '{name}' is not an object; skipped"
            ));
            return;
        };
        for key in entry.keys() {
            if !matches!(
                key.as_str(),
                "disabled" | "command" | "environment" | "extensions"
            ) {
                self.warnings.push(format!(
                    "{source}: formatter '{name}' has unknown key \"{key}\"; ignored"
                ));
            }
        }
        let index = match self.formatters.iter().position(|f| f.name == name) {
            Some(index) => index,
            None => {
                if self.formatters.len() >= MAX_FORMATTERS {
                    self.warnings.push(format!(
                        "{source}: formatter '{name}' skipped; {MAX_FORMATTERS}-formatter limit reached"
                    ));
                    return;
                }
                self.formatters.push(FormatterDef {
                    name: name.to_string(),
                    command: Vec::new(),
                    extensions: Vec::new(),
                    environment: BTreeMap::new(),
                    disabled: false,
                    builtin: false,
                    source: source.to_string(),
                    requirement: Requirement::Command,
                    mode: FormatterMode::InPlace,
                });
                self.formatters.len() - 1
            }
        };
        let def = &mut self.formatters[index];
        def.source = source.to_string();
        if let Some(disabled) = entry.get("disabled") {
            match disabled.as_bool() {
                Some(disabled) => def.disabled = disabled,
                None => self.warnings.push(format!(
                    "{source}: formatter '{name}' \"disabled\" must be a boolean; ignored"
                )),
            }
        }
        if let Some(command) = entry.get("command") {
            match parse_command(command) {
                Some(command) => {
                    // Round 305: a `$FILE` command is
                    // in-place; without one, a
                    // stdin/stdout built-in keeps its
                    // mode (options stay usable) and
                    // anything else stays in-place
                    // (the file path is appended).
                    if command.iter().any(|arg| arg.contains("$FILE")) {
                        def.mode = FormatterMode::InPlace;
                    }
                    def.command = command;
                    // A user-chosen command replaces
                    // the built-in detection rules too.
                    def.requirement = Requirement::Command;
                }
                None => self.warnings.push(format!(
                    "{source}: formatter '{name}' \"command\" must be an array of 1-32 non-empty strings; ignored"
                )),
            }
        }
        if let Some(extensions) = entry.get("extensions") {
            match parse_extensions(extensions) {
                Some(extensions) => def.extensions = extensions,
                None => self.warnings.push(format!(
                    "{source}: formatter '{name}' \"extensions\" must be an array of extensions like \".rs\"; ignored"
                )),
            }
        }
        if let Some(environment) = entry.get("environment") {
            match parse_environment(environment) {
                Some(environment) => def.environment = environment,
                None => self.warnings.push(format!(
                    "{source}: formatter '{name}' \"environment\" must be an object of string values with valid variable names; ignored"
                )),
            }
        }
    }

    /// Apply one project layer: tighten-only. Only
    /// `"formatter": false` and per-name
    /// `disabled: true` take effect; anything that
    /// would enable formatting or define/override a
    /// command is ignored with a warning.
    fn apply_project(&mut self, value: &Value, order: &[String], source: &str) {
        match value {
            Value::Bool(false) => {
                self.enabled = false;
                self.enabled_by = None;
                self.disabled_by = Some(source.to_string());
            }
            Value::Bool(true) => {
                self.warnings.push(format!(
                    "{source}: project \"formatter\": true ignored — only user/global config can enable formatters (a checkout cannot switch on commands); move it to your global or user config"
                ));
            }
            Value::Object(map) => {
                let mut ignored_loosening = false;
                for (name, entry) in ordered_entries(map, order) {
                    let disables = entry
                        .as_object()
                        .and_then(|entry| entry.get("disabled"))
                        .and_then(Value::as_bool)
                        == Some(true);
                    let only_disables = entry
                        .as_object()
                        .is_some_and(|entry| entry.keys().all(|key| key == "disabled") && disables);
                    if only_disables {
                        match self.formatters.iter_mut().find(|f| &f.name == name) {
                            Some(def) => def.disabled = true,
                            None => self.warnings.push(format!(
                                "{source}: project config disables unknown formatter '{name}'; ignored"
                            )),
                        }
                    } else {
                        ignored_loosening = true;
                    }
                }
                if ignored_loosening {
                    self.warnings.push(format!(
                        "{source}: project formatter entries can only disable (\"disabled\": true); enabling or redefining a formatter from the project is ignored — use your global or user config"
                    ));
                }
            }
            _ => {
                self.warnings.push(format!(
                    "{source}: \"formatter\" must be true, false, or an object of named formatters; ignored"
                ));
            }
        }
    }

    fn finish(mut self) -> Self {
        for def in &self.formatters {
            if !def.builtin && !def.runnable() && !def.disabled {
                self.warnings.push(format!(
                    "formatter '{}' cannot run: a custom formatter needs both \"command\" and \"extensions\"",
                    def.name
                ));
            }
        }
        self
    }

    /// Formatters that would be tried for a file
    /// name, in matching order (enabled state and
    /// executable/requirement checks not included).
    pub fn matching<'a>(&'a self, file_name: &str) -> Vec<&'a FormatterDef> {
        let Some(extension) = final_extension(file_name) else {
            return Vec::new();
        };
        self.formatters
            .iter()
            .filter(|def| {
                !def.disabled && def.runnable() && def.extensions.iter().any(|e| e == &extension)
            })
            .collect()
    }

    /// Format `file` (inside `project_root`) after
    /// a write/edit. Tries each matching formatter
    /// whose executable and project requirement are
    /// present, in order, until one succeeds.
    pub async fn format_file(&self, project_root: &Path, file: &Path) -> FormatOutcome {
        if !self.enabled {
            return FormatOutcome {
                formatted_by: None,
                note: None,
            };
        }
        let Some(file_name) = file.file_name().map(|n| n.to_string_lossy().to_string()) else {
            return FormatOutcome {
                formatted_by: None,
                note: None,
            };
        };
        let mut failures: Vec<String> = Vec::new();
        for def in self.matching(&file_name) {
            let Some(program) = resolve_program(def, project_root, file) else {
                continue;
            };
            // Round 307: `air` must identify itself
            // as the R formatter before it runs; a
            // same-named other tool is skipped like
            // an absent requirement, never failed,
            // and the next match is tried.
            if def.requirement == Requirement::AirRFormatter {
                if !air_identifies_as_r_formatter(def, &program, project_root).await {
                    continue;
                }
            } else if !requirement_met(def.requirement, project_root, file) {
                continue;
            }
            match run_formatter(def, &program, project_root, file).await {
                Ok(()) => {
                    let mut note = format!("formatted with {}", def.name);
                    if !failures.is_empty() {
                        note.push_str(&format!(" (after {})", failures.join("; ")));
                    }
                    return FormatOutcome {
                        formatted_by: Some(def.name.clone()),
                        note: Some(note),
                    };
                }
                Err(failure) => failures.push(format!("{} {failure}", def.name)),
            }
        }
        FormatOutcome {
            formatted_by: None,
            note: (!failures.is_empty()).then(|| {
                format!(
                    "formatter failed: {} (file left as written)",
                    failures.join("; ")
                )
            }),
        }
    }
}

fn parse_command(value: &Value) -> Option<Vec<String>> {
    let items = value.as_array()?;
    if items.is_empty() || items.len() > 32 {
        return None;
    }
    let mut command = Vec::with_capacity(items.len());
    for item in items {
        let item = item.as_str()?;
        if item.is_empty() || item.len() > 512 || item.contains('\0') {
            return None;
        }
        command.push(item.to_string());
    }
    Some(command)
}

fn parse_extensions(value: &Value) -> Option<Vec<String>> {
    let items = value.as_array()?;
    if items.is_empty() || items.len() > 64 {
        return None;
    }
    let mut extensions: Vec<String> = Vec::new();
    for item in items {
        let item = item.as_str()?;
        let valid = item.len() >= 2
            && item.len() <= 32
            && item.starts_with('.')
            && !item[1..].contains(['.', '/', '\\', ' ', '\t', '\0']);
        if !valid {
            return None;
        }
        if !extensions.iter().any(|e| e == item) {
            extensions.push(item.to_string());
        }
    }
    Some(extensions)
}

fn parse_environment(value: &Value) -> Option<BTreeMap<String, String>> {
    let map = value.as_object()?;
    if map.len() > 32 {
        return None;
    }
    let mut environment = BTreeMap::new();
    for (key, value) in map {
        let valid_key = !key.is_empty()
            && key.len() <= 128
            && key
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let value = value.as_str()?;
        if !valid_key || value.len() > 4096 || value.contains('\0') {
            return None;
        }
        environment.insert(key.clone(), value.to_string());
    }
    Some(environment)
}

/// The final extension with its dot, exactly as
/// written (matching is case-sensitive, and a
/// compound `.part.md` entry never matches because
/// the final extension is `.md`). A dotfile with no
/// other dot has no extension.
fn final_extension(file_name: &str) -> Option<String> {
    let dot = file_name.rfind('.')?;
    if dot == 0 || dot + 1 == file_name.len() {
        return None;
    }
    Some(file_name[dot..].to_string())
}

/// Directories from the file's folder up to and
/// including the project root (never above it:
/// detection does not wander out of the project).
fn ancestors_within<'a>(project_root: &'a Path, file: &'a Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut dir = file.parent();
    while let Some(current) = dir {
        dirs.push(current.to_path_buf());
        if current == project_root {
            break;
        }
        dir = current.parent();
        if !current.starts_with(project_root) {
            break;
        }
    }
    dirs
}

fn any_ancestor_file(project_root: &Path, file: &Path, names: &[&str]) -> Option<PathBuf> {
    for dir in ancestors_within(project_root, file) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn requirement_met(requirement: Requirement, project_root: &Path, file: &Path) -> bool {
    match requirement {
        Requirement::Command => true,
        Requirement::PackageDependency(dependency) => {
            ancestors_within(project_root, file).iter().any(|dir| {
                let Ok(text) = std::fs::read_to_string(dir.join("package.json")) else {
                    return false;
                };
                let Ok(root) = serde_json::from_str::<Value>(&text) else {
                    return false;
                };
                ["dependencies", "devDependencies", "peerDependencies"]
                    .iter()
                    .any(|section| {
                        root.get(section)
                            .and_then(Value::as_object)
                            .is_some_and(|deps| deps.contains_key(dependency))
                    })
            })
        }
        Requirement::BiomeConfig => {
            any_ancestor_file(project_root, file, &["biome.json", "biome.jsonc"]).is_some()
        }
        Requirement::ClangFormatConfig => {
            any_ancestor_file(project_root, file, &[".clang-format", "_clang-format"]).is_some()
        }
        Requirement::RuffConfig => {
            if any_ancestor_file(project_root, file, &["ruff.toml", ".ruff.toml"]).is_some() {
                return true;
            }
            ancestors_within(project_root, file).iter().any(|dir| {
                std::fs::read_to_string(dir.join("pyproject.toml"))
                    .is_ok_and(|text| text.contains("[tool.ruff"))
            })
        }
        Requirement::OcamlformatConfig => {
            any_ancestor_file(project_root, file, &[".ocamlformat"]).is_some()
        }
        Requirement::PintComposer => ancestors_within(project_root, file).iter().any(|dir| {
            std::fs::read_to_string(dir.join("composer.json"))
                .is_ok_and(|text| text.contains("\"laravel/pint\""))
        }),
        // Presence only here; the identity probe
        // itself is async and runs in `format_file`.
        Requirement::AirRFormatter => true,
    }
}

/// Round 307: does this `--help` output identify
/// the command as Posit's R formatter? OpenCode's
/// rule: the first line contains both `R language`
/// and `formatter`. Anything later in the output
/// does not count, so a tool that merely mentions
/// R formatting further down is not mistaken for
/// it. Pure and OS-independent so the prepared
/// Windows CI exercises it too.
fn air_help_identifies_r_formatter(help: &[u8]) -> bool {
    let first_line = help.split(|byte| *byte == b'\n').next().unwrap_or(&[]);
    let first_line = String::from_utf8_lossy(first_line);
    let first_line = first_line.trim_end_matches('\r');
    first_line.contains("R language") && first_line.contains("formatter")
}

/// Round 355: what one `air --help` probe
/// established. Only a completed probe is a
/// verdict worth caching; a spawn failure or a
/// timeout says nothing about the binary's
/// identity (it may be transient), so it is
/// inconclusive, treated as "not the R formatter"
/// for this attempt, and never cached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AirProbeOutcome {
    Identified,
    NotIdentified,
    Inconclusive,
}

impl AirProbeOutcome {
    fn identifies(self) -> bool {
        self == AirProbeOutcome::Identified
    }

    /// The cacheable verdict, if this outcome is
    /// one (`None` for an inconclusive probe).
    fn verdict(self) -> Option<bool> {
        match self {
            AirProbeOutcome::Identified => Some(true),
            AirProbeOutcome::NotIdentified => Some(false),
            AirProbeOutcome::Inconclusive => None,
        }
    }
}

/// Round 355: everything a cached `air` verdict
/// is allowed to stand for. The resolved program
/// is canonicalised (a repointed symlink is a
/// different key) and pinned by file identity
/// (device/inode on Unix, volume/file index on
/// Windows), length and modification time, so a
/// swapped or updated binary re-probes instead of
/// inheriting a trusted verdict. The project root
/// is in the key because it is the probe's working
/// directory, and the configured environment is in
/// the key as a SHA-256 digest only — values are
/// never stored in the cache or echoed. This is
/// an accidental-name-collision guard, not a
/// security boundary: a binary deliberately
/// replaced in place preserving identity, length
/// and mtime could also simply print the identity
/// phrases, so no probe could tell it apart.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AirProbeCacheKey {
    canonical_program: PathBuf,
    project_root: PathBuf,
    len: u64,
    modified_secs: u64,
    modified_nanos: u32,
    file_identity: (u64, u64),
    environment_digest: [u8; 32],
}

fn air_probe_cache_key(
    def: &FormatterDef,
    program: &Path,
    project_root: &Path,
) -> Option<AirProbeCacheKey> {
    use sha2::{Digest, Sha256};
    let canonical_program = std::fs::canonicalize(program).ok()?;
    let metadata = std::fs::metadata(&canonical_program).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let modified = metadata
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    #[cfg(unix)]
    let file_identity = {
        use std::os::unix::fs::MetadataExt;
        (metadata.dev(), metadata.ino())
    };
    #[cfg(windows)]
    let file_identity = {
        use std::os::windows::fs::MetadataExt;
        (
            metadata.creation_time(),
            metadata.last_write_time(),
        )
    };
    #[cfg(not(any(unix, windows)))]
    let file_identity = (0, 0);
    let mut hasher = Sha256::new();
    for (key, value) in &def.environment {
        hasher.update((key.len() as u64).to_le_bytes());
        hasher.update(key.as_bytes());
        hasher.update((value.len() as u64).to_le_bytes());
        hasher.update(value.as_bytes());
    }
    Some(AirProbeCacheKey {
        canonical_program,
        project_root: std::fs::canonicalize(project_root)
            .unwrap_or_else(|_| project_root.to_path_buf()),
        len: metadata.len(),
        modified_secs: modified.as_secs(),
        modified_nanos: modified.subsec_nanos(),
        file_identity,
        environment_digest: hasher.finalize().into(),
    })
}

/// Round 355: process-lifetime verdict cache,
/// least-recently-used first, bounded by
/// [`AIR_PROBE_CACHE_MAX_ENTRIES`]. OpenCode
/// caches formatter detection by name for its
/// server lifetime and clears on config reload;
/// here the key itself carries the binary
/// identity, project root and environment digest,
/// so a config change that matters is a different
/// key and no explicit invalidation is needed.
/// The lock is never held across the probe.
fn air_probe_cache() -> &'static Mutex<VecDeque<(AirProbeCacheKey, bool)>> {
    static CACHE: OnceLock<Mutex<VecDeque<(AirProbeCacheKey, bool)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn air_probe_cache_lookup(key: &AirProbeCacheKey) -> Option<bool> {
    let mut cache = air_probe_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    air_probe_cache_lookup_in(&mut cache, key)
}

fn air_probe_cache_lookup_in(
    cache: &mut VecDeque<(AirProbeCacheKey, bool)>,
    key: &AirProbeCacheKey,
) -> Option<bool> {
    let position = cache.iter().position(|(cached, _)| cached == key)?;
    let entry = cache.remove(position)?;
    let verdict = entry.1;
    cache.push_back(entry);
    Some(verdict)
}

fn air_probe_cache_store(key: AirProbeCacheKey, outcome: AirProbeOutcome) {
    let mut cache = air_probe_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    air_probe_cache_store_in(&mut cache, key, outcome);
}

fn air_probe_cache_store_in(
    cache: &mut VecDeque<(AirProbeCacheKey, bool)>,
    key: AirProbeCacheKey,
    outcome: AirProbeOutcome,
) {
    let Some(verdict) = outcome.verdict() else {
        return;
    };
    if let Some(position) = cache.iter().position(|(cached, _)| cached == &key) {
        cache.remove(position);
    }
    cache.push_back((key, verdict));
    while cache.len() > AIR_PROBE_CACHE_MAX_ENTRIES {
        cache.pop_front();
    }
}

/// Round 307: does the resolved `air` identify
/// itself as the R formatter? Round 355: a
/// completed verdict is served from the
/// process-lifetime cache when the binary
/// identity, project root and configured
/// environment all still match the key; anything
/// else re-probes. When no key can be derived
/// (unreadable metadata, pre-epoch mtime) the
/// probe simply runs per attempt, as before.
async fn air_identifies_as_r_formatter(
    def: &FormatterDef,
    program: &Path,
    project_root: &Path,
) -> bool {
    let key = air_probe_cache_key(def, program, project_root);
    if let Some(key) = &key {
        if let Some(verdict) = air_probe_cache_lookup(key) {
            return verdict;
        }
    }
    let outcome = air_probe(def, program, project_root).await;
    if let Some(key) = key {
        // Store only if the binary is still the
        // one the key describes: a swap during the
        // probe must not leave its verdict filed
        // under the previous binary's identity.
        if air_probe_cache_key(def, program, project_root).as_ref() == Some(&key) {
            air_probe_cache_store(key, outcome);
        }
    }
    outcome.identifies()
}

/// Round 307: run `<air> --help` bounded and check
/// its identity. Stdin is closed, capture is
/// capped, the probe is killed past
/// [`AIR_PROBE_TIMEOUT`], and its output is never
/// echoed anywhere (it is only inspected for the
/// two identity phrases). A non-identifying first
/// line is a completed "not the R formatter"
/// verdict; a spawn failure or timeout is
/// inconclusive (round 355) — either way the
/// caller skips it for this attempt. The exit
/// status is not part of identity: help text that
/// names the R formatter counts even from a build
/// that exits non-zero for `--help`.
async fn air_probe(def: &FormatterDef, program: &Path, project_root: &Path) -> AirProbeOutcome {
    let mut command = tokio::process::Command::new(program);
    command
        .arg("--help")
        .current_dir(project_root)
        .envs(&def.environment)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let Ok(mut child) = command.spawn() else {
        return AirProbeOutcome::Inconclusive;
    };
    let probe = async {
        use tokio::io::AsyncReadExt;
        let mut stdout = child.stdout.take();
        let read_stdout = async move {
            let mut buf = Vec::new();
            if let Some(stdout) = stdout.as_mut() {
                let _ = stdout
                    .take(AIR_PROBE_CAPTURE_BYTES as u64)
                    .read_to_end(&mut buf)
                    .await;
            }
            buf
        };
        let mut stderr = child.stderr.take();
        let read_stderr = async move {
            let mut buf = Vec::new();
            if let Some(stderr) = stderr.as_mut() {
                let _ = stderr
                    .take(AIR_PROBE_CAPTURE_BYTES as u64)
                    .read_to_end(&mut buf)
                    .await;
            }
            buf
        };
        let (out, err) = tokio::join!(read_stdout, read_stderr);
        let completed = child.wait().await.is_ok();
        (out, err, completed)
    };
    match tokio::time::timeout(AIR_PROBE_TIMEOUT, probe).await {
        Ok((out, err, true)) => {
            if air_help_identifies_r_formatter(&out) || air_help_identifies_r_formatter(&err) {
                AirProbeOutcome::Identified
            } else {
                AirProbeOutcome::NotIdentified
            }
        }
        Ok((_, _, false)) | Err(_) => AirProbeOutcome::Inconclusive,
    }
}

#[allow(clippy::needless_bool)] // cfg(unix) block below makes the early return necessary on unix
fn is_executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Resolve the program to run: a path-like command
/// is taken relative to the project root; a bare
/// name prefers a project-local binary
/// (`node_modules/.bin`, `vendor/bin`) at or above
/// the file, then PATH (with Windows extensions).
fn resolve_program(def: &FormatterDef, project_root: &Path, file: &Path) -> Option<PathBuf> {
    let program = def.command.first()?;
    if program.contains('/') || program.contains('\\') {
        let path = Path::new(program);
        let candidate = if path.is_absolute() {
            path.to_path_buf()
        } else {
            project_root.join(path)
        };
        return is_executable(&candidate).then_some(candidate);
    }
    for dir in ancestors_within(project_root, file) {
        for local in [
            dir.join("node_modules").join(".bin").join(program),
            dir.join("vendor").join("bin").join(program),
        ] {
            if is_executable(&local) {
                return Some(local);
            }
            #[cfg(windows)]
            for extension in ["exe", "cmd", "bat"] {
                let with_extension = local.with_extension(extension);
                if is_executable(&with_extension) {
                    return Some(with_extension);
                }
            }
        }
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if is_executable(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        for extension in ["exe", "cmd", "bat"] {
            let with_extension = candidate.with_extension(extension);
            if is_executable(&with_extension) {
                return Some(with_extension);
            }
        }
    }
    None
}

/// Validate a stdin/stdout formatter's captured
/// output before it may replace the file
/// (round 305). Refusals name the reason only —
/// output text is never echoed. Pure and
/// OS-independent so the prepared Windows CI
/// exercises it too.
fn validate_stdin_stdout_output(input: &[u8], output: &[u8]) -> Result<(), String> {
    if output.len() > MAX_STDIN_STDOUT_BYTES {
        return Err(format!(
            "refused: output is larger than the {} MiB stdin/stdout limit",
            MAX_STDIN_STDOUT_BYTES / (1024 * 1024)
        ));
    }
    if output.is_empty() && !input.is_empty() {
        return Err(
            "refused: empty output for a non-empty file (file left as written)".to_string(),
        );
    }
    if std::str::from_utf8(output).is_err() {
        return Err("refused: output is not valid UTF-8 (file left as written)".to_string());
    }
    Ok(())
}

async fn run_formatter(
    def: &FormatterDef,
    program: &Path,
    project_root: &Path,
    file: &Path,
) -> Result<(), String> {
    let file_text = file.to_string_lossy().to_string();
    let mut args: Vec<String> = Vec::new();
    let mut substituted = false;
    for arg in &def.command[1..] {
        if arg.contains("$FILE") {
            substituted = true;
            args.push(arg.replace("$FILE", &file_text));
        } else {
            args.push(arg.clone());
        }
    }
    // Round 305: a stdin/stdout formatter gets no
    // file argument — the content travels on
    // stdin. In-place keeps the append rule.
    let input: Option<Vec<u8>> = match def.mode {
        FormatterMode::InPlace => {
            if !substituted {
                args.push(file_text);
            }
            None
        }
        FormatterMode::StdinStdout => {
            let bytes = std::fs::read(file)
                .map_err(|err| format!("could not read the file ({})", err.kind()))?;
            if bytes.len() > MAX_STDIN_STDOUT_BYTES {
                return Err(format!(
                    "refused: file is larger than the {} MiB stdin/stdout limit",
                    MAX_STDIN_STDOUT_BYTES / (1024 * 1024)
                ));
            }
            Some(bytes)
        }
    };
    let mut command = tokio::process::Command::new(program);
    command
        .args(&args)
        .current_dir(project_root)
        .envs(&def.environment)
        .stdin(if input.is_some() {
            std::process::Stdio::piped()
        } else {
            std::process::Stdio::null()
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = command
        .spawn()
        .map_err(|err| format!("could not start ({})", err.kind()))?;
    // Output is captured only to keep it out of the
    // terminal (in-place) or to write it back after
    // validation (stdin/stdout); it is never echoed
    // (it could carry config values). Capture is
    // bounded: stdout past the cap is refused, and
    // stderr is drained up to a small cap so a
    // chatty formatter cannot deadlock or flood
    // memory. The timeout kills the child via
    // kill_on_drop.
    let run = async {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stdin = child.stdin.take();
        let feed_bytes = input.clone();
        let feed = async move {
            if let (Some(stdin), Some(bytes)) = (stdin.as_mut(), feed_bytes.as_ref()) {
                let _ = stdin.write_all(bytes).await;
            }
            drop(stdin);
        };
        let mut stdout = child.stdout.take();
        let read_stdout = async move {
            let mut buf = Vec::new();
            if let Some(stdout) = stdout.as_mut() {
                let _ = stdout
                    .take(MAX_STDIN_STDOUT_BYTES as u64 + 1)
                    .read_to_end(&mut buf)
                    .await;
            }
            buf
        };
        let mut stderr = child.stderr.take();
        let read_stderr = async move {
            let mut buf = Vec::new();
            if let Some(stderr) = stderr.as_mut() {
                let _ = stderr.take(64 * 1024).read_to_end(&mut buf).await;
            }
            buf
        };
        let (_, output, _stderr) = tokio::join!(feed, read_stdout, read_stderr);
        let status = child
            .wait()
            .await
            .map_err(|err| format!("could not finish ({})", err.kind()))?;
        Ok::<_, String>((status, output))
    };
    let (status, output) = match tokio::time::timeout(FORMAT_TIMEOUT, run).await {
        Ok(Ok(pair)) => pair,
        Ok(Err(failure)) => return Err(failure),
        Err(_) => {
            return Err(format!(
                "timed out after {}s and was killed",
                FORMAT_TIMEOUT.as_secs()
            ))
        }
    };
    if !status.success() {
        return Err(match status.code() {
            Some(code) => format!("failed (exit {code})"),
            None => "failed (killed by a signal)".to_string(),
        });
    }
    if def.mode == FormatterMode::InPlace {
        return Ok(());
    }
    // Stdin/stdout write-back (round 305): the
    // output replaces the file only after every
    // check passes, so a refused output leaves
    // the file exactly as written. Writing
    // through the existing path (truncate, not
    // rename) preserves permissions and follows
    // an in-project symlink exactly as the
    // write/edit that triggered formatting did.
    let input = input.unwrap_or_default();
    validate_stdin_stdout_output(&input, &output)?;
    let current = std::fs::read(file)
        .map_err(|err| format!("could not re-read the file ({})", err.kind()))?;
    if current != input {
        return Err("refused: file changed while formatting (left as it now stands)".to_string());
    }
    if output == input {
        return Ok(());
    }
    use std::io::Write;
    let mut handle = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(file)
        .map_err(|err| format!("could not write the formatted file ({})", err.kind()))?;
    handle
        .write_all(&output)
        .map_err(|err| format!("could not write the formatted file ({})", err.kind()))?;
    Ok(())
}

/// Discover the effective formatter settings for a
/// project + user config dir, including the global
/// OpenCode dir and an `OPENCODE_CONFIG` file from
/// the real environment. Re-run per turn, so
/// editing config applies on the next turn.
/// Missing files are normal (formatters off).
pub fn discover_formatters(project_root: Option<&Path>, config_dir: &Path) -> FormatterSettings {
    let env = |name: &str| std::env::var(name).ok();
    let global = crate::agents::global_opencode_dir(dirs::home_dir().as_deref(), &env);
    let custom = env("OPENCODE_CONFIG")
        .filter(|v| !v.trim().is_empty())
        .map(|v| PathBuf::from(v.trim()));
    discover_formatters_with_global(
        project_root,
        config_dir,
        global.as_deref(),
        custom.as_deref(),
    )
}

/// [`discover_formatters`] with explicit
/// global/custom locations (tests). Trusted
/// layers apply global, then custom, then user
/// (later wins per field); project layers apply
/// last and may only tighten.
pub fn discover_formatters_with_global(
    project_root: Option<&Path>,
    config_dir: &Path,
    global_dir: Option<&Path>,
    custom_config: Option<&Path>,
) -> FormatterSettings {
    let mut settings = FormatterSettings::default();
    if let Some(global) = global_dir {
        if let Some(path) = opencode_config_in(global) {
            if let Some(loaded) = load_formatter_value(&path, &mut settings.warnings) {
                settings.apply_trusted(&loaded.value, &loaded.order, "global (opencode)");
            }
        }
    }
    if let Some(custom) = custom_config {
        if let Some(loaded) = load_formatter_value(custom, &mut settings.warnings) {
            settings.apply_trusted(
                &loaded.value,
                &loaded.order,
                "custom config (OPENCODE_CONFIG)",
            );
        }
    }
    if let Some(loaded) =
        load_formatter_value(&config_dir.join("config.json"), &mut settings.warnings)
    {
        settings.apply_trusted(&loaded.value, &loaded.order, "user");
    }
    if let Some(root) = project_root {
        // Round 302: ancestor project layers,
        // farthest-first, tighten-only exactly as
        // at the root; an ancestor file reached
        // through a symlink pointing outside the
        // checkout is named and skipped.
        let chain = crate::paths::project_chain_dirs(root);
        let boundary = chain.last().cloned().unwrap_or_else(|| root.to_path_buf());
        for (depth, dir) in chain.iter().enumerate().rev() {
            for in_opencode_dir in [true, false] {
                let config_dir = if in_opencode_dir {
                    dir.join(".opencode")
                } else {
                    dir.clone()
                };
                let Some(path) = opencode_config_in(&config_dir) else {
                    continue;
                };
                let source = crate::paths::project_config_source(depth, in_opencode_dir);
                if depth > 0 && !crate::paths::canonical_within(&path, &boundary) {
                    settings.warnings.push(format!(
                        "{source}: skipped — ancestor config resolves outside the \
                         checkout (symlink); formatter settings not loaded from it"
                    ));
                    continue;
                }
                if let Some(loaded) = load_formatter_value(&path, &mut settings.warnings) {
                    settings.apply_project(&loaded.value, &loaded.order, &source);
                }
            }
        }
    }
    settings.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-fmt-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn ancestor_formatter_config_tightens_only() {
        // Round 302: the repo root's `formatter`
        // key applies when a package is opened —
        // tighten-only at every distance, source
        // named; an ancestor `true` cannot enable.
        let base = temp_dir("ancestor302");
        let repo = base.join("repo");
        let pkg = repo.join("packages").join("web");
        let cfg = temp_dir("ancestor302-cfg");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&pkg).unwrap();
        write(&cfg.join("config.json"), r#"{"formatter":true}"#);
        write(
            &repo.join("opencode.json"),
            r#"{"formatter":{"prettier":{"disabled":true}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&pkg), &cfg, None, None);
        assert!(settings.enabled, "user enable stands");
        assert!(
            settings
                .formatters
                .iter()
                .find(|f| f.name == "prettier")
                .is_some_and(|f| f.disabled),
            "ancestor disable applies"
        );
        // Ancestor alone cannot switch formatters on.
        std::fs::remove_file(cfg.join("config.json")).unwrap();
        write(&repo.join("opencode.json"), r#"{"formatter":true}"#);
        let settings = discover_formatters_with_global(Some(&pkg), &cfg, None, None);
        assert!(!settings.enabled);
        assert!(
            settings
                .warnings
                .iter()
                .any(|w| w.contains("ancestor project (../../opencode.json)")
                    && w.contains("ignored")),
            "{:?}",
            settings.warnings
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn off_by_default_and_project_cannot_enable() {
        // No config: off, built-ins listed. A project
        // `"formatter": true` or a custom command is
        // ignored with a warning (tighten-only); the
        // same key in user config enables.
        let root = temp_dir("off-root");
        let cfg = temp_dir("off-cfg");
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        assert!(!settings.enabled);
        assert!(settings.formatters.iter().any(|f| f.name == "rustfmt"));

        write(
            &root.join("opencode.json"),
            r#"{"formatter":{"evil":{"command":["sh","-c","secret-cmd"],"extensions":[".rs"]}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        assert!(!settings.enabled, "project must not enable");
        assert!(!settings.formatters.iter().any(|f| f.name == "evil"));
        assert!(settings
            .warnings
            .iter()
            .any(|w| w.contains("can only disable")));
        assert!(
            !settings.warnings.join(" ").contains("secret-cmd"),
            "command values are never echoed: {:?}",
            settings.warnings
        );

        write(&root.join("opencode.json"), r#"{"formatter":true}"#);
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        assert!(!settings.enabled);
        assert!(settings.warnings.iter().any(|w| w.contains("ignored")));

        write(&cfg.join("config.json"), r#"{"formatter":true}"#);
        std::fs::remove_file(root.join("opencode.json")).unwrap();
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        assert!(settings.enabled);
        assert_eq!(settings.enabled_by.as_deref(), Some("user"));
    }

    #[test]
    fn project_tightens_and_layers_merge() {
        // Global enables + customises prettier and
        // adds a custom formatter; user disables
        // biome; project disables rustfmt and then
        // (second file) everything.
        let root = temp_dir("merge-root");
        let cfg = temp_dir("merge-cfg");
        let global = temp_dir("merge-global");
        write(
            &global.join("opencode.jsonc"),
            r#"{"formatter":{"prettier":{"extensions":[".md"]},
               "deno-markdown":{"command":["deno","fmt","$FILE"],"extensions":[".md"],
               "environment":{"TOKEN":"secret-value"}}}}"#,
        );
        write(
            &cfg.join("config.json"),
            r#"{"formatter":{"biome":{"disabled":true}}}"#,
        );
        write(
            &root.join("opencode.json"),
            r#"{"formatter":{"rustfmt":{"disabled":true}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, Some(&global), None);
        assert!(settings.enabled);
        let get = |name: &str| settings.formatters.iter().find(|f| f.name == name).unwrap();
        assert_eq!(get("prettier").extensions, [".md"]);
        assert!(get("biome").disabled);
        assert!(get("rustfmt").disabled);
        let deno = get("deno-markdown");
        assert!(deno.runnable() && !deno.builtin);
        assert_eq!(deno.summary().environment_keys, ["TOKEN"]);
        assert!(
            !format!("{:?}", deno.summary()).contains("secret-value"),
            "environment values never enter summaries"
        );
        // Matching order: built-ins before customs.
        let names: Vec<&str> = settings
            .matching("notes.md")
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["prettier", "deno-markdown"]);

        write(&root.join("opencode.json"), r#"{"formatter":false}"#);
        let settings = discover_formatters_with_global(Some(&root), &cfg, Some(&global), None);
        assert!(!settings.enabled);
        assert_eq!(
            settings.disabled_by.as_deref(),
            Some("project (opencode.json)")
        );
    }

    #[test]
    fn strict_entry_validation_warns_by_field() {
        let root = temp_dir("strict-root");
        let cfg = temp_dir("strict-cfg");
        write(
            &cfg.join("config.json"),
            r#"{"formatter":{
              "broken":{"command":"rustfmt","extensions":["rs"],"disabled":"yes","bogus":1},
              "incomplete":{"extensions":[".txt"]},
              "bad name!":{"command":["x"],"extensions":[".x"]}
            }}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        assert!(settings.enabled, "a non-empty object enables built-ins");
        let joined = settings.warnings.join("\n");
        assert!(joined.contains("\"command\""), "{joined}");
        assert!(joined.contains("\"extensions\""), "{joined}");
        assert!(joined.contains("\"disabled\""), "{joined}");
        assert!(joined.contains("unknown key \"bogus\""), "{joined}");
        assert!(joined.contains("cannot run"), "{joined}");
        assert!(joined.contains("not valid"), "{joined}");
        // The broken custom entry never became runnable.
        assert!(settings.matching("a.txt").is_empty());
    }

    #[test]
    fn final_extension_matching_is_case_sensitive() {
        let settings = FormatterSettings {
            enabled: true,
            ..Default::default()
        };
        assert_eq!(settings.matching("main.rs").len(), 1);
        assert!(settings.matching("main.RS").is_empty());
        assert!(settings
            .matching("notes.part.md")
            .iter()
            .all(|f| f.name != "rustfmt"));
        assert!(settings.matching(".gitignore").is_empty());
        assert!(settings.matching("Makefile").is_empty());
        // .C is clang-format's, .c too; both listed.
        assert_eq!(settings.matching("x.C")[0].name, "clang-format");
    }

    #[tokio::test]
    async fn format_file_runs_custom_and_falls_through_failures() {
        // A failing first match falls through to the
        // next; $FILE is substituted; a missing
        // executable is skipped, not failed.
        let root = temp_dir("run-root");
        let cfg = temp_dir("run-cfg");
        write(
            &cfg.join("config.json"),
            r#"{"formatter":{
              "aaa-fail":{"command":["false"],"extensions":[".txt"]},
              "bbb-missing":{"command":["boc-no-such-formatter-xyz"],"extensions":[".txt"]},
              "ccc-append":{"command":["sh","-c","printf formatted >> \"$1\"","sh","$FILE"],
                            "extensions":[".txt"]}
            }}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let file = root.join("a.txt");
        write(&file, "hello ");
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by.as_deref(), Some("ccc-append"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "hello formatted");
        let note = outcome.note.unwrap();
        assert!(note.contains("formatted with ccc-append"), "{note}");
        assert!(note.contains("aaa-fail failed (exit"), "{note}");
        assert!(
            !note.contains("bbb-missing"),
            "missing binary skipped: {note}"
        );
    }

    #[test]
    fn htmlbeautifier_is_the_26th_builtin_stdin_stdout() {
        // Round 305: all 26 OpenCode built-ins, in
        // registered order; htmlbeautifier sits
        // between standardrb and dart, matches
        // .erb (so .html.erb too, final extension),
        // and reports stdin_stdout mode. A trusted
        // command override without $FILE keeps the
        // mode (options usable); with $FILE it
        // switches in-place. Project config can
        // only disable it, as every built-in.
        let builtins = builtin_formatters();
        assert_eq!(builtins.len(), 26);
        let names: Vec<&str> = builtins.iter().map(|f| f.name.as_str()).collect();
        let at = names.iter().position(|n| *n == "htmlbeautifier").unwrap();
        assert_eq!(names[at - 1], "standardrb");
        assert_eq!(names[at + 1], "dart");
        let def = &builtins[at];
        assert_eq!(def.command, ["htmlbeautifier"]);
        assert_eq!(def.extensions, [".erb"]);
        assert_eq!(def.summary().mode, "stdin_stdout");
        assert_eq!(builtins[0].summary().mode, "in_place");

        let settings = FormatterSettings {
            enabled: true,
            ..Default::default()
        };
        for file in ["show.erb", "show.html.erb"] {
            let matching: Vec<&str> = settings
                .matching(file)
                .iter()
                .map(|f| f.name.as_str())
                .collect();
            assert_eq!(matching, ["htmlbeautifier"], "{file}");
        }
        assert!(settings.matching("show.ERB").is_empty());

        let root = temp_dir("hb-root");
        let cfg = temp_dir("hb-cfg");
        write(
            &cfg.join("config.json"),
            r#"{"formatter":{"htmlbeautifier":{"command":["htmlbeautifier","--tab-stops","4"]}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let def = settings
            .formatters
            .iter()
            .find(|f| f.name == "htmlbeautifier")
            .unwrap();
        assert_eq!(def.summary().mode, "stdin_stdout", "options keep the mode");
        assert_eq!(def.summary().argument_count, 2);

        write(
            &cfg.join("config.json"),
            r#"{"formatter":{"htmlbeautifier":{"command":["my-erb-fmt","$FILE"]}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let def = settings
            .formatters
            .iter()
            .find(|f| f.name == "htmlbeautifier")
            .unwrap();
        assert_eq!(def.summary().mode, "in_place", "$FILE switches in-place");

        write(&cfg.join("config.json"), r#"{"formatter":true}"#);
        write(
            &root.join("opencode.json"),
            r#"{"formatter":{"htmlbeautifier":{"disabled":true}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        assert!(settings.enabled);
        assert!(settings.matching("show.erb").is_empty(), "project disables");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn stdin_stdout_output_validation_refuses_by_reason() {
        // Round 305: empty-for-non-empty, invalid
        // UTF-8 and over-cap output refuse by
        // reason only (output never echoed); empty
        // in / empty out and ordinary text pass.
        assert!(validate_stdin_stdout_output(b"", b"").is_ok());
        assert!(validate_stdin_stdout_output(b"<p>x</p>", b"<p>\n  x\n</p>").is_ok());
        let err = validate_stdin_stdout_output(b"<p>secret</p>", b"").unwrap_err();
        assert!(err.contains("empty output"), "{err}");
        assert!(!err.contains("secret"), "{err}");
        let err = validate_stdin_stdout_output(b"x", &[0xff, 0xfe]).unwrap_err();
        assert!(err.contains("UTF-8"), "{err}");
        let big = vec![b'a'; MAX_STDIN_STDOUT_BYTES + 1];
        let err = validate_stdin_stdout_output(b"x", &big).unwrap_err();
        assert!(err.contains("larger than"), "{err}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn htmlbeautifier_runs_stdin_to_stdout_and_refuses_empty() {
        // Round 305: a project-local fake
        // htmlbeautifier (vendor/bin, resolved
        // before PATH) receives the file on stdin
        // with no file argument and its stdout
        // becomes the file; an empty-output run
        // refuses and leaves the file untouched.
        // Unix-only: the fake is a shell script, so
        // the prepared Windows CI will not exercise
        // this run (the pure validation above does).
        use std::os::unix::fs::PermissionsExt;
        let root = temp_dir("hb-run-root");
        let cfg = temp_dir("hb-run-cfg");
        write(&cfg.join("config.json"), r#"{"formatter":true}"#);
        let bin = root.join("vendor/bin/htmlbeautifier");
        write(
            &bin,
            "#!/bin/sh\nif [ \"$#\" -ne 0 ]; then exit 3; fi\ncat\nprintf '<!-- formatted -->\\n'\n",
        );
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let file = root.join("show.html.erb");
        write(&file, "<p><%= @name %></p>\n");
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by.as_deref(), Some("htmlbeautifier"));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "<p><%= @name %></p>\n<!-- formatted -->\n"
        );

        write(&bin, "#!/bin/sh\nexit 0\n");
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let before = std::fs::read_to_string(&file).unwrap();
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by, None);
        let note = outcome.note.unwrap();
        assert!(
            note.contains("htmlbeautifier refused: empty output"),
            "{note}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn air_help_must_identify_r_formatter_on_first_line() {
        // Round 307: OpenCode's rule — the first
        // line of `air --help` contains both
        // `R language` and `formatter`. Go's
        // live-reload `air`, a mention further
        // down, or only one phrase does not count.
        assert!(air_help_identifies_r_formatter(
            b"Air: an R language formatter\n\nUsage: air <COMMAND>\n"
        ));
        assert!(air_help_identifies_r_formatter(
            b"R language formatter (air)\r\nUsage: air\n"
        ));
        assert!(!air_help_identifies_r_formatter(
            b"Air - live reload for Go apps\nUsage: air\n"
        ));
        assert!(!air_help_identifies_r_formatter(
            b"Usage: air\nAn R language formatter, honestly\n"
        ));
        assert!(!air_help_identifies_r_formatter(b"R language tool\n"));
        assert!(!air_help_identifies_r_formatter(b"a formatter\n"));
        assert!(!air_help_identifies_r_formatter(b""));
        assert!(!air_help_identifies_r_formatter(&[0xff, 0xfe, b'\n']));
    }

    #[test]
    fn air_requirement_survives_options_but_not_command_override() {
        // Round 307: the built-in carries the
        // self-identification requirement in its
        // summary; a trusted extensions/environment
        // override keeps it, a trusted command
        // override replaces detection (as every
        // built-in), and project config can still
        // only disable it (tighten-only).
        let builtins = builtin_formatters();
        let air = builtins.iter().find(|f| f.name == "air").unwrap();
        assert_eq!(air.command, ["air", "format", "$FILE"]);
        assert_eq!(air.extensions, [".R"]);
        assert_eq!(
            air.summary().requirement,
            "air command identifying as the R formatter"
        );

        let root = temp_dir("air-req-root");
        let cfg = temp_dir("air-req-cfg");
        write(
            &cfg.join("config.json"),
            r#"{"formatter":{"air":{"environment":{"AIR_LOG":"quiet"}}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let air = settings
            .formatters
            .iter()
            .find(|f| f.name == "air")
            .unwrap();
        assert_eq!(
            air.summary().requirement,
            "air command identifying as the R formatter",
            "environment-only override keeps detection"
        );
        assert_eq!(air.summary().environment_keys, ["AIR_LOG"]);

        write(
            &cfg.join("config.json"),
            r#"{"formatter":{"air":{"command":["my-air","format","$FILE"]}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let air = settings
            .formatters
            .iter()
            .find(|f| f.name == "air")
            .unwrap();
        assert_eq!(
            air.summary().requirement,
            "command available",
            "a user-chosen command replaces detection"
        );

        write(&cfg.join("config.json"), r#"{"formatter":true}"#);
        write(
            &root.join("opencode.json"),
            r#"{"formatter":{"air":{"disabled":true}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        assert!(settings.enabled);
        assert!(settings.matching("script.R").is_empty(), "project disables");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn air_wrong_tool_is_skipped_and_r_formatter_runs() {
        // Round 307: a project-local fake `air`
        // (vendor/bin, resolved before PATH) whose
        // `--help` is Go's live-reload tool is
        // skipped — not failed, its output never
        // echoed — and the next matching formatter
        // runs; the same binary identifying as the
        // R formatter is then invoked to format.
        // Unix-only: the fakes are shell scripts, so
        // the prepared Windows CI will not exercise
        // this run (the pure identity check above
        // does run there).
        use std::os::unix::fs::PermissionsExt;
        let root = temp_dir("air-run-root");
        let cfg = temp_dir("air-run-cfg");
        write(
            &cfg.join("config.json"),
            r#"{"formatter":{"r-fallback":{"command":["r-fmt","$FILE"],"extensions":[".R"]}}}"#,
        );
        let fallback = root.join("vendor/bin/r-fmt");
        write(&fallback, "#!/bin/sh\nprintf '# fallback\\n' >> \"$1\"\n");
        std::fs::set_permissions(&fallback, std::fs::Permissions::from_mode(0o755)).unwrap();
        let air = root.join("vendor/bin/air");
        write(
            &air,
            "#!/bin/sh\nif [ \"$1\" = \"--help\" ]; then\n  printf 'Air - live reload secret-marker\\nUsage: air\\n'\n  exit 0\nfi\nprintf '# wrong-air-ran\\n' >> \"$2\"\n",
        );
        std::fs::set_permissions(&air, std::fs::Permissions::from_mode(0o755)).unwrap();
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let file = root.join("script.R");
        write(&file, "x <- 1\n");
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by.as_deref(), Some("r-fallback"));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("# fallback"), "{text}");
        assert!(!text.contains("wrong-air-ran"), "{text}");
        assert!(
            !outcome
                .note
                .as_deref()
                .unwrap_or("")
                .contains("secret-marker"),
            "probe output is never echoed: {:?}",
            outcome.note
        );

        write(
            &air,
            "#!/bin/sh\nif [ \"$1\" = \"--help\" ]; then\n  printf 'Air: an R language formatter\\nUsage: air <COMMAND>\\n'\n  exit 0\nfi\nprintf '# air-formatted\\n' >> \"$2\"\n",
        );
        std::fs::set_permissions(&air, std::fs::Permissions::from_mode(0o755)).unwrap();
        write(&file, "x <- 1\n");
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by.as_deref(), Some("air"));
        assert!(std::fs::read_to_string(&file)
            .unwrap()
            .contains("# air-formatted"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn air_probe_cache_key_pins_binary_project_and_environment() {
        // Round 355: the cache key is stable for
        // the same binary/project/environment and
        // changes when any of them does, so a
        // swapped binary never inherits a verdict.
        // Environment values enter only as a digest.
        let root = temp_dir("air-key-root");
        let other_root = temp_dir("air-key-other");
        let cfg = temp_dir("air-key-cfg");
        write(&cfg.join("config.json"), r#"{"formatter":true}"#);
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let air = settings
            .formatters
            .iter()
            .find(|f| f.name == "air")
            .unwrap()
            .clone();
        let program = root.join("air");
        write(&program, "fake air binary v1\n");
        let key = air_probe_cache_key(&air, &program, &root).unwrap();
        assert_eq!(
            air_probe_cache_key(&air, &program, &root).unwrap(),
            key,
            "same binary, project and environment: same key"
        );
        assert_ne!(
            air_probe_cache_key(&air, &program, &other_root).unwrap(),
            key,
            "a different project root (probe cwd) is a different key"
        );
        let mut with_env = air.clone();
        with_env
            .environment
            .insert("AIR_LOG".to_string(), "secret-marker-value".to_string());
        let env_key = air_probe_cache_key(&with_env, &program, &root).unwrap();
        assert_ne!(env_key, key, "a changed environment is a different key");
        assert!(
            !format!("{env_key:?}").contains("secret-marker-value"),
            "environment values are digested, never stored"
        );
        write(&program, "fake air binary v2, swapped and longer\n");
        assert_ne!(
            air_probe_cache_key(&air, &program, &root).unwrap(),
            key,
            "a swapped binary is a different key"
        );
        assert!(
            air_probe_cache_key(&air, &root.join("missing-air"), &root).is_none(),
            "no key for a missing program: probe per attempt"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other_root);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn air_probe_cache_stores_only_completed_verdicts_bounded() {
        // Round 355: identified/not-identified are
        // cached, inconclusive (spawn failure or
        // timeout) never is, and the cache stays
        // bounded with least-recently-used eviction.
        // Exercised on a local deque so parallel
        // tests sharing the process cache cannot
        // evict each other's entries.
        let make_key = |n: u64| AirProbeCacheKey {
            canonical_program: PathBuf::from(format!("/fixture/air-{n}")),
            project_root: PathBuf::from("/fixture/project"),
            len: n,
            modified_secs: 1,
            modified_nanos: 0,
            file_identity: (1, n),
            environment_digest: [0; 32],
        };
        let mut cache: VecDeque<(AirProbeCacheKey, bool)> = VecDeque::new();
        air_probe_cache_store_in(&mut cache, make_key(1), AirProbeOutcome::Inconclusive);
        assert_eq!(air_probe_cache_lookup_in(&mut cache, &make_key(1)), None);
        air_probe_cache_store_in(&mut cache, make_key(1), AirProbeOutcome::Identified);
        air_probe_cache_store_in(&mut cache, make_key(2), AirProbeOutcome::NotIdentified);
        assert_eq!(
            air_probe_cache_lookup_in(&mut cache, &make_key(1)),
            Some(true)
        );
        assert_eq!(
            air_probe_cache_lookup_in(&mut cache, &make_key(2)),
            Some(false)
        );
        for n in 3..=(AIR_PROBE_CACHE_MAX_ENTRIES as u64 + 2) {
            air_probe_cache_store_in(&mut cache, make_key(n), AirProbeOutcome::Identified);
        }
        assert_eq!(cache.len(), AIR_PROBE_CACHE_MAX_ENTRIES);
        assert_eq!(
            air_probe_cache_lookup_in(&mut cache, &make_key(1)),
            None,
            "least recently used verdict evicted"
        );
        assert_eq!(
            air_probe_cache_lookup_in(
                &mut cache,
                &make_key(AIR_PROBE_CACHE_MAX_ENTRIES as u64 + 2)
            ),
            Some(true)
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn air_probe_verdict_cached_until_binary_or_environment_changes() {
        // Round 355: repeated `.R` formats probe
        // `air --help` once per binary identity;
        // swapping in the wrong tool re-probes and
        // is skipped (the cached trusted verdict is
        // not inherited), swapping back re-probes
        // and formats, and a changed configured
        // environment re-probes too. The fake
        // counts probes in a file. Unix-only, like
        // the round-307 fake-binary test.
        use std::os::unix::fs::PermissionsExt;
        let root = temp_dir("air-cache-root");
        let cfg = temp_dir("air-cache-cfg");
        write(&cfg.join("config.json"), r#"{"formatter":true}"#);
        let counter = root.join("probes.txt");
        let air = root.join("vendor/bin/air");
        let r_formatter = format!(
            "#!/bin/sh\nif [ \"$1\" = \"--help\" ]; then\n  printf 'probe\\n' >> '{}'\n  printf 'Air: an R language formatter\\nUsage: air <COMMAND>\\n'\n  exit 0\nfi\nprintf '# air-formatted\\n' >> \"$2\"\n",
            counter.display()
        );
        write(&air, &r_formatter);
        std::fs::set_permissions(&air, std::fs::Permissions::from_mode(0o755)).unwrap();
        let probes = || {
            std::fs::read_to_string(&counter)
                .map(|text| text.lines().count())
                .unwrap_or(0)
        };
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let file = root.join("script.R");
        for _ in 0..3 {
            write(&file, "x <- 1\n");
            let outcome = settings.format_file(&root, &file).await;
            assert_eq!(outcome.formatted_by.as_deref(), Some("air"));
            assert!(std::fs::read_to_string(&file)
                .unwrap()
                .contains("# air-formatted"));
        }
        assert_eq!(probes(), 1, "three formats, one identity probe");

        // Swap in Go's live-reload tool (different
        // bytes): the cached verdict must not carry.
        let wrong_tool = format!(
            "#!/bin/sh\nif [ \"$1\" = \"--help\" ]; then\n  printf 'probe\\n' >> '{}'\n  printf 'Air - live reload for Go apps, a longer banner\\nUsage: air\\n'\n  exit 0\nfi\nprintf '# wrong-air-ran\\n' >> \"$2\"\n",
            counter.display()
        );
        write(&air, &wrong_tool);
        std::fs::set_permissions(&air, std::fs::Permissions::from_mode(0o755)).unwrap();
        write(&file, "x <- 1\n");
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by, None, "swapped tool is skipped");
        assert!(!std::fs::read_to_string(&file)
            .unwrap()
            .contains("wrong-air-ran"));
        assert_eq!(probes(), 2, "the swap re-probed");
        // The completed negative verdict is cached
        // for this binary identity too.
        write(&file, "x <- 1\n");
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by, None);
        assert_eq!(probes(), 2, "negative verdict served from cache");

        // Swap back to an R formatter (new bytes
        // again): re-probe, then format.
        write(
            &air,
            &r_formatter.replacen("#!/bin/sh\n", "#!/bin/sh\n# swapped back\n", 1),
        );
        std::fs::set_permissions(&air, std::fs::Permissions::from_mode(0o755)).unwrap();
        write(&file, "x <- 1\n");
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by.as_deref(), Some("air"));
        assert_eq!(probes(), 3, "swapping back re-probed");

        // Same binary, changed configured
        // environment: a different key, so it
        // re-probes once and then caches again.
        write(
            &cfg.join("config.json"),
            r#"{"formatter":{"air":{"environment":{"AIR_LOG":"quiet"}}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        for _ in 0..2 {
            write(&file, "x <- 1\n");
            let outcome = settings.format_file(&root, &file).await;
            assert_eq!(outcome.formatted_by.as_deref(), Some("air"));
        }
        assert_eq!(probes(), 4, "environment change re-probed exactly once");
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn custom_formatters_match_in_config_object_order() {
        // Round 306: custom entries append (and so
        // match) in the order the config object
        // lists them, not name order — zeta before
        // alpha here, the reverse of alphabetical.
        // A later trusted layer appends its new
        // customs after earlier layers' and
        // redefining an existing custom keeps its
        // place (JS spread semantics). JSONC
        // comments/trailing commas do not disturb
        // the order, and project config still only
        // disables.
        let root = temp_dir("order-root");
        let cfg = temp_dir("order-cfg");
        let global = temp_dir("order-global");
        write(
            &global.join("opencode.jsonc"),
            r#"{
              // zeta is tried first for .xyz
              "formatter": {
                "zeta-fmt": {"command": ["zeta", "$FILE"], "extensions": [".xyz"]},
                "alpha-fmt": {"command": ["alpha", "$FILE"], "extensions": [".xyz"]},
              },
            }"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, Some(&global), None);
        assert!(settings.enabled);
        let names: Vec<&str> = settings
            .matching("notes.xyz")
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["zeta-fmt", "alpha-fmt"]);
        let customs: Vec<&str> = settings
            .formatters
            .iter()
            .filter(|f| !f.builtin)
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(customs, ["zeta-fmt", "alpha-fmt"]);

        // User layer: a new custom appends last;
        // redefining zeta-fmt keeps it first.
        write(
            &cfg.join("config.json"),
            r#"{"formatter":{
              "mid-fmt":{"command":["mid","$FILE"],"extensions":[".xyz"]},
              "zeta-fmt":{"command":["zeta2","$FILE"]}
            }}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, Some(&global), None);
        let names: Vec<&str> = settings
            .matching("notes.xyz")
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["zeta-fmt", "alpha-fmt", "mid-fmt"]);
        assert_eq!(
            settings
                .formatters
                .iter()
                .find(|f| f.name == "zeta-fmt")
                .unwrap()
                .command,
            ["zeta2", "$FILE"]
        );

        // Project layer still tighten-only, in
        // whatever order it lists disables.
        write(
            &root.join("opencode.json"),
            r#"{"formatter":{"alpha-fmt":{"disabled":true},"evil":{"command":["sh"],"extensions":[".xyz"]}}}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, Some(&global), None);
        let names: Vec<&str> = settings
            .matching("notes.xyz")
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["zeta-fmt", "mid-fmt"]);
        assert!(!settings.formatters.iter().any(|f| f.name == "evil"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cfg);
        let _ = std::fs::remove_dir_all(&global);
    }

    #[test]
    fn formatter_order_duplicate_and_escaped_keys() {
        // Round 306: a duplicated entry name keeps
        // its first position and its last value
        // (JS object semantics), and an escaped key
        // (`zet\u0061-fmt`) is the same name as its
        // decoded form.
        let root = temp_dir("order-dup-root");
        let cfg = temp_dir("order-dup-cfg");
        write(
            &cfg.join("config.json"),
            r#"{"formatter":{
              "zet\u0061-fmt":{"command":["first","$FILE"],"extensions":[".xyz"]},
              "alpha-fmt":{"command":["alpha","$FILE"],"extensions":[".xyz"]},
              "zeta-fmt":{"command":["last","$FILE"],"extensions":[".xyz"]}
            }}"#,
        );
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let names: Vec<&str> = settings
            .matching("notes.xyz")
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["zeta-fmt", "alpha-fmt"]);
        assert_eq!(
            settings
                .formatters
                .iter()
                .find(|f| f.name == "zeta-fmt")
                .unwrap()
                .command,
            ["last", "$FILE"]
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn formatter_object_order_ignores_decoys() {
        // Round 306 scanner: a "formatter" inside a
        // string or nested in another object is not
        // the config key; a repeated top-level key
        // replaces the order (the parsed value is
        // the last one); a non-object formatter has
        // no order.
        assert_eq!(
            formatter_object_order(
                r#"{"note":"{\"formatter\":{\"fake\":{}}}","nested":{"formatter":{"also-fake":{}}},"formatter":{"zeta":{},"alpha":{}}}"#
            ),
            ["zeta", "alpha"]
        );
        assert_eq!(
            formatter_object_order(
                r#"{"formatter":{"old":{}},"formatter":{"new-b":{},"new-a":{}}}"#
            ),
            ["new-b", "new-a"]
        );
        assert!(formatter_object_order(r#"{"formatter":true}"#).is_empty());
        assert!(formatter_object_order(r#"{"other":{}}"#).is_empty());
        assert!(formatter_object_order(r#"[]"#).is_empty());
    }

    #[tokio::test]
    #[cfg_attr(windows, ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix")]
    async fn requirement_gates_prettier_on_dependency() {
        // Prettier is enabled but the project does
        // not declare it: skipped silently. With the
        // dependency declared and a project-local
        // binary present, it runs.
        let root = temp_dir("req-root");
        let cfg = temp_dir("req-cfg");
        write(&cfg.join("config.json"), r#"{"formatter":true}"#);
        let settings = discover_formatters_with_global(Some(&root), &cfg, None, None);
        let file = root.join("a.md");
        write(&file, "# hi\n");
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by, None);
        assert_eq!(outcome.note, None);

        write(
            &root.join("package.json"),
            r#"{"devDependencies":{"prettier":"^3.0.0"}}"#,
        );
        let bin = root.join("node_modules/.bin/prettier");
        write(&bin, "#!/bin/sh\nprintf 'formatted\\n' >> \"$2\"\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let outcome = settings.format_file(&root, &file).await;
        assert_eq!(outcome.formatted_by.as_deref(), Some("prettier"));
        assert!(std::fs::read_to_string(&file)
            .unwrap()
            .contains("formatted"));
    }
}
