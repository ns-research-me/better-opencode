//! Custom / plugin slash commands: Markdown files and
//! (round 231) JSON-config entries.
//!
//! A command is a plain `.md` file: optional YAML-lite frontmatter
//! (`description`, `argument-hint`, `mode`/`agent`, `model`,
//! `variant`) and a
//! prompt-template body. Typing `/review src/main.rs` in the composer
//! (or `boc chat … "/review src/main.rs"`) expands the template —
//! `$ARGUMENTS`, `$1`…`$9`, `$$` for a literal `$` — and sends the
//! result as that turn's prompt. The stored transcript keeps the
//! invocation exactly as typed (like `@file` mentions); the expanded
//! prompt is per-turn context, re-read from disk on edit/regenerate.
//! `//text` escapes a leading slash and sends `/text` literally.
//!
//! Discovery (first definition of a name wins, in this order;
//! Markdown beats JSON for the same name, mirroring agents).
//! Round 301: project sources are read from the root and then
//! each ancestor up to the `.git` boundary, nearest first
//! (the agents round-301 rules; no boundary, no inheritance):
//!
//! 1. project: `<dir>/.boc/commands/*.md`
//! 2. project (OpenCode-compatible): `<dir>/.opencode/command/*.md`
//!    and `<dir>/.opencode/commands/*.md`
//! 3. project JSON (round 231): the `"command"` / `"commands"`
//!    maps of `<dir>/.opencode/opencode.jsonc|json` (whole
//!    chain), then `<dir>/opencode.jsonc|json` (whole chain)
//!    — read live, commands only
//! 4. user: `<config_dir>/commands/*.md`, then the
//!    `"command"` / `"commands"` maps of
//!    `<config_dir>/config.json`, then a custom config file
//!    named by `OPENCODE_CONFIG`
//! 5. global OpenCode (round 231): `<global>/command/*.md`,
//!    `<global>/commands/*.md`, then
//!    `<global>/opencode.jsonc|json`, where `<global>` is
//!    `OPENCODE_CONFIG_DIR` or `~/.config/opencode`
//! 6. project plugins: `<dir>/.boc/plugins/<plugin>/commands/*.md`
//!    (whole ancestor chain, nearest first)
//! 7. user plugins: `<config_dir>/plugins/<plugin>/commands/*.md`
//!
//! A JSON entry is `{ "template": "...", "description": ...,
//! "agent": ..., "model": ..., "variant": ..., "subtask": ... }`
//! (OpenCode's
//! shape; `subagent` is the newer spelling of `subtask`, and
//! when both maps name one command a valid native V2
//! `"commands"` entry wins over `"command"`, as `"agents"`
//! does for agents — round 296). Round 242: `agent:` and
//! `subtask:`/`subagent:` apply, with OpenCode's shape —
//! `agent: "plan"|"build"` sets the turn mode (and loads
//! that built-in's override as the primary), a custom
//! primary/all agent becomes the turn's primary agent, a
//! subagent agent (or `subtask: true` with any agent, or
//! no agent) runs the expanded prompt as a deterministic
//! read-only child before the primary turn (the round-220
//! `@agent` machinery; not a background child session —
//! the report joins the primary prompt and the primary
//! still answers), and `subtask: false` forces the current
//! session even for a subagent agent. An unknown/disabled
//! command agent refuses the turn by name before anything
//! is stored or contacted. A whole-template `{file:<path>}` reads
//! from inside the config file's own directory tree;
//! `{env:...}` is never substituted (it would put secrets
//! into prompts and listings).
//!
//! Round 297: command variants apply. V2 joins the
//! variant to the model (`model: provider/model#high`);
//! V1 carried a separate `variant:` field. Both parse
//! here (Markdown + JSON), a valid `model#variant`
//! wins over a separate `variant` regardless of order
//! (round 296 precedence), and the split model — never
//! the `#variant` suffix — is what model resolution
//! sees. Application (CLI + desktop, shared core
//! `variants::apply_command_variant`): explicit flag /
//! Reasoning picker > command variant > agent > config;
//! a declared variant resolves only from trusted/user
//! config against the model the turn actually runs,
//! a reasoning-level name applies as reasoning effort,
//! anything else is named not applied. A variant tied
//! to a command model that does not apply (explicit
//! preset/model, unknown provider) does not apply
//! either — it is never silently retargeted at a
//! different model. A separate `variant` with no
//! `model` applies to the turn model.
//!
//! A plugin is just a folder of Markdown commands — there is no code
//! execution, no install step and no registry. Plugin commands are
//! namespaced by folder: `plugins/git-tools/commands/commit-msg.md`
//! is invoked as `/git-tools:commit-msg`. A subdirectory inside a
//! `commands/` folder namespaces the same way (`commands/git/log.md`
//! → `/git:log`).
//!
//! Safety, stated plainly: a command file is a *prompt*, nothing
//! more. Shell-injection syntax some tools support (`` !`cmd` ``) is
//! **not** executed here — it is left in the prompt as literal text
//! and reported as a warning. Tool calls the model then makes still
//! go through the normal permission gate, and `mode: plan` in
//! frontmatter makes the turn read-only in core. Even so, only use
//! command files from sources you trust: a prompt can ask the agent
//! to do things, and approving those tool calls is still on you.
//! Symlinked command files/directories are skipped (a checkout
//! should not be able to point the loader outside the project),
//! files are capped at 64 KiB, and at most [`MAX_COMMANDS`] commands
//! load. A broken file never blocks the rest: it lands in
//! [`CommandCatalog::errors`] with the reason.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::types::AgentMode;

/// Largest command file accepted (bytes). Prompts, not books.
pub const MAX_COMMAND_BYTES: u64 = 64 * 1024;
/// Most commands loaded from all sources combined.
pub const MAX_COMMANDS: usize = 200;
/// Largest JSON config file read for commands (bytes),
/// as for agents: the file may hold much else besides.
pub const MAX_COMMAND_CONFIG_BYTES: u64 = 1024 * 1024;

/// Where a command was found. Serialized kebab-case for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommandSource {
    Project,
    ProjectOpencode,
    /// Round 231: a `"command"`/`"commands"` entry in
    /// project `opencode.json(c)`.
    ProjectConfig,
    User,
    /// Round 231: global OpenCode dir
    /// (`~/.config/opencode`, `OPENCODE_CONFIG_DIR`,
    /// or an `OPENCODE_CONFIG` file).
    GlobalOpencode,
    ProjectPlugin,
    UserPlugin,
}

impl CommandSource {
    pub fn label(self) -> &'static str {
        match self {
            CommandSource::Project => "project",
            CommandSource::ProjectOpencode => "project (.opencode)",
            CommandSource::ProjectConfig => "project (opencode.json)",
            CommandSource::User => "user",
            CommandSource::GlobalOpencode => "global (opencode)",
            CommandSource::ProjectPlugin => "project plugin",
            CommandSource::UserPlugin => "user plugin",
        }
    }
}

/// One loaded Markdown command. `body` is the raw template; use
/// [`expand`] to substitute arguments.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CustomCommand {
    /// Invocation name without the slash, e.g. `review` or
    /// `git-tools:commit-msg`.
    pub name: String,
    pub description: Option<String>,
    pub argument_hint: Option<String>,
    /// Frontmatter `mode:` / `agent:` — when set, it wins over the
    /// UI/CLI mode for that one turn (`plan` = read-only).
    #[serde(serialize_with = "serialize_mode")]
    pub mode: Option<AgentMode>,
    /// `agent:` naming a custom agent (round 231;
    /// applied round 242 — see module doc).
    /// `agent: plan|build` sets `mode` instead.
    pub agent: Option<String>,
    /// `subtask:`/`subagent:` (round 242): `true`
    /// forces a read-only child run, `false` forces
    /// the current session, absent follows the
    /// agent's kind. `subagent` wins when both are
    /// given.
    pub subtask: Option<bool>,
    /// Frontmatter `model:` (`preset::model` or
    /// `preset/model`), with any V2 `#variant` suffix
    /// split into `variant` (round 297) so model
    /// resolution never sees it. The shell applies it
    /// only when the preset exists; otherwise the turn
    /// keeps the selected model and the result says so.
    pub model: Option<String>,
    /// Round 297: the command variant — split from
    /// `model#variant` (V2, wins) or the separate V1
    /// `variant:` field, normalized lowercase.
    pub variant: Option<String>,
    pub body: String,
    pub source: CommandSource,
    /// Plugin folder name, for plugin commands.
    pub plugin: Option<String>,
    /// File the command came from (display/diagnostics).
    pub source_path: String,
    /// Non-fatal problems (unknown frontmatter keys, unexecuted
    /// shell syntax, …). Shown to the user, never silently dropped.
    pub warnings: Vec<String>,
}

fn serialize_mode<S: serde::Serializer>(
    mode: &Option<AgentMode>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match mode {
        Some(mode) => serializer.serialize_some(mode.as_str()),
        None => serializer.serialize_none(),
    }
}

/// A file that could not be loaded, with the reason.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CommandLoadError {
    pub path: String,
    pub message: String,
}

/// Everything discovery found. `commands` is sorted by name;
/// `errors` explains every skipped file.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CommandCatalog {
    pub commands: Vec<CustomCommand>,
    pub errors: Vec<CommandLoadError>,
}

impl CommandCatalog {
    pub fn get(&self, name: &str) -> Option<&CustomCommand> {
        let name = name.to_ascii_lowercase();
        self.commands.iter().find(|c| c.name == name)
    }

    /// Comma-separated `/name` list for error messages (capped).
    pub fn names_hint(&self) -> String {
        if self.commands.is_empty() {
            return "no custom commands are defined (add .boc/commands/<name>.md to the project, a \"command\" map to opencode.json, or commands/<name>.md to the app config dir)".to_string();
        }
        let mut names: Vec<String> = self
            .commands
            .iter()
            .take(12)
            .map(|c| format!("/{}", c.name))
            .collect();
        if self.commands.len() > names.len() {
            names.push(format!("… and {} more", self.commands.len() - names.len()));
        }
        format!("available: {}", names.join(", "))
    }
}

/// The result of expanding one invocation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExpandedCommand {
    pub name: String,
    /// The prompt the model sees for this turn.
    pub prompt: String,
    #[serde(serialize_with = "serialize_mode")]
    pub mode: Option<AgentMode>,
    /// Custom agent the command asked for (round
    /// 231; applied round 242).
    pub agent: Option<String>,
    /// `subtask:`/`subagent:` as written (round 242).
    pub subtask: Option<bool>,
    pub model: Option<String>,
    /// Round 297: command variant (see
    /// [`CustomCommand::variant`]).
    pub variant: Option<String>,
    pub description: Option<String>,
    pub source: CommandSource,
    pub source_path: String,
    pub warnings: Vec<String>,
}

/// Is `name` a valid invocation name (`review`, `git:log`,
/// `git-tools:commit-msg`)? Lowercase letters/digits, `-`, `_`,
/// `:`-separated segments, each starting alphanumeric.
pub fn valid_command_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name.split(':').all(|segment| {
            !segment.is_empty()
                && segment.len() <= 40
                && segment
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric())
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

/// Parse a composer message as a slash invocation: `/name args…`.
/// Returns `None` for ordinary text and for the `//escape` form.
/// The name is lowercased; `args` is the rest verbatim (may be
/// empty, may span lines).
pub fn parse_invocation(text: &str) -> Option<(String, String)> {
    let rest = text.trim_start().strip_prefix('/')?;
    if rest.starts_with('/') {
        return None; // //escape — literal text, handled by caller
    }
    let (name, args) = match rest.find(|c: char| c.is_whitespace()) {
        Some(at) => (&rest[..at], rest[at..].trim_start()),
        None => (rest, ""),
    };
    let name = name.to_ascii_lowercase();
    if !valid_command_name(&name) {
        return None;
    }
    Some((name, args.to_string()))
}

/// The literal text for a `//escaped` message (`//review` → `/review`),
/// or `None` when the message is not escaped.
pub fn unescape_slash(text: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let leading = text.len() - trimmed.len();
    trimmed
        .strip_prefix("//")
        .map(|rest| format!("{}/{rest}", &text[..leading]))
}

/// Split invocation arguments for `$1`…`$9`: whitespace-separated,
/// with single/double quotes grouping (quotes are removed).
/// `$ARGUMENTS` always keeps the raw string.
pub fn split_args(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in args.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => current.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started || !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => current.push(c),
        }
    }
    if started || !current.is_empty() {
        out.push(current);
    }
    out
}

/// Expand one command's template with raw invocation arguments.
///
/// - `$ARGUMENTS` / `${ARGUMENTS}` → the raw argument string
/// - `$1`…`$9` / `${1}`… → positional args (quote-aware split);
///   a missing position expands to empty and adds a warning
/// - `$$` → a literal `$`
/// - no placeholder at all + non-empty args → args are appended
///   under an `Arguments:` heading, so they are never silently lost
pub fn expand(command: &CustomCommand, args: &str) -> ExpandedCommand {
    let positional = split_args(args);
    let mut warnings = command.warnings.clone();
    let mut prompt = String::with_capacity(command.body.len() + args.len());
    let mut used_placeholder = false;
    let mut chars = command.body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            prompt.push(c);
            continue;
        }
        match chars.peek() {
            Some('$') => {
                chars.next();
                prompt.push('$');
            }
            Some('{') => {
                // ${ARGUMENTS} / ${1}; anything else stays literal.
                let mut inner = String::new();
                let mut closed = false;
                let mut lookahead = chars.clone();
                lookahead.next(); // '{'
                for c in lookahead.by_ref() {
                    if c == '}' {
                        closed = true;
                        break;
                    }
                    inner.push(c);
                    if inner.len() > 16 {
                        break;
                    }
                }
                if closed && inner == "ARGUMENTS" {
                    chars = lookahead;
                    used_placeholder = true;
                    prompt.push_str(args);
                } else if closed
                    && inner.len() == 1
                    && inner
                        .chars()
                        .next()
                        .is_some_and(|d| ('1'..='9').contains(&d))
                {
                    chars = lookahead;
                    used_placeholder = true;
                    push_positional(&mut prompt, &mut warnings, &positional, &inner);
                } else {
                    prompt.push('$');
                }
            }
            Some(d) if ('1'..='9').contains(d) => {
                let digit = chars.next().unwrap().to_string();
                used_placeholder = true;
                push_positional(&mut prompt, &mut warnings, &positional, &digit);
            }
            _ => {
                // $ARGUMENTS (word-boundary checked so $ARGUMENTSX
                // stays literal), else a literal $.
                let rest: String = chars.clone().take(9).collect();
                if rest == "ARGUMENTS"
                    && !chars
                        .clone()
                        .nth(9)
                        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    for _ in 0..9 {
                        chars.next();
                    }
                    used_placeholder = true;
                    prompt.push_str(args);
                } else {
                    prompt.push('$');
                }
            }
        }
    }
    let mut prompt = prompt.trim().to_string();
    if !used_placeholder && !args.trim().is_empty() {
        prompt.push_str("\n\nArguments: ");
        prompt.push_str(args.trim());
    }
    ExpandedCommand {
        name: command.name.clone(),
        prompt,
        mode: command.mode,
        agent: command.agent.clone(),
        subtask: command.subtask,
        model: command.model.clone(),
        variant: command.variant.clone(),
        description: command.description.clone(),
        source: command.source,
        source_path: command.source_path.clone(),
        warnings,
    }
}

fn push_positional(
    prompt: &mut String,
    warnings: &mut Vec<String>,
    positional: &[String],
    digit: &str,
) {
    let index: usize = digit.parse().unwrap_or(0);
    match positional.get(index - 1) {
        Some(value) => prompt.push_str(value),
        None => warnings.push(format!(
            "template uses ${digit} but the invocation gave {} argument(s); expanded to empty",
            positional.len()
        )),
    }
}

/// Parse one Markdown command file. `name` comes from the file path
/// (already validated/namespaced by discovery); frontmatter cannot
/// rename a command.
pub fn parse_command_markdown(
    name: &str,
    source: CommandSource,
    plugin: Option<String>,
    source_path: &Path,
    text: &str,
) -> Result<CustomCommand, String> {
    let mut description = None;
    let mut argument_hint = None;
    let mut mode = None;
    let mut agent = None;
    let mut subtask = None;
    let mut model = None;
    let mut variant = None;
    let mut warnings = Vec::new();

    let body = match split_frontmatter(text) {
        Some((frontmatter, body)) => {
            for line in frontmatter.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((key, value)) = line.split_once(':') else {
                    warnings.push(format!(
                        "ignored frontmatter line without 'key: value': {line}"
                    ));
                    continue;
                };
                let key = key.trim().to_ascii_lowercase();
                let value = unquote(value.trim());
                match key.as_str() {
                    "description" => description = non_empty(value),
                    "argument-hint" | "argument_hint" | "args" => argument_hint = non_empty(value),
                    "mode" | "agent" => {
                        let lowered = value.to_ascii_lowercase();
                        match AgentMode::parse(Some(&lowered)) {
                            // AgentMode::parse treats absent/empty as
                            // build; an explicit empty value means unset.
                            Some(parsed) if !value.is_empty() => mode = Some(parsed),
                            _ if value.is_empty() => {}
                            // Round 231: `agent: <custom>` is
                            // recorded; round 242 applies it
                            // (see module doc).
                            _ if key == "agent"
                                && crate::agents::valid_agent_name(&lowered) =>
                            {
                                agent = Some(lowered);
                            }
                            _ => warnings.push(
                                "ignored mode/agent value (expected \"plan\", \"build\", or a custom agent ID under 'agent'; the value is not echoed)"
                                    .to_string(),
                            ),
                        }
                    }
                    "model" => model = non_empty(value),
                    // Round 297: V1 separate variant;
                    // `model#variant` (V2) wins below,
                    // whatever the frontmatter order.
                    "variant" => {
                        variant =
                            crate::agents::parse_variant_name(&value, &mut warnings, "command")
                    }
                    "name" => warnings.push(
                        "frontmatter 'name' is ignored — the file name is the command name"
                            .to_string(),
                    ),
                    // Round 242: subtask/subagent apply;
                    // `subagent` (V2 spelling) wins when
                    // both are given, so only it may
                    // overwrite a value `subtask` set —
                    // frontmatter order must not matter.
                    "subtask" | "subagent" => match value.to_ascii_lowercase().as_str() {
                        "true" | "false" => {
                            let flag = value.eq_ignore_ascii_case("true");
                            if key == "subagent" || subtask.is_none() {
                                subtask = Some(flag);
                            }
                        }
                        _ => warnings.push(format!(
                            "ignored {key} value {value:?} (expected true or false)"
                        )),
                    },
                    other => warnings.push(format!("ignored unknown frontmatter key: {other}")),
                }
            }
            body
        }
        None => text,
    };

    // Round 297: V2 `model#variant` wins over the
    // separate V1 `variant:` (either order); an
    // unusable `#suffix` stays part of the model
    // string, exactly as for agents.
    let (model, model_variant) = crate::agents::split_model_variant(model);
    let variant = match (variant, model_variant) {
        (Some(_), Some(from_model)) => {
            warnings.push("both variant and model#variant given; model#variant wins".to_string());
            Some(from_model)
        }
        (separate, from_model) => from_model.or(separate),
    };
    let body = body.trim().to_string();
    if body.is_empty() {
        return Err("command file has no prompt body".to_string());
    }
    if body.contains("!`") {
        warnings.push(
            "body contains shell-injection syntax (!`…`): it is NOT executed here and stays in the prompt as literal text"
                .to_string(),
        );
    }
    Ok(CustomCommand {
        name: name.to_string(),
        description,
        argument_hint,
        mode,
        agent,
        subtask,
        model,
        variant,
        body,
        source,
        plugin,
        source_path: source_path.display().to_string(),
        warnings,
    })
}

fn non_empty(value: String) -> Option<String> {
    let value = value.trim().to_string();
    (!value.is_empty()).then_some(value)
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        value[1..value.len() - 1].to_string()
    } else {
        value.to_string()
    }
}

/// `---\n…\n---\n` at the very start of the file. An unterminated
/// block is not frontmatter — the whole file is the body.
fn split_frontmatter(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix("---")?;
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))?;
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim() == "---" {
            return Some((&rest[..offset], &rest[offset + line.len()..]));
        }
        offset += line.len();
    }
    None
}

/// Parse one JSON-config command (round 231): the
/// `"command": { "<name>": { "template": ... } }`
/// shape OpenCode uses (`"commands"` in V2). Strict
/// types: a wrong-typed field warns by field name
/// (its value is never echoed) and is ignored,
/// unknown keys warn by name; `template` is
/// required. `agent: plan|build` sets the mode, a
/// custom agent name applies (round 242), and
/// `subtask`/`subagent` apply (`subagent` wins when
/// both are given, as in OpenCode V2). Round 297:
/// `variant` (V1) and `model#variant` (V2, wins)
/// parse as in Markdown. A whole-template
/// `{file:<path>}` reads inside the config file's
/// own directory tree; `{env:...}` is left literal
/// with a warning.
pub fn parse_command_json(
    name: &str,
    source: CommandSource,
    source_path: &Path,
    value: &serde_json::Value,
) -> Result<CustomCommand, String> {
    let Some(obj) = value.as_object() else {
        return Err("command entry is not a JSON object".to_string());
    };
    let mut warnings = Vec::new();
    let text_field = |key: &str, warnings: &mut Vec<String>| -> Option<String> {
        match obj.get(key) {
            None => None,
            Some(serde_json::Value::String(text)) => non_empty(text.clone()),
            Some(_) => {
                warnings.push(format!("ignored {key} value (expected a string)"));
                None
            }
        }
    };
    let description = text_field("description", &mut warnings);
    if let Some(text) = &description {
        if text.chars().count() > 2000 {
            return Err("command description exceeds 2000 characters".to_string());
        }
    }
    let argument_hint = text_field("argument-hint", &mut warnings)
        .or_else(|| text_field("argument_hint", &mut warnings));
    let mut mode = None;
    let mut agent = None;
    if let Some(text) = text_field("agent", &mut warnings) {
        let lowered = text.to_ascii_lowercase();
        match AgentMode::parse(Some(&lowered)) {
            Some(parsed) => mode = Some(parsed),
            None if crate::agents::valid_agent_name(&lowered) => {
                agent = Some(lowered);
            }
            None => warnings.push(
                "ignored agent value (expected \"plan\", \"build\", or a \
                 custom agent name)"
                    .to_string(),
            ),
        }
    }
    // `mode` is not an OpenCode JSON-command field,
    // but Markdown frontmatter accepts it; accept
    // plan/build here too rather than warning a
    // migrating user for a spelling that works in
    // the other form. An explicit `agent` wins.
    if let Some(text) = text_field("mode", &mut warnings) {
        match AgentMode::parse(Some(&text.to_ascii_lowercase())) {
            Some(parsed) => {
                if mode.is_none() && agent.is_none() {
                    mode = Some(parsed);
                }
            }
            None => {
                warnings.push("ignored mode value (expected \"plan\" or \"build\")".to_string())
            }
        }
    }
    // Round 341: `model` accepts the expanded
    // selector object beside the string form;
    // its variant applies like `model#variant`
    // (winning over a separate `variant` field,
    // resolved below).
    let (model, object_variant) = match obj.get("model") {
        None => (None, None),
        Some(value) => {
            let (selector, problems) = crate::small_model::parse_model_selector(value);
            for problem in problems {
                warnings.push(format!("ignored {problem}"));
            }
            match selector {
                Some(selector)
                    if selector.reference.chars().count() <= 200
                        && !selector
                            .reference
                            .chars()
                            .any(|c| c.is_whitespace() || c.is_control()) =>
                {
                    (Some(selector.reference), selector.variant)
                }
                Some(_) => {
                    warnings.push(
                        "ignored model value (expected provider/model, at most \
                         200 characters, no whitespace)"
                            .to_string(),
                    );
                    (None, None)
                }
                None => (None, None),
            }
        }
    };
    // Round 297: V1 separate `variant`; the V2
    // `model#variant` split below wins over it.
    // Strict type: a wrong-typed value warns by
    // field name only, never echoed.
    let separate_variant = text_field("variant", &mut warnings)
        .and_then(|text| crate::agents::parse_variant_name(&text, &mut warnings, "command"));
    let (model, model_variant) = crate::agents::split_model_variant(model);
    let model_variant = model_variant.or_else(|| {
        object_variant
            .and_then(|text| crate::agents::parse_variant_name(&text, &mut warnings, "command"))
    });
    let variant = match (separate_variant, model_variant) {
        (Some(_), Some(from_model)) => {
            warnings.push("both variant and model#variant given; model#variant wins".to_string());
            Some(from_model)
        }
        (separate, from_model) => from_model.or(separate),
    };
    // subtask/subagent: `subagent` (V2 spelling)
    // wins when both are present.
    let mut subtask: Option<bool> = None;
    for key in ["subtask", "subagent"] {
        match obj.get(key) {
            None => {}
            Some(serde_json::Value::Bool(flag)) => subtask = Some(*flag),
            Some(_) => warnings.push(format!("ignored {key} value (expected true or false)")),
        }
    }
    for key in obj.keys() {
        match key.as_str() {
            "template" | "description" | "agent" | "mode" | "model" | "variant" | "subtask"
            | "subagent" | "argument-hint" | "argument_hint" => {}
            "name" => warnings.push(
                "command 'name' field is ignored — the config map key is \
                 the command name"
                    .to_string(),
            ),
            other
                if other.chars().count() <= 40
                    && other
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
            {
                warnings.push(format!("ignored unknown command key: {other}"));
            }
            _ => warnings.push("ignored an unknown command key".to_string()),
        }
    }
    let template = match obj.get("template") {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(_) => return Err("command 'template' is not a string".to_string()),
        None => return Err("command entry has no 'template' (OpenCode requires one)".to_string()),
    };
    let body = resolve_json_template(&template, source_path, &mut warnings)?;
    if body.contains("!`") {
        warnings.push(
            "template contains shell-injection syntax (!`…`): it is NOT \
             executed here and stays in the prompt as literal text"
                .to_string(),
        );
    }
    Ok(CustomCommand {
        name: name.to_string(),
        description,
        argument_hint,
        mode,
        agent,
        subtask,
        model,
        variant,
        body,
        source,
        plugin: None,
        source_path: source_path.display().to_string(),
        warnings,
    })
}

/// A JSON command `template`: literal text, or a
/// whole `{file:<path>}` reference resolved inside
/// the config file's own directory tree
/// (canonicalized, so `..` and symlinks cannot
/// escape it — a project config must not turn a
/// command template into a read of files outside
/// the checkout). `{env:...}` is left literal with
/// a warning: substituting it would put secrets
/// into prompts, listings and model context.
fn resolve_json_template(
    text: &str,
    source_path: &Path,
    warnings: &mut Vec<String>,
) -> Result<String, String> {
    let trimmed = text.trim();
    if let Some(rest) = trimmed.strip_prefix("{file:") {
        if let Some(rel) = rest.strip_suffix('}') {
            let rel = rel.trim();
            let base = source_path.parent().unwrap_or_else(|| Path::new("."));
            let refused = || {
                "template {file:...} reference refused (outside the config \
                 directory, missing, oversized, or not UTF-8)"
                    .to_string()
            };
            let base = base.canonicalize().map_err(|_| refused())?;
            let target = base.join(rel).canonicalize().map_err(|_| refused())?;
            if !target.starts_with(&base) || !target.is_file() {
                return Err(refused());
            }
            let meta = std::fs::metadata(&target).map_err(|_| refused())?;
            if meta.len() > MAX_COMMAND_BYTES {
                return Err(refused());
            }
            let body = std::fs::read_to_string(&target).map_err(|_| refused())?;
            let body = body.trim().to_string();
            if body.is_empty() {
                return Err("template {file:...} reference is empty".to_string());
            }
            return Ok(body);
        }
    }
    if text.contains("{env:") {
        warnings
            .push("template {env:...} references are not substituted (left literal)".to_string());
    }
    if text.contains("{file:") {
        warnings.push(
            "template {file:...} is only substituted as the whole template \
             (left literal)"
                .to_string(),
        );
    }
    if text.len() as u64 > MAX_COMMAND_BYTES {
        return Err(format!(
            "command template exceeds the {MAX_COMMAND_BYTES}-byte command limit"
        ));
    }
    let body = trimmed.to_string();
    if body.is_empty() {
        return Err("command entry has an empty 'template'".to_string());
    }
    Ok(body)
}

/// Load the `"commands"` / `"command"` maps of one
/// JSON/JSONC config file (round 231). A missing
/// file is normal; a symlinked, oversized or
/// unparseable file is one collected error and
/// nothing from it loads — never a silent partial.
/// When both maps name one command, a valid native
/// V2 `"commands"` entry wins over the v1
/// `"command"` entry (round 296, OpenCode's
/// migration rule, regardless of key order); an
/// invalid `"commands"` entry overrides nothing
/// and the v1 entry applies, warned by map name.
/// Names a higher-precedence source already
/// defined are skipped (Markdown wins).
fn load_json_commands(
    path: &Path,
    source: CommandSource,
    by_name: &mut BTreeMap<String, CustomCommand>,
    errors: &mut Vec<CommandLoadError>,
) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if meta.file_type().is_symlink() {
        errors.push(CommandLoadError {
            path: path.display().to_string(),
            message: "skipped: symlinked config files are not loaded for commands".to_string(),
        });
        return;
    }
    if !meta.is_file() {
        return;
    }
    if meta.len() > MAX_COMMAND_CONFIG_BYTES {
        errors.push(CommandLoadError {
            path: path.display().to_string(),
            message: format!(
                "skipped: {} bytes exceeds the {MAX_COMMAND_CONFIG_BYTES}-byte config limit for commands",
                meta.len()
            ),
        });
        return;
    }
    let root = match std::fs::read_to_string(path)
        .map_err(|err| format!("could not read: {err}"))
        .and_then(|text| {
            crate::config::strip_jsonc(&text)
                .map_err(|_| "invalid JSONC (commands skipped)".to_string())
        })
        .and_then(|stripped| {
            serde_json::from_str::<serde_json::Value>(&stripped)
                .map_err(|err| format!("invalid JSON at line {} (commands skipped)", err.line()))
        }) {
        Ok(root) => root,
        Err(message) => {
            errors.push(CommandLoadError {
                path: path.display().to_string(),
                message,
            });
            return;
        }
    };
    let Some(obj) = root.as_object() else {
        return;
    };
    // Round 296: candidates per name in
    // precedence order — native V2 "commands",
    // then v1 "command". Within one map a
    // repeated (case-folded) name keeps its last
    // entry, as before.
    let mut entries: BTreeMap<String, Vec<(&str, serde_json::Value)>> = BTreeMap::new();
    for key in ["commands", "command"] {
        match obj.get(key) {
            None => {}
            Some(serde_json::Value::Object(map)) => {
                let mut per_map: BTreeMap<String, serde_json::Value> = BTreeMap::new();
                for (name, value) in map {
                    per_map.insert(name.to_ascii_lowercase(), value.clone());
                }
                for (name, value) in per_map {
                    entries.entry(name).or_default().push((key, value));
                }
            }
            Some(_) => errors.push(CommandLoadError {
                path: path.display().to_string(),
                message: format!("\"{key}\" is not an object of commands; skipped"),
            }),
        }
    }
    for (name, candidates) in entries {
        if by_name.contains_key(&name) {
            continue; // higher-precedence source already won
        }
        if !valid_command_name(&name) {
            errors.push(CommandLoadError {
                path: path.display().to_string(),
                message: "skipped a command entry whose name is not a valid command name \
                          (lowercase letters/digits, '-', '_', ':'-separated)"
                    .to_string(),
            });
            continue;
        }
        let duplicate = candidates.len() > 1;
        let mut loaded = None;
        let mut first_error = None;
        for (key, value) in &candidates {
            match parse_command_json(&name, source, path, value) {
                Ok(mut command) => {
                    if duplicate {
                        command.warnings.push(format!(
                            "defined in both \"commands\" and \"command\"; the \
                             \"{key}\" entry wins"
                        ));
                    }
                    loaded = Some(command);
                    break;
                }
                Err(message) => {
                    if first_error.is_none() {
                        first_error = Some(message);
                    }
                }
            }
        }
        match loaded {
            Some(command) => {
                by_name.insert(name, command);
            }
            None => errors.push(CommandLoadError {
                path: path.display().to_string(),
                message: format!(
                    "command '{name}': {}",
                    first_error.unwrap_or_else(|| "no usable entry".to_string())
                ),
            }),
        }
    }
}

/// Discover commands for a project + user config
/// dir, including the global OpenCode dir and an
/// `OPENCODE_CONFIG` file from the real environment
/// (round 231, as agents do). Missing
/// directories/files are normal (no commands),
/// never an error.
pub fn discover_commands(project_root: Option<&Path>, config_dir: &Path) -> CommandCatalog {
    let env = |name: &str| std::env::var(name).ok();
    let global = crate::agents::global_opencode_dir(dirs::home_dir().as_deref(), &env);
    let custom = env("OPENCODE_CONFIG")
        .filter(|v| !v.trim().is_empty())
        .map(|v| PathBuf::from(v.trim()));
    discover_commands_with_global(
        project_root,
        config_dir,
        global.as_deref(),
        custom.as_deref(),
    )
}

/// [`discover_commands`] with explicit global/custom
/// locations (tests, and callers that resolved
/// them). Precedence is the module doc's list:
/// project Markdown, project JSON, user Markdown,
/// user config JSON, custom config file, global
/// Markdown, global JSON, plugins — first name wins.
pub fn discover_commands_with_global(
    project_root: Option<&Path>,
    config_dir: &Path,
    global_dir: Option<&Path>,
    custom_config: Option<&Path>,
) -> CommandCatalog {
    let mut by_name: BTreeMap<String, CustomCommand> = BTreeMap::new();
    let mut errors = Vec::new();

    // Round 301: ancestor chain (root, then each
    // ancestor to the `.git` boundary, nearest
    // first) — same rules as agents: project-layer
    // trust at every depth, Markdown beats JSON,
    // `.opencode` JSON beats direct config across
    // the chain, an ancestor source resolving
    // outside the checkout is named and skipped.
    let chain: Vec<PathBuf> = project_root
        .map(crate::paths::project_chain_dirs)
        .unwrap_or_default();
    let boundary = chain.last().cloned();
    let ancestor_ok = |path: &Path, errors: &mut Vec<CommandLoadError>| -> bool {
        match &boundary {
            Some(boundary) if path.exists() && !crate::paths::canonical_within(path, boundary) => {
                errors.push(CommandLoadError {
                    path: path.display().to_string(),
                    message: "skipped: ancestor command source resolves outside the \
                              checkout (symlink); not loaded"
                        .to_string(),
                });
                false
            }
            _ => true,
        }
    };
    for (depth, dir) in chain.iter().enumerate() {
        for (source_dir, source) in [
            (dir.join(".boc").join("commands"), CommandSource::Project),
            (
                dir.join(".opencode").join("command"),
                CommandSource::ProjectOpencode,
            ),
            (
                dir.join(".opencode").join("commands"),
                CommandSource::ProjectOpencode,
            ),
        ] {
            if depth == 0 || ancestor_ok(&source_dir, &mut errors) {
                load_dir(&source_dir, source, None, None, &mut by_name, &mut errors);
            }
        }
    }
    for in_opencode in [true, false] {
        for (depth, dir) in chain.iter().enumerate() {
            for name in ["opencode.jsonc", "opencode.json"] {
                let path = if in_opencode {
                    dir.join(".opencode").join(name)
                } else {
                    dir.join(name)
                };
                if depth == 0 || ancestor_ok(&path, &mut errors) {
                    load_json_commands(
                        &path,
                        CommandSource::ProjectConfig,
                        &mut by_name,
                        &mut errors,
                    );
                }
            }
        }
    }
    load_dir(
        &config_dir.join("commands"),
        CommandSource::User,
        None,
        None,
        &mut by_name,
        &mut errors,
    );
    load_json_commands(
        &config_dir.join("config.json"),
        CommandSource::User,
        &mut by_name,
        &mut errors,
    );
    if let Some(custom) = custom_config {
        load_json_commands(
            custom,
            CommandSource::GlobalOpencode,
            &mut by_name,
            &mut errors,
        );
    }
    if let Some(global) = global_dir {
        load_dir(
            &global.join("command"),
            CommandSource::GlobalOpencode,
            None,
            None,
            &mut by_name,
            &mut errors,
        );
        load_dir(
            &global.join("commands"),
            CommandSource::GlobalOpencode,
            None,
            None,
            &mut by_name,
            &mut errors,
        );
        for path in [global.join("opencode.jsonc"), global.join("opencode.json")] {
            load_json_commands(
                &path,
                CommandSource::GlobalOpencode,
                &mut by_name,
                &mut errors,
            );
        }
    }
    // Round 301: project plugins from the whole
    // ancestor chain too, nearest first, still
    // after every non-plugin source.
    for (depth, dir) in chain.iter().enumerate() {
        let plugins = dir.join(".boc").join("plugins");
        if depth == 0 || ancestor_ok(&plugins, &mut errors) {
            load_plugins(
                &plugins,
                CommandSource::ProjectPlugin,
                &mut by_name,
                &mut errors,
            );
        }
    }
    load_plugins(
        &config_dir.join("plugins"),
        CommandSource::UserPlugin,
        &mut by_name,
        &mut errors,
    );

    let mut commands: Vec<CustomCommand> = by_name.into_values().collect();
    if commands.len() > MAX_COMMANDS {
        errors.push(CommandLoadError {
            path: String::new(),
            message: format!(
                "{} commands found; only the first {MAX_COMMANDS} (by name) are loaded",
                commands.len()
            ),
        });
        commands.truncate(MAX_COMMANDS);
    }
    CommandCatalog { commands, errors }
}

fn load_plugins(
    plugins_dir: &Path,
    source: CommandSource,
    by_name: &mut BTreeMap<String, CustomCommand>,
    errors: &mut Vec<CommandLoadError>,
) {
    let Ok(entries) = std::fs::read_dir(plugins_dir) else {
        return;
    };
    let mut plugins: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink())
                && !e.file_name().to_string_lossy().starts_with('.')
        })
        .map(|e| e.path())
        .collect();
    plugins.sort();
    for plugin_dir in plugins {
        let plugin = plugin_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !valid_command_name(&plugin) || plugin.contains(':') {
            errors.push(CommandLoadError {
                path: plugin_dir.display().to_string(),
                message: format!(
                    "plugin folder name {plugin:?} is not a valid namespace (lowercase letters/digits, '-', '_')"
                ),
            });
            continue;
        }
        load_dir(
            &plugin_dir.join("commands"),
            source,
            Some(plugin.clone()),
            Some(plugin),
            by_name,
            errors,
        );
    }
}

/// Load `*.md` from one commands directory (plus one level of
/// subdirectories as namespaces). `namespace` prefixes every name
/// (plugin folder); a subdirectory adds another segment.
fn load_dir(
    dir: &Path,
    source: CommandSource,
    plugin: Option<String>,
    namespace: Option<String>,
    by_name: &mut BTreeMap<String, CustomCommand>,
    errors: &mut Vec<CommandLoadError>,
) {
    load_dir_inner(dir, source, plugin, namespace, 0, by_name, errors);
}

#[allow(clippy::too_many_arguments)]
fn load_dir_inner(
    dir: &Path,
    source: CommandSource,
    plugin: Option<String>,
    namespace: Option<String>,
    depth: usize,
    by_name: &mut BTreeMap<String, CustomCommand>,
    errors: &mut Vec<CommandLoadError>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if file_name.starts_with('.') {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            errors.push(CommandLoadError {
                path: path.display().to_string(),
                message: "skipped: symlinked command files/directories are not loaded".to_string(),
            });
            continue;
        }
        if meta.is_dir() {
            if depth == 0 {
                let segment = file_name.to_ascii_lowercase();
                if valid_command_name(&segment) && !segment.contains(':') {
                    let nested = match &namespace {
                        Some(ns) => format!("{ns}:{segment}"),
                        None => segment,
                    };
                    load_dir_inner(
                        &path,
                        source,
                        plugin.clone(),
                        Some(nested),
                        depth + 1,
                        by_name,
                        errors,
                    );
                } else {
                    errors.push(CommandLoadError {
                        path: path.display().to_string(),
                        message: format!(
                            "skipped: folder name {file_name:?} is not a valid command namespace"
                        ),
                    });
                }
            }
            continue;
        }
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let name = match &namespace {
            Some(ns) => format!("{ns}:{stem}"),
            None => stem,
        };
        if !valid_command_name(&name) {
            errors.push(CommandLoadError {
                path: path.display().to_string(),
                message: format!(
                    "skipped: file name does not make a valid command name ({name:?}); use lowercase letters/digits, '-', '_'"
                ),
            });
            continue;
        }
        if by_name.contains_key(&name) {
            continue; // higher-precedence source already won
        }
        if meta.len() > MAX_COMMAND_BYTES {
            errors.push(CommandLoadError {
                path: path.display().to_string(),
                message: format!(
                    "skipped: {} bytes exceeds the {MAX_COMMAND_BYTES}-byte command limit",
                    meta.len()
                ),
            });
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => match parse_command_markdown(&name, source, plugin.clone(), &path, &text) {
                Ok(command) => {
                    by_name.insert(name, command);
                }
                Err(message) => errors.push(CommandLoadError {
                    path: path.display().to_string(),
                    message,
                }),
            },
            Err(err) => errors.push(CommandLoadError {
                path: path.display().to_string(),
                message: format!("could not read: {err}"),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-commands-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn parse(text: &str) -> CustomCommand {
        parse_command_markdown(
            "review",
            CommandSource::Project,
            None,
            Path::new("review.md"),
            text,
        )
        .unwrap()
    }

    #[test]
    fn frontmatter_and_body_parse() {
        let cmd = parse(
            "---\ndescription: Review a file\nargument-hint: \"[path]\"\nmode: plan\nmodel: inferway/qwen-x\n---\nReview $ARGUMENTS carefully.\n",
        );
        assert_eq!(cmd.description.as_deref(), Some("Review a file"));
        assert_eq!(cmd.argument_hint.as_deref(), Some("[path]"));
        assert_eq!(cmd.mode, Some(AgentMode::Plan));
        assert_eq!(cmd.model.as_deref(), Some("inferway/qwen-x"));
        assert_eq!(cmd.body, "Review $ARGUMENTS carefully.");
        assert!(cmd.warnings.is_empty(), "{:?}", cmd.warnings);
    }

    #[test]
    fn no_frontmatter_and_unterminated_frontmatter_are_body() {
        assert_eq!(parse("Just do it.").body, "Just do it.");
        let cmd = parse("---\ndescription: never closed\nBody line");
        assert!(cmd.description.is_none());
        assert!(cmd.body.contains("Body line"));
    }

    #[test]
    fn unknown_keys_and_bad_mode_warn_not_fail() {
        let cmd = parse("---\nmode: yolo\nsubtask: true\nwhatever: 1\nname: other\n---\nGo.");
        assert_eq!(cmd.mode, None);
        assert_eq!(cmd.name, "review");
        // Round 242: subtask: true applies, no warning.
        assert_eq!(cmd.subtask, Some(true));
        assert_eq!(cmd.warnings.len(), 3, "{:?}", cmd.warnings);
    }

    #[test]
    fn empty_body_is_an_error() {
        assert!(parse_command_markdown(
            "x",
            CommandSource::User,
            None,
            Path::new("x.md"),
            "---\ndescription: d\n---\n  \n"
        )
        .is_err());
    }

    #[test]
    fn shell_injection_is_warned_and_left_literal() {
        let cmd = parse("Status: !`git status` then summarize.");
        assert!(cmd.warnings.iter().any(|w| w.contains("NOT executed")));
        let expanded = expand(&cmd, "");
        assert!(expanded.prompt.contains("!`git status`"));
    }

    #[test]
    fn expand_arguments_positional_and_escape() {
        let cmd = parse("Review $1 vs $2. All: $ARGUMENTS. Cost: $$5. Again ${1}.");
        let expanded = expand(&cmd, "\"src/a b.rs\" src/c.rs extra");
        assert_eq!(
            expanded.prompt,
            "Review src/a b.rs vs src/c.rs. All: \"src/a b.rs\" src/c.rs extra. Cost: $5. Again src/a b.rs."
        );
        assert!(expanded.warnings.is_empty(), "{:?}", expanded.warnings);
    }

    #[test]
    fn expand_missing_positional_warns_and_args_append_without_placeholder() {
        let cmd = parse("Check $3 please.");
        let expanded = expand(&cmd, "only");
        assert_eq!(expanded.prompt, "Check  please.");
        assert!(expanded.warnings.iter().any(|w| w.contains("$3")));

        let cmd = parse("Summarize the diff.");
        assert_eq!(
            expand(&cmd, "since HEAD~1").prompt,
            "Summarize the diff.\n\nArguments: since HEAD~1"
        );
        assert_eq!(expand(&cmd, "").prompt, "Summarize the diff.");
    }

    #[test]
    fn arguments_word_boundary() {
        let cmd = parse("Literal $ARGUMENTSX and $ARGUMENTS.");
        assert_eq!(expand(&cmd, "x").prompt, "Literal $ARGUMENTSX and x.");
    }

    #[test]
    fn invocation_parsing_and_escape() {
        assert_eq!(
            parse_invocation("/review src/main.rs"),
            Some(("review".into(), "src/main.rs".into()))
        );
        assert_eq!(
            parse_invocation("/Git-Tools:Commit-Msg"),
            Some(("git-tools:commit-msg".into(), "".into()))
        );
        assert_eq!(parse_invocation("hello /review"), None);
        assert_eq!(parse_invocation("//review"), None);
        assert_eq!(parse_invocation("/not!valid"), None);
        assert_eq!(parse_invocation("/"), None);
        assert_eq!(
            unescape_slash("//review this").as_deref(),
            Some("/review this")
        );
        assert_eq!(unescape_slash("/review"), None);
    }

    #[test]
    fn split_args_quotes() {
        assert_eq!(
            split_args("a 'b c' \"d e\" f"),
            vec!["a", "b c", "d e", "f"]
        );
        assert_eq!(split_args(""), Vec::<String>::new());
        assert_eq!(split_args("'' x"), vec!["", "x"]);
    }

    #[test]
    fn discovery_precedence_namespaces_and_errors() {
        let root = temp_dir("root");
        let config = temp_dir("config");
        write(
            &root.join(".boc/commands/review.md"),
            "Project review $ARGUMENTS",
        );
        write(&root.join(".boc/commands/git/log.md"), "Summarize git log");
        write(&root.join(".opencode/command/review.md"), "Opencode review");
        write(
            &root.join(".opencode/command/explain.md"),
            "Explain $ARGUMENTS",
        );
        write(&config.join("commands/review.md"), "User review");
        write(
            &config.join("commands/notes.md"),
            "---\ndescription: Notes\n---\nTake notes",
        );
        write(
            &root.join(".boc/plugins/git-tools/commands/commit-msg.md"),
            "Write a commit message",
        );
        write(
            &config.join("plugins/git-tools/commands/commit-msg.md"),
            "User plugin version",
        );
        write(&root.join(".boc/commands/Bad Name.md"), "nope");
        write(
            &root.join(".boc/commands/empty.md"),
            "---\ndescription: x\n---\n",
        );
        write(&root.join(".boc/commands/readme.txt"), "ignored");

        let catalog = discover_commands_with_global(Some(&root), &config, None, None);
        let names: Vec<&str> = catalog.commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "explain",
                "git-tools:commit-msg",
                "git:log",
                "notes",
                "review"
            ]
        );
        // Project wins over .opencode and user for the same name.
        assert_eq!(
            catalog.get("review").unwrap().body,
            "Project review $ARGUMENTS"
        );
        assert_eq!(
            catalog.get("review").unwrap().source,
            CommandSource::Project
        );
        assert_eq!(
            catalog.get("explain").unwrap().source,
            CommandSource::ProjectOpencode
        );
        let plugin = catalog.get("git-tools:commit-msg").unwrap();
        assert_eq!(plugin.source, CommandSource::ProjectPlugin);
        assert_eq!(plugin.plugin.as_deref(), Some("git-tools"));
        assert_eq!(plugin.body, "Write a commit message");
        // Bad name + empty body are reported, not fatal.
        assert_eq!(catalog.errors.len(), 2, "{:?}", catalog.errors);
        assert!(catalog.names_hint().contains("/review"));

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn discovery_missing_dirs_is_empty_not_error() {
        let config = temp_dir("empty");
        let catalog = discover_commands_with_global(None, &config.join("nope"), None, None);
        assert!(catalog.commands.is_empty());
        assert!(catalog.errors.is_empty());
        assert!(catalog.names_hint().contains("no custom commands"));
        let _ = std::fs::remove_dir_all(&config);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_command_is_skipped_with_error() {
        let root = temp_dir("link");
        let outside = temp_dir("outside");
        write(&outside.join("secret.md"), "outside prompt");
        std::fs::create_dir_all(root.join(".boc/commands")).unwrap();
        std::os::unix::fs::symlink(
            outside.join("secret.md"),
            root.join(".boc/commands/secret.md"),
        )
        .unwrap();
        let catalog = discover_commands_with_global(Some(&root), &root.join("cfg"), None, None);
        assert!(catalog.commands.is_empty());
        assert_eq!(catalog.errors.len(), 1);
        assert!(catalog.errors[0].message.contains("symlink"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }
    #[test]
    fn json_command_parses_strict_with_agent_and_subtask() {
        // Round 231: template/description/agent/model
        // apply (plan -> mode); round 242 custom agent
        // and subtask apply too; unknown keys warn by
        // name, values never echoed.
        let cmd = parse_command_json(
            "test",
            CommandSource::ProjectConfig,
            Path::new("opencode.jsonc"),
            &serde_json::json!({
                "template": "Run tests for $ARGUMENTS",
                "description": "Run tests",
                "agent": "plan",
                "model": "anthropic/claude-haiku-5-5",
                "subtask": false,
                "bogus": "secret-value"
            }),
        )
        .unwrap();
        assert_eq!(cmd.body, "Run tests for $ARGUMENTS");
        assert_eq!(cmd.mode, Some(AgentMode::Plan));
        assert_eq!(cmd.agent, None);
        assert_eq!(cmd.subtask, Some(false));
        assert_eq!(cmd.model.as_deref(), Some("anthropic/claude-haiku-5-5"));
        assert_eq!(cmd.warnings.len(), 1, "{:?}", cmd.warnings);
        assert!(!cmd.warnings[0].contains("secret-value"));

        let cmd = parse_command_json(
            "review",
            CommandSource::User,
            Path::new("config.json"),
            &serde_json::json!({
                "template": "Review $1",
                "agent": "Reviewer",
                "subagent": true,
                "subtask": false
            }),
        )
        .unwrap();
        // subagent wins over subtask (both given).
        assert_eq!(cmd.agent.as_deref(), Some("reviewer"));
        assert_eq!(cmd.subtask, Some(true));
        assert_eq!(cmd.mode, None);
        assert!(cmd.warnings.is_empty(), "{:?}", cmd.warnings);

        // Missing/wrong-typed/empty template refuses;
        // wrong-typed fields warn and are ignored.
        for value in [
            serde_json::json!({"description": "x"}),
            serde_json::json!({"template": 3}),
            serde_json::json!({"template": "  "}),
            serde_json::json!("nope"),
        ] {
            assert!(
                parse_command_json("x", CommandSource::User, Path::new("config.json"), &value)
                    .is_err()
            );
        }
        let cmd = parse_command_json(
            "x",
            CommandSource::User,
            Path::new("config.json"),
            &serde_json::json!({"template": "Go", "agent": 3, "model": "a b", "subtask": "yes"}),
        )
        .unwrap();
        assert_eq!(cmd.mode, None);
        assert_eq!(cmd.model, None);
        assert_eq!(cmd.warnings.len(), 3, "{:?}", cmd.warnings);
    }

    #[test]
    fn command_variant_v2_wins_over_v1_separate() {
        // Round 297: V2 `model#variant` and the V1
        // separate `variant:` both parse (Markdown +
        // JSON, either order); the V2 form wins, the
        // split model never carries the suffix, junk
        // warns by key only (never echoed), and the
        // expanded command carries the variant.
        for text in [
            "---\nmodel: anthropic/claude-x#high\nvariant: low\n---\nGo $ARGUMENTS",
            "---\nvariant: low\nmodel: anthropic/claude-x#high\n---\nGo $ARGUMENTS",
        ] {
            let cmd = parse(text);
            assert_eq!(cmd.model.as_deref(), Some("anthropic/claude-x"));
            assert_eq!(cmd.variant.as_deref(), Some("high"));
            assert!(
                cmd.warnings
                    .iter()
                    .any(|w| w == "both variant and model#variant given; model#variant wins"),
                "{:?}",
                cmd.warnings
            );
            assert_eq!(expand(&cmd, "x").variant.as_deref(), Some("high"));
        }
        // Separate variant alone (no model) and the
        // app's preset::model spelling both work.
        let cmd = parse("---\nvariant: MAX\n---\nGo");
        assert_eq!(cmd.model, None);
        assert_eq!(cmd.variant.as_deref(), Some("max"));
        let cmd = parse("---\nmodel: inferway::qwen-x#low\n---\nGo");
        assert_eq!(cmd.model.as_deref(), Some("inferway::qwen-x"));
        assert_eq!(cmd.variant.as_deref(), Some("low"));
        // Junk variant: ignored, named by key, the
        // value never echoed.
        let cmd = parse("---\nvariant: SECRET JUNK!\n---\nGo");
        assert_eq!(cmd.variant, None);
        assert!(cmd
            .warnings
            .iter()
            .any(|w| w.contains("ignored variant value")));
        assert!(!cmd.warnings.join(" ").contains("SECRET"));
        // An unusable #suffix stays in the model
        // string (agent behaviour), no variant invented.
        let cmd = parse("---\nmodel: anthropic/claude-x#not a variant\n---\nGo");
        assert_eq!(cmd.variant, None);

        // JSON: same precedence; wrong-typed variant
        // warns by field name only.
        let cmd = parse_command_json(
            "review",
            CommandSource::ProjectConfig,
            Path::new("opencode.jsonc"),
            &serde_json::json!({
                "template": "Review $ARGUMENTS",
                "model": "anthropic/claude-x#high",
                "variant": "low"
            }),
        )
        .unwrap();
        assert_eq!(cmd.model.as_deref(), Some("anthropic/claude-x"));
        assert_eq!(cmd.variant.as_deref(), Some("high"));
        // Round 341: expanded selector object —
        // model + variant apply, the object
        // variant winning over a separate field.
        let cmd = parse_command_json(
            "review",
            CommandSource::User,
            Path::new("config.json"),
            &serde_json::json!({
                "template": "Review $ARGUMENTS",
                "model": {"providerID": "openrouter", "model": "anthropic/claude-x", "variant": "high"},
                "variant": "low"
            }),
        )
        .unwrap();
        assert_eq!(cmd.model.as_deref(), Some("openrouter/anthropic/claude-x"));
        assert_eq!(cmd.variant.as_deref(), Some("high"));
        assert_eq!(expand(&cmd, "x").variant.as_deref(), Some("high"));

        let cmd = parse_command_json(
            "review",
            CommandSource::User,
            Path::new("config.json"),
            &serde_json::json!({"template": "Go", "variant": 42}),
        )
        .unwrap();
        assert_eq!(cmd.variant, None);
        assert!(cmd
            .warnings
            .iter()
            .any(|w| w == "ignored variant value (expected a string)"));
        assert!(!cmd.warnings.join(" ").contains("42"));
    }

    #[test]
    fn json_command_template_file_confined_and_env_literal() {
        let root = temp_dir("jsonfile");
        write(&root.join("prompts/review.md"), "Review $ARGUMENTS");
        let cmd = parse_command_json(
            "review",
            CommandSource::ProjectConfig,
            &root.join("opencode.json"),
            &serde_json::json!({"template": "{file:prompts/review.md}"}),
        )
        .unwrap();
        assert_eq!(cmd.body, "Review $ARGUMENTS");
        // Escape outside the config tree refuses.
        assert!(parse_command_json(
            "review",
            CommandSource::ProjectConfig,
            &root.join("opencode.json"),
            &serde_json::json!({"template": "{file:../outside.md}"}),
        )
        .is_err());
        // {env:...} stays literal with a warning.
        let cmd = parse_command_json(
            "x",
            CommandSource::User,
            &root.join("config.json"),
            &serde_json::json!({"template": "Key is {env:SECRET} ok"}),
        )
        .unwrap();
        assert!(cmd.body.contains("{env:SECRET}"));
        assert!(cmd.warnings.iter().any(|w| w.contains("not substituted")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn json_and_global_discovery_precedence() {
        // Round 231 layers: project Markdown beats
        // project JSON; round 296 a valid native
        // V2 "commands" entry beats "command";
        // user config.json, OPENCODE_CONFIG and the
        // global dir (Markdown + JSON) all load;
        // broken JSON is one error, not a partial.
        let root = temp_dir("jsonroot");
        let config = temp_dir("jsonconfig");
        let global = temp_dir("jsonglobal");
        let custom = temp_dir("jsoncustom").join("custom.jsonc");
        write(&root.join(".boc/commands/review.md"), "Markdown review");
        write(
            &root.join("opencode.jsonc"),
            r#"{ // comment
              "command": {
                "review": {"template": "JSON review"},
                "test": {"template": "Older test"},
              },
              "commands": {
                "test": {"template": "Run $ARGUMENTS", "agent": "build"},
                "lint": {"template": "Lint it"},
                "bad name": {"template": "nope"},
                "broken": {"description": "no template"}
              }
            }"#,
        );
        write(
            &config.join("config.json"),
            r#"{"command": {"mine": {"template": "User JSON"}}}"#,
        );
        write(
            &custom,
            r#"{"commands": {"custom": {"template": "Custom file"}}}"#,
        );
        write(&global.join("commands/global.md"), "Global markdown");
        write(
            &global.join("opencode.json"),
            r#"{"command": {"gjson": {"template": "Global JSON"},
                             "mine": {"template": "Global mine"}}}"#,
        );

        let catalog =
            discover_commands_with_global(Some(&root), &config, Some(&global), Some(&custom));
        let names: Vec<&str> = catalog.commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["custom", "gjson", "global", "lint", "mine", "review", "test"]
        );
        assert_eq!(catalog.get("review").unwrap().body, "Markdown review");
        let test = catalog.get("test").unwrap();
        assert_eq!(test.body, "Run $ARGUMENTS");
        assert_eq!(test.mode, Some(AgentMode::Build));
        assert_eq!(test.source, CommandSource::ProjectConfig);
        assert!(test
            .warnings
            .iter()
            .any(|w| w.contains("\"commands\" entry wins")));
        assert_eq!(
            catalog.get("lint").unwrap().source,
            CommandSource::ProjectConfig
        );
        assert_eq!(catalog.get("mine").unwrap().body, "User JSON");
        assert_eq!(catalog.get("mine").unwrap().source, CommandSource::User);
        assert_eq!(
            catalog.get("custom").unwrap().source,
            CommandSource::GlobalOpencode
        );
        assert_eq!(
            catalog.get("global").unwrap().source,
            CommandSource::GlobalOpencode
        );
        assert_eq!(catalog.get("gjson").unwrap().body, "Global JSON");
        // Bad name + missing template reported, not fatal.
        assert_eq!(catalog.errors.len(), 2, "{:?}", catalog.errors);

        // Broken project JSON: one error, Markdown
        // commands still load.
        write(&root.join("opencode.jsonc"), "{not json");
        let catalog =
            discover_commands_with_global(Some(&root), &config, Some(&global), Some(&custom));
        assert!(catalog.get("review").is_some());
        assert!(catalog.get("test").is_none());
        assert!(catalog
            .errors
            .iter()
            .any(|e| e.message.contains("invalid JSON")));

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
        let _ = std::fs::remove_dir_all(&global);
        let _ = std::fs::remove_dir_all(custom.parent().unwrap());
    }

    #[test]
    fn markdown_custom_agent_and_subtask_false() {
        // Round 242: `agent: <custom>` and
        // `subtask:` apply with no warning; `subagent`
        // wins over `subtask` in either frontmatter
        // order.
        let cmd = parse("---\nagent: reviewer\nsubtask: false\n---\nReview $ARGUMENTS");
        assert_eq!(cmd.agent.as_deref(), Some("reviewer"));
        assert_eq!(cmd.subtask, Some(false));
        assert_eq!(cmd.mode, None);
        assert!(cmd.warnings.is_empty(), "{:?}", cmd.warnings);
        let expanded = expand(&cmd, "x.rs");
        assert_eq!(expanded.agent.as_deref(), Some("reviewer"));
        assert_eq!(expanded.subtask, Some(false));
        for text in [
            "---\nsubtask: true\nsubagent: false\n---\nGo",
            "---\nsubagent: false\nsubtask: true\n---\nGo",
        ] {
            assert_eq!(parse(text).subtask, Some(false), "{text}");
        }
        assert_eq!(parse("---\nsubtask: yes\n---\nGo").subtask, None);
        // Round 300: a nested agent ID applies as
        // written (case-normalized); an unusable one
        // warns by key only, value never echoed.
        let cmd = parse("---\nagent: Team/Reviewer\n---\nReview");
        assert_eq!(cmd.agent.as_deref(), Some("team/reviewer"));
        assert!(cmd.warnings.is_empty(), "{:?}", cmd.warnings);
        let cmd = parse("---\nagent: sekrit//name\n---\nReview");
        assert_eq!(cmd.agent, None);
        assert!(cmd.warnings.join(" ").contains("ignored mode/agent value"));
        assert!(!cmd.warnings.join(" ").contains("sekrit"));
    }

    #[test]
    fn v2_commands_map_wins_and_invalid_falls_back() {
        // Round 296: a valid native V2 "commands"
        // entry wins over "command" regardless of
        // key order; an invalid V2 entry overrides
        // nothing and the v1 entry applies, warned
        // by map name (template never echoed).
        let root = temp_dir("v2maps");
        let config = temp_dir("v2maps-config");
        write(
            &root.join("opencode.json"),
            r#"{
              "command": {
                "both": {"template": "V1 both"},
                "fallback": {"template": "V1 fallback"}
              },
              "commands": {
                "both": {"template": "V2 both"},
                "fallback": {"description": "secret template text"}
              }
            }"#,
        );
        let catalog = discover_commands_with_global(Some(&root), &config, None, None);
        let both = catalog.get("both").unwrap();
        assert_eq!(both.body, "V2 both");
        assert!(both
            .warnings
            .iter()
            .any(|w| w.contains("\"commands\" entry wins")));
        let fallback = catalog.get("fallback").unwrap();
        assert_eq!(fallback.body, "V1 fallback");
        assert!(fallback
            .warnings
            .iter()
            .any(|w| w.contains("\"command\" entry wins")));
        assert!(!fallback.warnings.join(" ").contains("secret template"));
        assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn ancestor_commands_load_nearest_wins() {
        // Round 301: repo-root commands (Markdown,
        // JSON, plugins) load from a package subdir;
        // nearest wins; above `.git` never inherits.
        let base = temp_dir("ancestor");
        let repo = base.join("repo");
        let pkg = repo.join("packages").join("web");
        let config = temp_dir("ancestor-cfg");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&pkg).unwrap();
        write(
            &repo.join(".opencode/commands/repo-check.md"),
            "---\ndescription: Repo check\n---\nCheck $ARGUMENTS.\n",
        );
        write(&repo.join(".opencode/commands/shared.md"), "Repo shared.\n");
        write(
            &pkg.join(".opencode/commands/shared.md"),
            "Package shared.\n",
        );
        write(
            &repo.join("opencode.json"),
            r#"{"commands":{"repo-json":{"template":"JSON $ARGUMENTS"}}}"#,
        );
        write(
            &repo.join(".boc/plugins/tools/commands/plug.md"),
            "Plugin command.\n",
        );
        write(&base.join(".opencode/commands/above.md"), "Above.\n");
        let catalog = discover_commands_with_global(Some(&pkg), &config, None, None);
        let names: Vec<&str> = catalog.commands.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"repo-check"), "{names:?}");
        assert!(names.contains(&"repo-json"), "{names:?}");
        assert!(
            names.iter().any(|n| n.ends_with(":plug") || *n == "plug"),
            "{names:?}"
        );
        assert!(!names.contains(&"above"), "{names:?}");
        let shared = catalog
            .commands
            .iter()
            .find(|c| c.name == "shared")
            .unwrap();
        assert!(shared.body.contains("Package shared"), "{}", shared.body);
        std::fs::remove_dir_all(&base).ok();
        std::fs::remove_dir_all(&config).ok();
    }
}
