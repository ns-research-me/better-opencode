//! Custom tools (round 371, parity row 18): code-defined tools
//! the model can call beside the built-ins, in the spirit of
//! OpenCode's `.opencode/tools/` definitions (public docs read
//! as page text 2026-12-19: TypeScript/JavaScript files using a
//! `tool()` helper, filename = tool name, Zod argument schemas,
//! `execute(args, context)` returning text, project dir
//! `.opencode/tools/` or global `~/.config/opencode/tools/`,
//! custom name colliding with a built-in takes precedence).
//!
//! **Deviation, stated plainly:** this app has no JavaScript
//! runtime and will not grow an in-process evaluator for
//! checkout code. A `.ts`/`.js` definition is *recognised and
//! named as unsupported* — never executed, never silently
//! ignored. The supported definition is a declarative JSON
//! manifest (`<name>.json`, filename = tool name) naming an
//! executable/script argv in any language:
//!
//! ```json
//! {
//!   "description": "Add two numbers",
//!   "command": ["python3", ".opencode/tools/add.py"],
//!   "args": {
//!     "a": { "type": "number", "description": "First number", "required": true },
//!     "b": { "type": "number", "required": true }
//!   },
//!   "timeout_ms": 10000,
//!   "env": ["MY_TOOL_HOME"]
//! }
//! ```
//!
//! Execution contract (the safety story):
//!
//! - **No shell, no interpolation.** `command` is a fixed argv
//!   from the manifest. Model arguments are validated against
//!   the declared schema, then delivered as one JSON object on
//!   stdin: `{"args": {...}, "context": {"tool": name,
//!   "directory": project_root, "source": label,
//!   "sessionID": …, "messageID": …, "callID": …,
//!   "agent": …, "abort": {...}}}` (round 382). An argument
//!   value can never become argv, a shell word, or a flag.
//!   Placeholder-shaped argv elements (`{{…}}`, `${…}`) are
//!   refused at load so nobody builds templating on top.
//! - **Trust.** Definitions under the user's own config dir
//!   (`<config_dir>/tools/`) and the global OpenCode dir
//!   (`~/.config/opencode/tools/`, plus the singular `tool/`
//!   spelling) are trusted — the user wrote them outside any
//!   checkout. Project definitions (`.boc/tools/`,
//!   `.opencode/tools/`, `.opencode/tool/`) are **disabled by
//!   default** and listed with the reason, exactly like
//!   project hooks: a cloned repo must not get code execution
//!   because it was opened. They run only after the explicit
//!   opt-in (`enable_project_tools` in config.json, Settings →
//!   Project context, `boc chat --enable-project-tools`, or
//!   `BOC_ENABLE_PROJECT_TOOLS=1`). Trusted definitions win a
//!   name collision over project ones, so a checkout cannot
//!   shadow the user's own tool.
//! - **No built-in shadowing.** Unlike OpenCode, a custom tool
//!   named like a built-in (`bash`, `read`, …) or in the
//!   `mcp__` namespace is refused by name. Replacing `bash`
//!   with checkout code is precisely the trust change this
//!   round refuses to make silently.
//! - **Permission gate.** A custom tool is never read-only
//!   (its `read_only` claim, if any, is not a manifest field —
//!   unknown keys refuse), so plan mode never offers it and
//!   read-only subagents never receive it. The gate's
//!   no-match fallback is `ask`, so the first call asks;
//!   persisted rules, agent/config `permission` overlays,
//!   `policies` hard-denies and config/agent `tools` disables
//!   all apply by name like any other tool.
//! - **Sandboxed process.** cwd is the project root (or a
//!   manifest `cwd` confined inside it, canonical check);
//!   the environment is scrubbed (`env_clear`) to a minimal
//!   base (PATH and platform temp/system names) plus the
//!   variable *names* the manifest explicitly declares in
//!   `env` — no secret is inherited by default, and a project
//!   tool may not declare a secret-shaped name
//!   (`*KEY*`/`*TOKEN*`/`*SECRET*`/`*PASSWORD*`/`*CREDENTIAL*`)
//!   at all. A relative `command[0]` is confined to the
//!   project root (project tools) or the config/global dir
//!   (trusted tools), symlinks refused; an absolute program
//!   path is trusted-only. Timeout (default 30 s, max 120 s)
//!   and stdout/stderr caps kill the child; oversize output
//!   is an error, not a truncation the model mistakes for the
//!   whole result. `kill_on_drop` reaps the direct child; a
//!   tool that daemonises grandchildren can outlive the
//!   timeout — stated, not hidden.
//! - **Strict results.** Exit 0 + UTF-8 stdout is the result
//!   (stderr, when present, rides along labelled and capped).
//!   Non-zero exit, timeout, oversize or non-UTF-8 output is
//!   a tool error carrying the capped stderr, never a guessed
//!   success.
//!
//! `boc tools list|show|check` inspects without executing:
//! `check` validates the manifest, schema, command resolution
//! and cwd, and spawns nothing.
//!
//! Round 381: multi-tool manifest files, mirroring OpenCode's
//! multiple named exports from one file (tool name =
//! `<filename>_<export>`). A manifest whose only top-level key
//! is `tools` maps export names to ordinary single-tool
//! definitions: `math.json` with `{"tools": {"add": {...},
//! "multiply": {...}}}` defines `math_add` and
//! `math_multiply`, each with its own description, argv,
//! schema, caps, env names and cwd, and each gated, disabled
//! or policy-denied by its full name like any custom tool.
//! The stdin context (and `BOC_CUSTOM_TOOL_EXPORT`) names the
//! export so one script can dispatch. Strictness is
//! all-or-nothing per file: `tools` mixed with single-tool
//! keys, an empty/oversize map, an invalid export name, a
//! composed name that is reserved/`mcp__`/too long, or one
//! invalid entry refuses the whole file and registers none of
//! it — a checkout cannot smuggle one valid tool beside a
//! broken or shadowing sibling. Name collisions with an
//! earlier (trusted-first) definition still skip only the
//! colliding tool, named, exactly as single-tool files do.
//!
//! Round 382: invocation context, mirroring OpenCode's
//! `context.sessionID` / `messageID` / `agent` / `abort`
//! (plus `callID` and the existing tool/directory/source/
//! export). The stdin context always carries the keys;
//! a value is `null` when this app honestly does not
//! know it (an ephemeral `--no-save` turn has no stored
//! session ID, a direct call has no message/call ID),
//! and a malformed or oversize identifier from a
//! provider/caller is dropped to `null`, never echoed.
//! Safe values also ride the environment
//! (`BOC_CUSTOM_TOOL_SESSION_ID` / `_MESSAGE_ID` /
//! `_CALL_ID` / `_AGENT`). A subprocess cannot receive
//! an `AbortSignal`, so `context.abort` states the
//! mechanism plainly — `{supported, mode:
//! "host-kills-process", timeout_ms}` — and the host
//! enforces it: the turn's stop switch kills the
//! child (the runner reaps it when it observes the
//! switch first; a pre-cancelled call spawns
//! nothing), exactly as the timeout does. Surfaces
//! that cancel by killing the chat child process
//! (TUI/serve/ACP) can leave a running tool process
//! behind — the grandchild limit below. No
//! cooperative-cleanup signal is promised.
//! Identifiers only: no prompt,
//! arguments beyond the validated `args`, or secrets
//! are added, and trust/permission gating is unchanged
//! — project code still needs the opt-in and a gate
//! decision before it sees any of this.
//!
//! Round 389: a distinct `context.worktree`, mirroring
//! OpenCode's `context.directory` / `context.worktree`
//! pair. `directory` stays the session's project root;
//! `worktree` is the root of the git worktree containing
//! it (equal at a checkout root, an ancestor when the
//! session is bound to a subdirectory, the linked
//! checkout itself — never the main checkout — for a
//! linked worktree or submodule), or `null` when the
//! directory is not in a worktree this app can honestly
//! name. Derivation is a pure filesystem walk for the
//! nearest valid `.git` marker (directory with `HEAD`,
//! or a bounded `gitdir:` file whose target has `HEAD`):
//! git is never spawned, so no repo config, hook, filter
//! or fsmonitor can run to answer a context question,
//! and `GIT_DIR`/`GIT_WORK_TREE` are not consulted. A
//! malformed marker stops the walk at `null` rather
//! than claiming a parent repo, a directory inside a
//! `.git` directory and a bare repo report `null`, and
//! the safe value also rides
//! `BOC_CUSTOM_TOOL_WORKTREE`. Trust is unchanged: the
//! tool already receives `directory` and runs only
//! after the opt-in/gate; naming its containing
//! checkout grants no access.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{anyhow, Context};
use async_trait::async_trait;
use serde::Serialize;
use serde_json::{json, Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::tools::{Tool, ToolContext, ToolInvocationContext, ToolRegistry};

/// Env var overriding the persisted project-tools opt-in.
pub const ENABLE_PROJECT_TOOLS_ENV: &str = "BOC_ENABLE_PROJECT_TOOLS";
/// Largest manifest accepted, bytes.
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
/// Most custom tools loaded from all sources combined.
pub const MAX_CUSTOM_TOOLS: usize = 64;
/// Most tools one multi-tool manifest file may define
/// (round 381).
pub const MAX_TOOLS_PER_MANIFEST: usize = 16;
/// Most entries scanned in one tools directory.
pub const MAX_TOOL_DIR_ENTRIES: usize = 256;
/// Default per-call timeout, milliseconds.
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
/// Hard cap on a manifest's timeout, milliseconds.
pub const MAX_TIMEOUT_MS: u64 = 120_000;
/// Smallest timeout a manifest may declare, milliseconds.
pub const MIN_TIMEOUT_MS: u64 = 100;
/// Default stdout cap, bytes (the registry's `tool_output`
/// limits still apply on top).
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 32 * 1024;
/// Hard cap on a manifest's output cap, bytes.
pub const MAX_MAX_OUTPUT_BYTES: usize = 256 * 1024;
/// Cap on the validated arguments object, serialized bytes.
pub const MAX_ARGS_BYTES: usize = 64 * 1024;
/// Stderr kept in an error/result note, bytes.
const MAX_STDERR_BYTES: usize = 4 * 1024;

/// Names a custom tool may never take: every built-in (both
/// spellings where two exist), the gate-only `doom_loop`, and
/// the subagent/skill/memory/question tools. OpenCode lets a
/// custom tool replace a built-in; here that is refused (see
/// module docs).
pub const RESERVED_TOOL_NAMES: &[&str] = &[
    "read",
    "read_file",
    "write",
    "write_file",
    "edit",
    "edit_file",
    "apply_patch",
    "search",
    "glob",
    "grep",
    "git_status",
    "git_diff",
    "bash",
    "lsp",
    "lsp_diagnostics",
    "web_fetch",
    "web_search",
    "todo_write",
    "todo_read",
    "task",
    "question",
    "load_skill",
    "remember",
    "memory_search",
    "doom_loop",
];

/// Where a definition was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CustomToolSource {
    /// `<config_dir>/tools/` — the user's own, trusted.
    User,
    /// `~/.config/opencode/tools/` (or `tool/`) — trusted.
    Global,
    /// `<root>/.boc/tools/` — project, opt-in only.
    Project,
    /// `<root>/.opencode/tools/` (or `tool/`) — project.
    ProjectOpencode,
}

impl CustomToolSource {
    pub fn label(self) -> &'static str {
        match self {
            CustomToolSource::User => "user",
            CustomToolSource::Global => "global (opencode)",
            CustomToolSource::Project => "project",
            CustomToolSource::ProjectOpencode => "project (opencode)",
        }
    }
    /// Trusted = authored outside any checkout.
    pub fn trusted(self) -> bool {
        matches!(self, CustomToolSource::User | CustomToolSource::Global)
    }
}

/// One argument's declared schema (the Zod subset a manifest
/// may state; everything else refuses at load).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArgSpec {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none", rename = "enum")]
    pub enum_values: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximum: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_length: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Box<ArgSpec>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub properties: Option<BTreeMap<String, ArgSpec>>,
}

impl ArgSpec {
    fn schema_json(&self) -> Value {
        let mut obj = Map::new();
        obj.insert("type".into(), json!(self.kind));
        if let Some(d) = &self.description {
            obj.insert("description".into(), json!(d));
        }
        if let Some(values) = &self.enum_values {
            obj.insert("enum".into(), json!(values));
        }
        if let Some(v) = self.minimum {
            obj.insert("minimum".into(), json!(v));
        }
        if let Some(v) = self.maximum {
            obj.insert("maximum".into(), json!(v));
        }
        if let Some(v) = self.min_length {
            obj.insert("minLength".into(), json!(v));
        }
        if let Some(v) = self.max_length {
            obj.insert("maxLength".into(), json!(v));
        }
        if let Some(p) = &self.pattern {
            obj.insert("pattern".into(), json!(p));
        }
        if let Some(items) = &self.items {
            obj.insert("items".into(), items.schema_json());
        }
        if let Some(props) = &self.properties {
            let mut map = Map::new();
            let mut required = Vec::new();
            for (name, spec) in props {
                map.insert(name.clone(), spec.schema_json());
                if spec.required {
                    required.push(json!(name));
                }
            }
            obj.insert("properties".into(), Value::Object(map));
            if !required.is_empty() {
                obj.insert("required".into(), Value::Array(required));
            }
            obj.insert("additionalProperties".into(), json!(false));
        }
        Value::Object(obj)
    }

    /// Validate one value against this spec. `path` names the
    /// argument in errors; values are never echoed.
    fn validate(&self, path: &str, value: &Value) -> Result<(), String> {
        if let Some(values) = &self.enum_values {
            if !values.iter().any(|v| v == value) {
                return Err(format!(
                    "argument '{path}' is not one of its declared enum values"
                ));
            }
        }
        match self.kind.as_str() {
            "string" => {
                let s = value
                    .as_str()
                    .ok_or_else(|| format!("argument '{path}' must be a string"))?;
                let chars = s.chars().count();
                if let Some(min) = self.min_length {
                    if chars < min {
                        return Err(format!(
                            "argument '{path}' is shorter than min_length {min}"
                        ));
                    }
                }
                if let Some(max) = self.max_length {
                    if chars > max {
                        return Err(format!("argument '{path}' is longer than max_length {max}"));
                    }
                }
                if let Some(pattern) = &self.pattern {
                    let re = regex::Regex::new(pattern)
                        .map_err(|_| format!("argument '{path}' declares an invalid pattern"))?;
                    if !re.is_match(s) {
                        return Err(format!(
                            "argument '{path}' does not match its declared pattern"
                        ));
                    }
                }
            }
            "number" | "integer" => {
                let n = value
                    .as_f64()
                    .ok_or_else(|| format!("argument '{path}' must be a {}", self.kind))?;
                if !n.is_finite() {
                    return Err(format!("argument '{path}' must be finite"));
                }
                if self.kind == "integer" && value.as_i64().is_none() && value.as_u64().is_none() {
                    return Err(format!("argument '{path}' must be an integer"));
                }
                if let Some(min) = self.minimum {
                    if n < min {
                        return Err(format!("argument '{path}' is below its minimum {min}"));
                    }
                }
                if let Some(max) = self.maximum {
                    if n > max {
                        return Err(format!("argument '{path}' is above its maximum {max}"));
                    }
                }
            }
            "boolean" => {
                if !value.is_boolean() {
                    return Err(format!("argument '{path}' must be a boolean"));
                }
            }
            "array" => {
                let items = value
                    .as_array()
                    .ok_or_else(|| format!("argument '{path}' must be an array"))?;
                if items.len() > 1024 {
                    return Err(format!("argument '{path}' has more than 1024 items"));
                }
                if let Some(spec) = &self.items {
                    for (i, item) in items.iter().enumerate() {
                        spec.validate(&format!("{path}[{i}]"), item)?;
                    }
                }
            }
            "object" => {
                let obj = value
                    .as_object()
                    .ok_or_else(|| format!("argument '{path}' must be an object"))?;
                if let Some(props) = &self.properties {
                    for key in obj.keys() {
                        if !props.contains_key(key) {
                            return Err(format!(
                                "argument '{path}' has unknown property '{key}' (additional properties are refused)"
                            ));
                        }
                    }
                    for (name, spec) in props {
                        match obj.get(name) {
                            Some(v) => spec.validate(&format!("{path}.{name}"), v)?,
                            None if spec.required && spec.default.is_none() => {
                                return Err(format!("argument '{path}.{name}' is required"));
                            }
                            None => {}
                        }
                    }
                } else if obj.len() > 64 {
                    return Err(format!("argument '{path}' has more than 64 properties"));
                }
            }
            _ => return Err(format!("argument '{path}' declares an unsupported type")),
        }
        Ok(())
    }
}

/// One loaded custom tool definition.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CustomTool {
    pub name: String,
    /// Round 381: for a tool from a multi-tool manifest, the
    /// export name inside the file (`math.json` + `add` =
    /// `math_add`); `None` for a single-tool manifest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub export: Option<String>,
    pub description: String,
    /// Fixed argv from the manifest (never interpolated).
    pub command: Vec<String>,
    pub args: BTreeMap<String, ArgSpec>,
    pub timeout_ms: u64,
    pub max_output_bytes: usize,
    /// Environment variable *names* inherited on top of the
    /// scrubbed base. Values are never stored or shown.
    pub env: Vec<String>,
    /// Manifest cwd, relative to the project root.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    pub source: CustomToolSource,
    pub source_path: String,
    /// False only for project tools before the opt-in.
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_reason: Option<String>,
    pub warnings: Vec<String>,
    /// Directory a relative `command[0]` resolves against and
    /// must stay inside (project root / config / global dir).
    #[serde(skip)]
    base_dir: PathBuf,
}

impl CustomTool {
    /// JSON Schema for the arguments object (model-facing).
    pub fn parameters_schema(&self) -> Value {
        let mut props = Map::new();
        let mut required = Vec::new();
        for (name, spec) in &self.args {
            props.insert(name.clone(), spec.schema_json());
            if spec.required && spec.default.is_none() {
                required.push(json!(name));
            }
        }
        let mut obj = Map::new();
        obj.insert("type".into(), json!("object"));
        obj.insert("properties".into(), Value::Object(props));
        if !required.is_empty() {
            obj.insert("required".into(), Value::Array(required));
        }
        obj.insert("additionalProperties".into(), json!(false));
        Value::Object(obj)
    }

    /// Validate model arguments and apply declared defaults.
    /// Unknown/missing/mistyped arguments refuse by name,
    /// values never echoed.
    pub fn validate_args(&self, args: &Value) -> Result<Value, String> {
        let obj = args
            .as_object()
            .ok_or_else(|| format!("tool '{}' arguments must be an object", self.name))?;
        for key in obj.keys() {
            if !self.args.contains_key(key) {
                return Err(format!(
                    "tool '{}': unknown argument '{key}' (declared: {})",
                    self.name,
                    if self.args.is_empty() {
                        "none".to_string()
                    } else {
                        self.args.keys().cloned().collect::<Vec<_>>().join(", ")
                    }
                ));
            }
        }
        let mut out = Map::new();
        for (name, spec) in &self.args {
            match obj.get(name) {
                Some(value) => {
                    spec.validate(name, value)?;
                    out.insert(name.clone(), value.clone());
                }
                None => match &spec.default {
                    Some(default) => {
                        out.insert(name.clone(), default.clone());
                    }
                    None if spec.required => {
                        return Err(format!(
                            "tool '{}': argument '{name}' is required",
                            self.name
                        ));
                    }
                    None => {}
                },
            }
        }
        let value = Value::Object(out);
        if value.to_string().len() > MAX_ARGS_BYTES {
            return Err(format!(
                "tool '{}': arguments exceed {MAX_ARGS_BYTES} bytes",
                self.name
            ));
        }
        Ok(value)
    }

    /// Resolve `command[0]` to the program that would run,
    /// applying the confinement rules. Spawns nothing.
    fn resolve_program(&self) -> Result<PathBuf, String> {
        let program = &self.command[0];
        if program.contains('/') || program.contains('\\') {
            let path = Path::new(program);
            if path.is_absolute() {
                if !self.source.trusted() {
                    return Err(format!(
                        "project tool '{}' names an absolute program path; use a path inside the project or a bare interpreter name",
                        self.name
                    ));
                }
                return check_program_file(path, &self.name);
            }
            // Relative: resolve against the base dir, refuse
            // symlink escape outside it.
            let joined = self.base_dir.join(path);
            let meta = std::fs::symlink_metadata(&joined)
                .map_err(|_| format!("tool '{}': program '{program}' does not exist", self.name))?;
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "tool '{}': program '{program}' is a symlink; symlinked programs are refused",
                    self.name
                ));
            }
            let canon = joined.canonicalize().map_err(|_| {
                format!(
                    "tool '{}': program '{program}' cannot be resolved",
                    self.name
                )
            })?;
            let base = self
                .base_dir
                .canonicalize()
                .unwrap_or_else(|_| self.base_dir.clone());
            if !canon.starts_with(&base) {
                return Err(format!(
                    "tool '{}': program '{program}' resolves outside {}",
                    self.name,
                    if self.source.trusted() {
                        "its config directory"
                    } else {
                        "the project root"
                    }
                ));
            }
            check_program_file(&canon, &self.name)
        } else {
            // Bare name: PATH lookup, no directory part, so a
            // manifest cannot smuggle a relative path past the
            // confinement above.
            if !program
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
                || program.starts_with('.')
            {
                return Err(format!(
                    "tool '{}': invalid program name '{program}'",
                    self.name
                ));
            }
            find_on_path(program).ok_or_else(|| {
                format!(
                    "tool '{}': program '{program}' not found on PATH",
                    self.name
                )
            })
        }
    }

    fn resolve_cwd(&self, project_root: &Path) -> Result<PathBuf, String> {
        let root = project_root
            .canonicalize()
            .unwrap_or_else(|_| project_root.to_path_buf());
        match &self.cwd {
            None => Ok(root),
            Some(rel) => {
                let joined = root.join(rel);
                let canon = joined.canonicalize().map_err(|_| {
                    format!(
                        "tool '{}': cwd '{rel}' does not exist in the project",
                        self.name
                    )
                })?;
                if !canon.starts_with(&root) || !canon.is_dir() {
                    return Err(format!(
                        "tool '{}': cwd '{rel}' escapes the project root",
                        self.name
                    ));
                }
                Ok(canon)
            }
        }
    }

    /// Everything `boc tools check` verifies, spawning
    /// nothing: program resolution + cwd confinement (the
    /// manifest and schema were validated at load).
    pub fn check(&self, project_root: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        if let Err(e) = self.resolve_program() {
            problems.push(e);
        }
        if let Err(e) = self.resolve_cwd(project_root) {
            problems.push(e);
        }
        problems
    }
}

fn check_program_file(path: &Path, tool: &str) -> Result<PathBuf, String> {
    let meta = std::fs::metadata(path)
        .map_err(|_| format!("tool '{tool}': program '{}' does not exist", path.display()))?;
    if !meta.is_file() {
        return Err(format!(
            "tool '{tool}': program '{}' is not a file",
            path.display()
        ));
    }
    Ok(path.to_path_buf())
}

fn find_on_path(program: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT".into())
            .split(';')
            .map(|e| e.to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(&path_var) {
        for ext in &exts {
            let candidate = dir.join(format!("{program}{ext}"));
            if candidate.is_file() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if let Ok(meta) = candidate.metadata() {
                        if meta.permissions().mode() & 0o111 == 0 {
                            continue;
                        }
                    }
                }
                return Some(candidate);
            }
        }
    }
    None
}

/// A definition that could not load, with the reason.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CustomToolLoadError {
    pub path: String,
    pub message: String,
}

/// Everything discovery found (enabled and disabled).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CustomToolCatalog {
    pub tools: Vec<CustomTool>,
    pub errors: Vec<CustomToolLoadError>,
    pub project_tools_enabled: bool,
}

impl CustomToolCatalog {
    pub fn get(&self, name: &str) -> Option<&CustomTool> {
        self.tools.iter().find(|t| t.name == name)
    }
    pub fn enabled_count(&self) -> usize {
        self.tools.iter().filter(|t| t.enabled).count()
    }
    pub fn disabled_count(&self) -> usize {
        self.tools.iter().filter(|t| !t.enabled).count()
    }
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty() && self.errors.is_empty()
    }
    pub fn names_hint(&self) -> String {
        if self.tools.is_empty() {
            "no custom tools found".to_string()
        } else {
            format!(
                "known: {}",
                self.tools
                    .iter()
                    .map(|t| t.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    }
    /// Register every enabled tool into the turn registry.
    /// Disabled project tools are absent, not merely gated:
    /// the model is never offered code the user has not
    /// opted into. Returns the registered names.
    pub fn register_into(&self, registry: &mut ToolRegistry) -> Vec<String> {
        let mut names = Vec::new();
        for tool in self.tools.iter().filter(|t| t.enabled) {
            registry.register(Box::new(CustomToolRunner { tool: tool.clone() }));
            names.push(tool.name.clone());
        }
        names
    }
}

/// Effective project-tools opt-in: the env var, when set to a
/// recognised value, overrides the persisted config value
/// (same contract as project hooks).
pub fn project_tools_enabled(config_value: bool, env_value: Option<&str>) -> bool {
    match env_value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "true" | "yes" | "on") => true,
        Some("0" | "false" | "no" | "off") => false,
        _ => config_value,
    }
}

/// Discover custom tools for a project + user config dir,
/// including the global OpenCode dir from the real
/// environment. Missing directories are normal, never an
/// error. Nothing is executed.
pub fn discover_custom_tools(
    project_root: Option<&Path>,
    config_dir: &Path,
    project_enabled: bool,
) -> CustomToolCatalog {
    let env = |name: &str| std::env::var(name).ok();
    let global = crate::agents::global_opencode_dir(dirs::home_dir().as_deref(), &env);
    discover_custom_tools_with_global(project_root, config_dir, global.as_deref(), project_enabled)
}

/// [`discover_custom_tools`] with an explicit global dir
/// (tests, and callers that resolved it).
pub fn discover_custom_tools_with_global(
    project_root: Option<&Path>,
    config_dir: &Path,
    global_dir: Option<&Path>,
    project_enabled: bool,
) -> CustomToolCatalog {
    // Trusted first: a project definition can never shadow
    // the user's own tool of the same name.
    let mut sources: Vec<(PathBuf, CustomToolSource, PathBuf)> = vec![(
        config_dir.join("tools"),
        CustomToolSource::User,
        config_dir.to_path_buf(),
    )];
    if let Some(global) = global_dir {
        sources.push((
            global.join("tools"),
            CustomToolSource::Global,
            global.to_path_buf(),
        ));
        sources.push((
            global.join("tool"),
            CustomToolSource::Global,
            global.to_path_buf(),
        ));
    }
    if let Some(root) = project_root {
        sources.push((
            root.join(".boc").join("tools"),
            CustomToolSource::Project,
            root.to_path_buf(),
        ));
        sources.push((
            root.join(".opencode").join("tools"),
            CustomToolSource::ProjectOpencode,
            root.to_path_buf(),
        ));
        sources.push((
            root.join(".opencode").join("tool"),
            CustomToolSource::ProjectOpencode,
            root.to_path_buf(),
        ));
    }
    let mut by_name: BTreeMap<String, CustomTool> = BTreeMap::new();
    let mut errors = Vec::new();
    for (dir, source, base) in sources {
        load_dir(
            &dir,
            source,
            &base,
            project_enabled,
            &mut by_name,
            &mut errors,
        );
    }
    let mut tools: Vec<CustomTool> = by_name.into_values().collect();
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    CustomToolCatalog {
        tools,
        errors,
        project_tools_enabled: project_enabled,
    }
}

fn load_dir(
    dir: &Path,
    source: CustomToolSource,
    base: &Path,
    project_enabled: bool,
    by_name: &mut BTreeMap<String, CustomTool>,
    errors: &mut Vec<CustomToolLoadError>,
) {
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return; // missing is normal
    };
    if meta.file_type().is_symlink() {
        errors.push(CustomToolLoadError {
            path: dir.display().to_string(),
            message: "skipped: symlinked tools directory is not loaded".into(),
        });
        return;
    }
    if !meta.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        errors.push(CustomToolLoadError {
            path: dir.display().to_string(),
            message: "skipped: tools directory cannot be read".into(),
        });
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    if paths.len() > MAX_TOOL_DIR_ENTRIES {
        errors.push(CustomToolLoadError {
            path: dir.display().to_string(),
            message: format!(
                "only the first {MAX_TOOL_DIR_ENTRIES} entries were scanned (directory cap)"
            ),
        });
        paths.truncate(MAX_TOOL_DIR_ENTRIES);
    }
    for path in paths {
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = file_name.to_ascii_lowercase();
        if lower.ends_with(".ts")
            || lower.ends_with(".js")
            || lower.ends_with(".mjs")
            || lower.ends_with(".cjs")
        {
            // OpenCode's native form: recognised, named,
            // never evaluated (module docs).
            errors.push(CustomToolLoadError {
                path: path.display().to_string(),
                message: "unsupported: TypeScript/JavaScript tool definitions are not executed here (no JS runtime, checkout code is never evaluated); convert it to a <name>.json manifest naming an executable/script argv — see docs/CUSTOM-TOOLS.md".into(),
            });
            continue;
        }
        if !lower.ends_with(".json") {
            continue; // READMEs and scripts beside manifests
        }
        match load_manifest(&path, source, base, project_enabled) {
            Ok(tools) => {
                // Round 381: one file may define several
                // tools; the combined cap and the
                // earlier-definition-wins rule apply per
                // tool, so a trusted `math_add` blocks only
                // that export, never its siblings.
                for tool in tools {
                    if by_name.len() >= MAX_CUSTOM_TOOLS {
                        errors.push(CustomToolLoadError {
                            path: path.display().to_string(),
                            message: format!(
                                "skipped: tool '{}' not loaded — custom tool cap ({MAX_CUSTOM_TOOLS}) reached",
                                tool.name
                            ),
                        });
                    } else if let Some(existing) = by_name.get(&tool.name) {
                        errors.push(CustomToolLoadError {
                            path: path.display().to_string(),
                            message: format!(
                                "skipped: tool '{}' is already defined by {} ({}); the earlier definition wins",
                                tool.name,
                                existing.source.label(),
                                existing.source_path
                            ),
                        });
                    } else {
                        by_name.insert(tool.name.clone(), tool);
                    }
                }
            }
            Err(message) => errors.push(CustomToolLoadError {
                path: path.display().to_string(),
                message,
            }),
        }
    }
}

fn valid_tool_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn secret_shaped_env(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL", "AUTH"]
        .iter()
        .any(|marker| upper.contains(marker))
}

fn load_manifest(
    path: &Path,
    source: CustomToolSource,
    base: &Path,
    project_enabled: bool,
) -> Result<Vec<CustomTool>, String> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("skipped: cannot stat manifest ({e})"))?;
    if meta.file_type().is_symlink() {
        return Err("skipped: symlinked manifest is not loaded".into());
    }
    if meta.len() > MAX_MANIFEST_BYTES {
        return Err(format!(
            "skipped: manifest exceeds {MAX_MANIFEST_BYTES} bytes"
        ));
    }
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    if !valid_tool_name(&name) {
        return Err(format!(
            "skipped: tool name '{name}' (the filename) must be lowercase letters, digits, '_' or '-', starting with a letter, at most 64 chars"
        ));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("skipped: cannot read manifest ({e})"))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("skipped: manifest is not valid JSON ({e})"))?;
    parse_manifest(&name, &value, source, base, project_enabled).map(|tools| {
        tools
            .into_iter()
            .map(|mut tool| {
                tool.source_path = path.display().to_string();
                tool
            })
            .collect()
    })
}

/// Round 381: a composed/single tool name may never shadow a
/// built-in or enter the `mcp__` namespace.
fn check_tool_name(name: &str) -> Result<(), String> {
    if RESERVED_TOOL_NAMES.contains(&name) || name.starts_with("mcp__") {
        return Err(format!(
            "skipped: tool name '{name}' collides with a built-in tool; custom tools never replace built-ins here — rename the file or export"
        ));
    }
    Ok(())
}

fn parse_manifest(
    stem: &str,
    value: &Value,
    source: CustomToolSource,
    base: &Path,
    project_enabled: bool,
) -> Result<Vec<CustomTool>, String> {
    let obj = value
        .as_object()
        .ok_or_else(|| "skipped: manifest must be a JSON object".to_string())?;
    // Round 381: multi-tool form. `tools` must stand alone —
    // a file is either one definition or a map of them, never
    // a blend a reader could misjudge — and one bad entry
    // refuses the whole file (nothing registers).
    if let Some(tools_value) = obj.get("tools") {
        if obj.len() != 1 {
            return Err(
                "skipped: 'tools' must be the only top-level key in a multi-tool manifest; single-tool keys beside it are refused"
                    .into(),
            );
        }
        let tools_obj = tools_value.as_object().ok_or_else(|| {
            "skipped: 'tools' must be an object mapping export names to tool definitions"
                .to_string()
        })?;
        if tools_obj.is_empty() || tools_obj.len() > MAX_TOOLS_PER_MANIFEST {
            return Err(format!(
                "skipped: a multi-tool manifest must define 1-{MAX_TOOLS_PER_MANIFEST} tools"
            ));
        }
        let mut tools = Vec::new();
        for (export, entry) in tools_obj {
            if !valid_tool_name(export) {
                return Err(
                    "skipped: an export name in 'tools' is invalid (lowercase letters, digits, '_' or '-', starting with a letter, at most 64 chars); the whole file is refused"
                        .into(),
                );
            }
            let name = format!("{stem}_{export}");
            if !valid_tool_name(&name) {
                return Err(format!(
                    "skipped: composed tool name '{name}' is too long (at most 64 chars); the whole file is refused"
                ));
            }
            check_tool_name(&name)?;
            let entry_obj = entry.as_object().ok_or_else(|| {
                format!("skipped: tool '{name}' must be a JSON object definition")
            })?;
            let tool = parse_one_manifest(
                &name,
                Some(export.clone()),
                entry_obj,
                source,
                base,
                project_enabled,
            )
            .map_err(|e| {
                format!(
                    "skipped: tool '{name}' is invalid, so no tool from this file loads: {}",
                    e.strip_prefix("skipped: ").unwrap_or(&e)
                )
            })?;
            tools.push(tool);
        }
        return Ok(tools);
    }
    check_tool_name(stem)?;
    Ok(vec![parse_one_manifest(
        stem,
        None,
        obj,
        source,
        base,
        project_enabled,
    )?])
}

fn parse_one_manifest(
    name: &str,
    export: Option<String>,
    obj: &Map<String, Value>,
    source: CustomToolSource,
    base: &Path,
    project_enabled: bool,
) -> Result<CustomTool, String> {
    const KNOWN: &[&str] = &[
        "description",
        "command",
        "args",
        "timeout_ms",
        "max_output_bytes",
        "env",
        "cwd",
    ];
    for key in obj.keys() {
        if !KNOWN.contains(&key.as_str()) {
            return Err(format!(
                "skipped: unknown manifest key '{key}' (known: {}); a read_only claim, shell string or templating field is never honoured",
                KNOWN.join(", ")
            ));
        }
    }
    let description = obj
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().count() <= 1000)
        .ok_or_else(|| {
            "skipped: 'description' must be a non-empty string of at most 1000 chars".to_string()
        })?
        .to_string();
    if description.chars().any(|c| c.is_control() && c != '\n') {
        return Err("skipped: 'description' contains control characters".into());
    }
    let command_value = obj
        .get("command")
        .ok_or_else(|| "skipped: 'command' (argv array) is required".to_string())?;
    let command: Vec<String> = match command_value {
        Value::Array(items) if !items.is_empty() && items.len() <= 16 => {
            let mut argv = Vec::new();
            for item in items {
                let s = item.as_str().ok_or_else(|| {
                    "skipped: every 'command' element must be a string".to_string()
                })?;
                if s.is_empty() || s.chars().count() > 512 || s.chars().any(|c| c.is_control()) {
                    return Err(
                        "skipped: 'command' elements must be 1-512 chars without control characters"
                            .into(),
                    );
                }
                if s.contains("{{") || s.contains("${") {
                    return Err(
                        "skipped: 'command' argv is fixed — argument templating ({{…}}/${…}) is refused; arguments arrive as JSON on stdin".into(),
                    );
                }
                argv.push(s.to_string());
            }
            argv
        }
        Value::String(_) => {
            return Err("skipped: 'command' must be an argv array, never a shell string".into())
        }
        _ => return Err("skipped: 'command' must be an argv array of 1-16 strings".into()),
    };
    let mut warnings = Vec::new();
    let program_base = command[0]
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&command[0])
        .to_ascii_lowercase();
    if matches!(
        program_base.as_str(),
        "sh" | "bash"
            | "zsh"
            | "cmd"
            | "cmd.exe"
            | "powershell"
            | "powershell.exe"
            | "pwsh"
            | "pwsh.exe"
    ) {
        warnings.push(
            "command runs a shell interpreter; its argv is fixed by the manifest and model arguments still arrive only as JSON on stdin".into(),
        );
    }
    let mut args = BTreeMap::new();
    if let Some(args_value) = obj.get("args") {
        let args_obj = args_value
            .as_object()
            .ok_or_else(|| "skipped: 'args' must be an object of argument schemas".to_string())?;
        if args_obj.len() > 32 {
            return Err("skipped: at most 32 arguments may be declared".into());
        }
        for (arg_name, spec_value) in args_obj {
            if !valid_tool_name(arg_name)
                && !arg_name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Err(format!("skipped: invalid argument name '{arg_name}'"));
            }
            let spec = parse_arg_spec(arg_name, spec_value, 0)?;
            args.insert(arg_name.clone(), spec);
        }
    }
    let timeout_ms = match obj.get("timeout_ms") {
        None => DEFAULT_TIMEOUT_MS,
        Some(v) => v
            .as_u64()
            .filter(|t| (MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(t))
            .ok_or_else(|| {
                format!(
                    "skipped: 'timeout_ms' must be an integer {MIN_TIMEOUT_MS}-{MAX_TIMEOUT_MS}"
                )
            })?,
    };
    let max_output_bytes = match obj.get("max_output_bytes") {
        None => DEFAULT_MAX_OUTPUT_BYTES,
        Some(v) => v
            .as_u64()
            .and_then(|t| usize::try_from(t).ok())
            .filter(|t| (1024..=MAX_MAX_OUTPUT_BYTES).contains(t))
            .ok_or_else(|| {
                format!(
                    "skipped: 'max_output_bytes' must be an integer 1024-{MAX_MAX_OUTPUT_BYTES}"
                )
            })?,
    };
    let mut env = Vec::new();
    if let Some(env_value) = obj.get("env") {
        let items = env_value
            .as_array()
            .ok_or_else(|| "skipped: 'env' must be an array of variable names".to_string())?;
        if items.len() > 16 {
            return Err("skipped: at most 16 'env' names may be declared".into());
        }
        for item in items {
            let var = item
                .as_str()
                .ok_or_else(|| "skipped: every 'env' element must be a string".to_string())?;
            if var.is_empty()
                || var.len() > 128
                || !var
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                || var.chars().next().is_some_and(|c| c.is_ascii_digit())
            {
                return Err(format!(
                    "skipped: invalid environment variable name '{var}' (uppercase letters, digits, '_')"
                ));
            }
            if secret_shaped_env(var) {
                if !source.trusted() {
                    return Err(format!(
                        "skipped: project tool may not inherit secret-shaped environment variable '{var}'; declare it only in a user/global tool you wrote"
                    ));
                }
                warnings.push(format!(
                    "inherits secret-shaped environment variable {var} (declared by you; value never shown)"
                ));
            }
            if !env.iter().any(|e| e == var) {
                env.push(var.to_string());
            }
        }
    }
    let cwd = match obj.get("cwd") {
        None => None,
        Some(v) => {
            let rel = v
                .as_str()
                .ok_or_else(|| "skipped: 'cwd' must be a relative path string".to_string())?;
            if rel.is_empty()
                || Path::new(rel).is_absolute()
                || rel.split(['/', '\\']).any(|part| part == "..")
            {
                return Err(
                    "skipped: 'cwd' must stay inside the project root (relative, no '..')".into(),
                );
            }
            Some(rel.to_string())
        }
    };
    let enabled = source.trusted() || project_enabled;
    Ok(CustomTool {
        name: name.to_string(),
        export,
        description,
        command,
        args,
        timeout_ms,
        max_output_bytes,
        env,
        cwd,
        source,
        source_path: String::new(),
        enabled,
        disabled_reason: if enabled {
            None
        } else {
            Some(
                "project custom tools are disabled until you enable them (Settings → Project context, boc chat --enable-project-tools, enable_project_tools in config.json, or BOC_ENABLE_PROJECT_TOOLS=1) — read the manifest and script first"
                    .into(),
            )
        },
        warnings,
        base_dir: base.to_path_buf(),
    })
}

fn parse_arg_spec(path: &str, value: &Value, depth: usize) -> Result<ArgSpec, String> {
    if depth > 4 {
        return Err(format!(
            "skipped: argument '{path}' schema nests too deeply"
        ));
    }
    let obj = value
        .as_object()
        .ok_or_else(|| format!("skipped: argument '{path}' schema must be an object"))?;
    const KNOWN: &[&str] = &[
        "type",
        "description",
        "required",
        "default",
        "enum",
        "minimum",
        "maximum",
        "min_length",
        "max_length",
        "pattern",
        "items",
        "properties",
    ];
    for key in obj.keys() {
        if !KNOWN.contains(&key.as_str()) {
            return Err(format!(
                "skipped: argument '{path}' has unknown schema key '{key}' (known: {})",
                KNOWN.join(", ")
            ));
        }
    }
    let kind = obj
        .get("type")
        .and_then(|v| v.as_str())
        .filter(|t| {
            matches!(
                *t,
                "string" | "number" | "integer" | "boolean" | "array" | "object"
            )
        })
        .ok_or_else(|| {
            format!(
                "skipped: argument '{path}' type must be string|number|integer|boolean|array|object"
            )
        })?
        .to_string();
    let description = match obj.get("description") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .filter(|s| s.chars().count() <= 500)
                .ok_or_else(|| {
                    format!("skipped: argument '{path}' description must be a string of at most 500 chars")
                })?
                .to_string(),
        ),
    };
    let required = match obj.get("required") {
        None => false,
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("skipped: argument '{path}' required must be a boolean"))?,
    };
    let enum_values = match obj.get("enum") {
        None => None,
        Some(v) => {
            let items = v
                .as_array()
                .filter(|items| !items.is_empty() && items.len() <= 64)
                .ok_or_else(|| {
                    format!("skipped: argument '{path}' enum must be an array of 1-64 values")
                })?;
            if items.iter().any(|item| item.is_object() || item.is_array()) {
                return Err(format!(
                    "skipped: argument '{path}' enum values must be scalars"
                ));
            }
            Some(items.clone())
        }
    };
    let number_field = |key: &str| -> Result<Option<f64>, String> {
        match obj.get(key) {
            None => Ok(None),
            Some(v) => v
                .as_f64()
                .filter(|n| n.is_finite())
                .map(Some)
                .ok_or_else(|| format!("skipped: argument '{path}' {key} must be a finite number")),
        }
    };
    let length_field = |key: &str| -> Result<Option<usize>, String> {
        match obj.get(key) {
            None => Ok(None),
            Some(v) => v
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n <= 100_000)
                .map(Some)
                .ok_or_else(|| {
                    format!("skipped: argument '{path}' {key} must be an integer 0-100000")
                }),
        }
    };
    let pattern = match obj.get("pattern") {
        None => None,
        Some(v) => {
            let p = v
                .as_str()
                .filter(|s| s.chars().count() <= 256)
                .ok_or_else(|| {
                    format!(
                        "skipped: argument '{path}' pattern must be a string of at most 256 chars"
                    )
                })?;
            regex::Regex::new(p)
                .map_err(|_| format!("skipped: argument '{path}' pattern is not a valid regex"))?;
            Some(p.to_string())
        }
    };
    if (obj.contains_key("minimum") || obj.contains_key("maximum"))
        && !matches!(kind.as_str(), "number" | "integer")
    {
        return Err(format!(
            "skipped: argument '{path}' minimum/maximum apply to numbers only"
        ));
    }
    if (obj.contains_key("min_length") || obj.contains_key("max_length") || pattern.is_some())
        && kind != "string"
    {
        return Err(format!(
            "skipped: argument '{path}' length/pattern constraints apply to strings only"
        ));
    }
    let items = match obj.get("items") {
        None => None,
        Some(v) => {
            if kind != "array" {
                return Err(format!(
                    "skipped: argument '{path}' items apply to arrays only"
                ));
            }
            Some(Box::new(parse_arg_spec(
                &format!("{path}[]"),
                v,
                depth + 1,
            )?))
        }
    };
    let properties = match obj.get("properties") {
        None => None,
        Some(v) => {
            if kind != "object" {
                return Err(format!(
                    "skipped: argument '{path}' properties apply to objects only"
                ));
            }
            let props = v.as_object().ok_or_else(|| {
                format!("skipped: argument '{path}' properties must be an object")
            })?;
            if props.len() > 32 {
                return Err(format!(
                    "skipped: argument '{path}' declares more than 32 properties"
                ));
            }
            let mut map = BTreeMap::new();
            for (prop_name, spec_value) in props {
                map.insert(
                    prop_name.clone(),
                    parse_arg_spec(&format!("{path}.{prop_name}"), spec_value, depth + 1)?,
                );
            }
            Some(map)
        }
    };
    let spec = ArgSpec {
        kind,
        description,
        required,
        default: obj.get("default").cloned(),
        enum_values,
        minimum: number_field("minimum")?,
        maximum: number_field("maximum")?,
        min_length: length_field("min_length")?,
        max_length: length_field("max_length")?,
        pattern,
        items,
        properties,
    };
    if let (Some(min), Some(max)) = (spec.minimum, spec.maximum) {
        if min > max {
            return Err(format!(
                "skipped: argument '{path}' minimum exceeds maximum"
            ));
        }
    }
    if let Some(default) = &spec.default {
        spec.validate(path, default)
            .map_err(|e| format!("skipped: {e} (declared default)"))?;
    }
    if let Some(values) = &spec.enum_values {
        for value in values {
            // Enum membership is checked by validate() itself;
            // check the type half with a spec clone.
            let mut probe = spec.clone();
            probe.enum_values = None;
            probe
                .validate(path, value)
                .map_err(|e| format!("skipped: {e} (declared enum value)"))?;
        }
    }
    Ok(spec)
}

/// The registry-facing runner for one enabled definition.
pub struct CustomToolRunner {
    tool: CustomTool,
}

#[async_trait]
impl Tool for CustomToolRunner {
    fn name(&self) -> &str {
        &self.tool.name
    }
    fn description(&self) -> &str {
        &self.tool.description
    }
    fn parameters_schema(&self) -> Value {
        self.tool.parameters_schema()
    }
    // Never read-only: arbitrary code cannot claim it.
    fn read_only(&self) -> bool {
        false
    }
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        run_custom_tool_with_context(&self.tool, &ctx.project_root, args, &ctx.invocation).await
    }
}

/// Round 382: an identifier safe to hand a
/// subprocess (stdin JSON + environment): bounded,
/// printable, no whitespace/control characters.
/// Anything else becomes `null`/absent — a
/// provider- or caller-supplied ID is untrusted
/// text and is never echoed verbatim.
fn safe_context_value(value: Option<&str>) -> Option<&str> {
    value.filter(|v| {
        !v.is_empty()
            && v.len() <= crate::types::MAX_MESSAGE_ID_CHARS
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-' | b'/'))
    })
}

/// Round 389: the git worktree root containing
/// `directory`, distinct from `directory` itself
/// (OpenCode's `context.worktree` beside
/// `context.directory`). Pure filesystem walk — git
/// is never spawned, so answering cannot execute repo
/// config/hooks/filters, and `GIT_DIR`/`GIT_WORK_TREE`
/// are ignored. The nearest ancestor carrying a valid
/// `.git` marker wins: a `.git` directory containing
/// `HEAD`, or a `.git` file (linked worktree /
/// submodule) whose bounded `gitdir:` target is a
/// directory containing `HEAD`. Anything else is an
/// honest `None`: no marker (not a repo, or a bare
/// repo), a malformed marker (the walk stops — a
/// broken nested marker must not silently claim the
/// parent repo), a directory inside a `.git`
/// directory, or a directory that cannot be
/// canonicalized. The marker file is only ever read
/// after metadata proves it is a regular file, and
/// only its first bytes, so a planted FIFO/huge file
/// cannot block or flood the runner; its contents are
/// never echoed.
fn context_worktree(directory: &Path) -> Option<PathBuf> {
    let canonical = directory.canonicalize().ok()?;
    if canonical.components().any(|c| c.as_os_str() == ".git") {
        return None;
    }
    for ancestor in canonical.ancestors() {
        let marker = ancestor.join(".git");
        let metadata = match std::fs::metadata(&marker) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        if metadata.is_dir() {
            return marker
                .join("HEAD")
                .is_file()
                .then(|| ancestor.to_path_buf());
        }
        if !metadata.is_file() || metadata.len() > 4096 {
            return None;
        }
        use std::io::Read as _;
        let mut buf = Vec::new();
        std::fs::File::open(&marker)
            .ok()?
            .take(4096)
            .read_to_end(&mut buf)
            .ok()?;
        let text = std::str::from_utf8(&buf).ok()?;
        let target = text
            .trim_end_matches(['\r', '\n'])
            .strip_prefix("gitdir:")?;
        let target = target.trim();
        if target.is_empty() || target.len() > 4096 || target.chars().any(|c| c.is_control()) {
            return None;
        }
        let target_path = Path::new(target);
        let git_dir = if target_path.is_absolute() {
            target_path.to_path_buf()
        } else {
            ancestor.join(target_path)
        };
        return (git_dir.is_dir() && git_dir.join("HEAD").is_file())
            .then(|| ancestor.to_path_buf());
    }
    None
}

/// Execute one enabled custom tool under the module contract,
/// with no invocation context (round 382: session/message/
/// call/agent report `null`, abort unsupported). The
/// permission gate has already decided (registry callers
/// consult it before `execute`); this function enforces
/// schema, trust, confinement, env, time and output caps.
pub async fn run_custom_tool(
    tool: &CustomTool,
    project_root: &Path,
    args: &Value,
) -> anyhow::Result<String> {
    run_custom_tool_with_context(tool, project_root, args, &ToolInvocationContext::default()).await
}

/// [`run_custom_tool`] with who is calling (round
/// 382): the OpenCode-shaped `context.sessionID` /
/// `messageID` / `callID` / `agent` / `abort`
/// fields and their `BOC_CUSTOM_TOOL_*` environment
/// mirrors, plus host-enforced abort — the turn's
/// stop switch kills and reaps the child, and a
/// call cancelled before spawn spawns nothing.
pub async fn run_custom_tool_with_context(
    tool: &CustomTool,
    project_root: &Path,
    args: &Value,
    invocation: &ToolInvocationContext,
) -> anyhow::Result<String> {
    if !tool.enabled {
        return Err(anyhow!(
            "custom tool '{}' is disabled: {}",
            tool.name,
            tool.disabled_reason
                .as_deref()
                .unwrap_or("project tools are not enabled")
        ));
    }
    let validated = tool.validate_args(args).map_err(anyhow::Error::msg)?;
    // Round 382: a call cancelled before it starts
    // spawns nothing — the stop switch is checked
    // before any process exists, not only raced
    // against a running one.
    if invocation
        .cancel_token
        .as_ref()
        .is_some_and(|token| token.is_cancelled())
    {
        return Err(anyhow!(
            "custom tool '{}' was cancelled before it started; nothing was spawned",
            tool.name
        ));
    }
    let program = tool.resolve_program().map_err(anyhow::Error::msg)?;
    let cwd = tool.resolve_cwd(project_root).map_err(anyhow::Error::msg)?;
    let root_display = project_root
        .canonicalize()
        .unwrap_or_else(|_| project_root.to_path_buf())
        .display()
        .to_string();
    let session_id = safe_context_value(invocation.session_id.as_deref());
    let message_id = safe_context_value(invocation.message_id.as_deref());
    let call_id = safe_context_value(invocation.call_id.as_deref());
    let agent = safe_context_value(invocation.agent.as_deref());
    // Round 389: distinct worktree root (see
    // `context_worktree`); `null` when not in a
    // worktree this app can honestly name.
    let worktree_display = context_worktree(project_root).map(|path| path.display().to_string());
    let mut context = json!({
        "tool": tool.name,
        "directory": root_display,
        "worktree": worktree_display,
        "source": tool.source.label(),
        // Round 382: OpenCode-shaped invocation
        // context. Keys always present; `null`
        // means honestly unknown or malformed
        // (dropped, never echoed).
        "sessionID": session_id,
        "messageID": message_id,
        "callID": call_id,
        "agent": agent,
        // A subprocess cannot receive an
        // AbortSignal, so the mechanism is stated
        // instead of faked: the host kills and
        // reaps the child on cancel (and on the
        // timeout, named here too).
        "abort": {
            "supported": invocation.cancel_token.is_some(),
            "mode": if invocation.cancel_token.is_some() {
                "host-kills-process"
            } else {
                "none"
            },
            "timeout_ms": tool.timeout_ms,
        },
    });
    // Round 381: a multi-tool script dispatches on the export
    // name; single-tool payloads are unchanged.
    if let Some(export) = &tool.export {
        context["export"] = json!(export);
    }
    let payload = json!({
        "args": validated,
        "context": context,
    })
    .to_string();

    let mut command = tokio::process::Command::new(&program);
    command
        .args(&tool.command[1..])
        .current_dir(&cwd)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // Scrubbed base: enough for interpreters to start, no
    // credentials, no HOME. Declared names ride on top.
    for var in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "LANG",
        "LC_ALL",
        "TZ",
    ] {
        if let Some(value) = std::env::var_os(var) {
            command.env(var, value);
        }
    }
    for var in &tool.env {
        if let Some(value) = std::env::var_os(var) {
            command.env(var, value);
        }
    }
    command.env("BOC_CUSTOM_TOOL", &tool.name);
    match &tool.export {
        Some(export) => {
            command.env("BOC_CUSTOM_TOOL_EXPORT", export);
        }
        // Round 389: same anti-spoof rule as the
        // context mirrors below.
        None => {
            command.env_remove("BOC_CUSTOM_TOOL_EXPORT");
        }
    }
    // Round 382: environment mirrors of the safe
    // invocation identifiers (absent when unknown
    // or malformed, exactly as in the JSON). Round
    // 389 adds the worktree mirror. An absent mirror
    // is explicitly removed, so a manifest declaring
    // one of these names in `env` cannot spoof a
    // context value the host did not supply.
    for (var, value) in [
        ("BOC_CUSTOM_TOOL_SESSION_ID", session_id),
        ("BOC_CUSTOM_TOOL_MESSAGE_ID", message_id),
        ("BOC_CUSTOM_TOOL_CALL_ID", call_id),
        ("BOC_CUSTOM_TOOL_AGENT", agent),
        ("BOC_CUSTOM_TOOL_WORKTREE", worktree_display.as_deref()),
    ] {
        match value {
            Some(value) => {
                command.env(var, value);
            }
            None => {
                command.env_remove(var);
            }
        }
    }
    let mut child = command.spawn().with_context(|| {
        format!(
            "custom tool '{}': could not start '{}'",
            tool.name, tool.command[0]
        )
    })?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let write_task = tokio::spawn(async move {
        let _ = stdin.write_all(payload.as_bytes()).await;
        let _ = stdin.write_all(b"\n").await;
        let _ = stdin.shutdown().await;
    });
    let max_output = tool.max_output_bytes;
    let mut out_task =
        tokio::spawn(async move { read_capped(&mut stdout, max_output, false).await });
    let err_task =
        tokio::spawn(async move { read_capped(&mut stderr, MAX_STDERR_BYTES, true).await });
    let deadline = tokio::time::Instant::now() + Duration::from_millis(tool.timeout_ms);
    // Round 382: abort is host-enforced — the
    // turn's stop switch races the child exactly
    // like the timeout does. No token = pending
    // forever, so the branch never fires.
    let cancel_token = invocation.cancel_token.clone();
    let cancelled = async move {
        match cancel_token {
            Some(token) => token.cancelled().await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(cancelled);
    let mut out: Option<(Vec<u8>, bool)> = None;
    let status = loop {
        tokio::select! {
            biased;
            joined = &mut out_task, if out.is_none() => {
                let got = joined.unwrap_or_default();
                if got.1 {
                    // Oversize stdout: stop the process now
                    // instead of letting it block on a full
                    // pipe until the timeout.
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    write_task.abort();
                    err_task.abort();
                    return Err(anyhow!(
                        "custom tool '{}' produced more than {} bytes of output and was stopped; raise max_output_bytes in the manifest if that is expected",
                        tool.name, tool.max_output_bytes
                    ));
                }
                out = Some(got);
            }
            waited = child.wait() => break waited,
            _ = &mut cancelled => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                write_task.abort();
                out_task.abort();
                err_task.abort();
                return Err(anyhow!(
                    "custom tool '{}' was cancelled by the user and was killed",
                    tool.name
                ));
            }
            _ = tokio::time::sleep_until(deadline) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                write_task.abort();
                out_task.abort();
                err_task.abort();
                return Err(anyhow!(
                    "custom tool '{}' timed out after {} ms and was killed",
                    tool.name, tool.timeout_ms
                ));
            }
        }
    };
    let out = match out {
        Some(got) => got,
        None => tokio::time::timeout(Duration::from_secs(2), out_task)
            .await
            .ok()
            .and_then(|joined| joined.ok())
            .unwrap_or_default(),
    };
    let err = tokio::time::timeout(Duration::from_secs(2), err_task)
        .await
        .ok()
        .and_then(|joined| joined.ok())
        .unwrap_or_default();
    write_task.abort();
    let (out_bytes, _) = out;
    let (err_bytes, _) = err;
    let stderr_text = String::from_utf8_lossy(&err_bytes).trim().to_string();
    let status = status.with_context(|| {
        format!(
            "custom tool '{}': could not wait for the process",
            tool.name
        )
    })?;
    if !status.success() {
        return Err(anyhow!(
            "custom tool '{}' failed ({}){}",
            tool.name,
            status,
            if stderr_text.is_empty() {
                String::new()
            } else {
                format!(": {stderr_text}")
            }
        ));
    }
    let text = String::from_utf8(out_bytes).map_err(|_| {
        anyhow!(
            "custom tool '{}' returned non-UTF-8 output; results must be text",
            tool.name
        )
    })?;
    let text = text.trim_end_matches(['\n', '\r']).to_string();
    let text = if text.is_empty() {
        "(custom tool returned no output)".to_string()
    } else {
        text
    };
    Ok(if stderr_text.is_empty() {
        text
    } else {
        format!("{text}\n[stderr: {stderr_text}]")
    })
}

/// Read until EOF or `cap` bytes; the second element reports
/// whether more data existed beyond the cap (the caller then
/// errors instead of presenting a truncated result as whole).
async fn read_capped<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut R,
    cap: usize,
    drain_beyond_cap: bool,
) -> (Vec<u8>, bool) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => return (buf, false),
            Ok(n) => {
                if buf.len() + n > cap {
                    let keep = cap.saturating_sub(buf.len());
                    buf.extend_from_slice(&chunk[..keep.min(n)]);
                    if !drain_beyond_cap {
                        return (buf, true);
                    }
                    // Stderr: keep draining (discarding) so a
                    // chatty tool cannot deadlock on a full
                    // pipe; only the kept head is reported.
                    loop {
                        match reader.read(&mut chunk).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {}
                        }
                    }
                    return (buf, true);
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(_) => return (buf, false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("boc-custom-tools-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    const ADD: &str = r#"{"description":"Add two numbers","command":["python3","add.py"],"args":{"a":{"type":"number","required":true},"b":{"type":"number","required":true}}}"#;

    #[test]
    fn discovery_trust_gate_and_precedence() {
        let root = temp_dir("root");
        let config = temp_dir("config");
        write(&root.join(".opencode/tools/add.json"), ADD);
        write(
            &config.join("tools/greet.json"),
            r#"{"description":"Greet","command":["python3","greet.py"]}"#,
        );
        // Project tool disabled by default, listed with reason.
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, false);
        let add = catalog.get("add").unwrap();
        assert!(!add.enabled);
        assert!(add
            .disabled_reason
            .as_deref()
            .unwrap()
            .contains("BOC_ENABLE_PROJECT_TOOLS=1"));
        assert!(catalog.get("greet").unwrap().enabled);
        assert_eq!(catalog.enabled_count(), 1);
        // Explicit opt-in enables it.
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        assert!(catalog.get("add").unwrap().enabled);
        // A user tool wins the name over a project one.
        write(
            &config.join("tools/add.json"),
            r#"{"description":"User add","command":["python3","user-add.py"]}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        assert_eq!(catalog.get("add").unwrap().description, "User add");
        assert!(catalog
            .errors
            .iter()
            .any(|e| e.message.contains("already defined by user")));
        // Env override parsing mirrors project hooks.
        assert!(project_tools_enabled(false, Some("1")));
        assert!(!project_tools_enabled(true, Some("off")));
        assert!(project_tools_enabled(true, Some("junk")));
    }

    #[test]
    fn js_definitions_reserved_names_and_bad_manifests_are_named() {
        let root = temp_dir("bad");
        let config = temp_dir("badcfg");
        write(
            &root.join(".opencode/tools/database.ts"),
            "export default tool({})",
        );
        write(&root.join(".opencode/tools/bash.json"), ADD);
        write(
            &root.join(".opencode/tools/shellish.json"),
            r#"{"description":"x","command":"rm -rf /"}"#,
        );
        write(
            &root.join(".opencode/tools/templated.json"),
            r#"{"description":"x","command":["python3","{{args.file}}"]}"#,
        );
        write(
            &root.join(".opencode/tools/readonly.json"),
            r#"{"description":"x","command":["python3","x.py"],"read_only":true}"#,
        );
        write(
            &root.join(".opencode/tools/secret.json"),
            r#"{"description":"x","command":["python3","x.py"],"env":["OPENAI_API_KEY"]}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        assert!(catalog.tools.is_empty(), "{:?}", catalog.tools);
        let messages: Vec<&str> = catalog.errors.iter().map(|e| e.message.as_str()).collect();
        assert!(
            messages.iter().any(|m| m.contains("not executed")),
            "{messages:?}"
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("collides with a built-in")),
            "{messages:?}"
        );
        assert!(
            messages.iter().any(|m| m.contains("never a shell string")),
            "{messages:?}"
        );
        assert!(
            messages.iter().any(|m| m.contains("templating")),
            "{messages:?}"
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("unknown manifest key 'read_only'")),
            "{messages:?}"
        );
        assert!(
            messages.iter().any(|m| m.contains("secret-shaped")),
            "{messages:?}"
        );
    }

    #[test]
    fn schema_validation_is_strict_and_applies_defaults() {
        let root = temp_dir("schema");
        let config = temp_dir("schemacfg");
        write(
            &config.join("tools/query.json"),
            r#"{"description":"Query","command":["python3","q.py"],"args":{
              "q":{"type":"string","required":true,"min_length":1,"max_length":10,"pattern":"^[a-z ]+$"},
              "limit":{"type":"integer","minimum":1,"maximum":100,"default":10},
              "mode":{"type":"string","enum":["fast","deep"]},
              "opts":{"type":"object","properties":{"deep":{"type":"boolean","required":true}}}
            }}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, false);
        let tool = catalog.get("query").unwrap();
        let ok = tool
            .validate_args(&json!({"q": "hello", "mode": "fast"}))
            .unwrap();
        assert_eq!(ok["limit"], json!(10));
        for (args, needle) in [
            (json!({}), "argument 'q' is required"),
            (json!({"q": 3}), "must be a string"),
            (json!({"q": "HELLO"}), "does not match its declared pattern"),
            (json!({"q": "hi", "limit": 0}), "below its minimum"),
            (json!({"q": "hi", "limit": 1.5}), "must be an integer"),
            (json!({"q": "hi", "mode": "slow"}), "enum"),
            (json!({"q": "hi", "bogus": 1}), "unknown argument 'bogus'"),
            (json!({"q": "hi", "opts": {}}), "'opts.deep' is required"),
            (
                json!({"q": "hi", "opts": {"deep": true, "x": 1}}),
                "unknown property 'x'",
            ),
        ] {
            let err = tool.validate_args(&args).unwrap_err();
            assert!(err.contains(needle), "{err} !~ {needle}");
        }
        // Model-facing schema carries the same contract.
        let schema = tool.parameters_schema();
        assert_eq!(schema["additionalProperties"], json!(false));
        assert_eq!(schema["required"], json!(["q"]));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn execution_is_argv_fixed_env_scrubbed_and_capped() {
        let root = temp_dir("exec");
        let config = temp_dir("execcfg");
        // Script echoes stdin and the env it can see.
        write(
            &root.join("echo.sh"),
            "#!/bin/sh\ncat\necho \"SECRET=[$BOC_TEST_SECRET] DECLARED=[$BOC_TEST_DECLARED]\"\n",
        );
        write(
            &root.join(".boc/tools/echoer.json"),
            r#"{"description":"Echo","command":["sh","echo.sh"],"env":["BOC_TEST_DECLARED"],"args":{"text":{"type":"string","required":true}}}"#,
        );
        std::env::set_var("BOC_TEST_SECRET", "must-not-leak");
        std::env::set_var("BOC_TEST_DECLARED", "declared-value");
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        let tool = catalog.get("echoer").unwrap().clone();
        // A malicious argument value is data on stdin, never argv.
        let out = run_custom_tool(&tool, &root, &json!({"text": "; rm -rf / $(touch pwned)"}))
            .await
            .unwrap();
        assert!(out.contains("rm -rf"), "{out}");
        assert!(out.contains("SECRET=[]"), "{out}");
        assert!(out.contains("DECLARED=[declared-value]"), "{out}");
        assert!(!root.join("pwned").exists());
        // Disabled project tool refuses even when called directly.
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, false);
        let disabled = catalog.get("echoer").unwrap().clone();
        let err = run_custom_tool(&disabled, &root, &json!({"text": "x"}))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("disabled"), "{err}");
        std::env::remove_var("BOC_TEST_SECRET");
        std::env::remove_var("BOC_TEST_DECLARED");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn timeout_oversize_and_failure_are_errors() {
        let root = temp_dir("caps");
        let config = temp_dir("capscfg");
        write(&root.join("slow.sh"), "#!/bin/sh\nsleep 5\n");
        write(
            &root.join("loud.sh"),
            "#!/bin/sh\nhead -c 100000 /dev/zero | tr '\\0' x\n",
        );
        write(&root.join("fail.sh"), "#!/bin/sh\necho boom >&2\nexit 3\n");
        for (name, script, extra) in [
            ("slow", "slow.sh", r#","timeout_ms":200"#),
            ("loud", "loud.sh", r#","max_output_bytes":1024"#),
            ("failer", "fail.sh", ""),
        ] {
            write(
                &root.join(format!(".boc/tools/{name}.json")),
                &format!(r#"{{"description":"{name}","command":["sh","{script}"]{extra}}}"#),
            );
        }
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        for (name, needle) in [
            ("slow", "timed out after 200 ms"),
            ("loud", "more than 1024 bytes"),
            ("failer", "boom"),
        ] {
            let tool = catalog.get(name).unwrap().clone();
            let err = run_custom_tool(&tool, &root, &json!({}))
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains(needle), "{name}: {err} !~ {needle}");
        }
        // check() spawns nothing and names a missing program.
        write(
            &root.join(".boc/tools/missing.json"),
            r#"{"description":"m","command":["./nope.sh"]}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        let problems = catalog.get("missing").unwrap().check(&root);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("not found on PATH") || problems[0].contains("does not exist")
        );
    }

    #[test]
    fn multi_tool_manifest_expands_gates_and_refuses_atomically() {
        let root = temp_dir("multi");
        let config = temp_dir("multicfg");
        write(
            &root.join(".opencode/tools/math.json"),
            r#"{"tools":{
              "add":{"description":"Add","command":["python3","math.py"],"args":{"a":{"type":"number","required":true}}},
              "multiply":{"description":"Multiply","command":["python3","math.py"],"timeout_ms":5000}
            }}"#,
        );
        // Project multi-tool tools are disabled until opt-in,
        // each under its composed name with its export named.
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, false);
        assert_eq!(catalog.tools.len(), 2, "{:?}", catalog.errors);
        let add = catalog.get("math_add").unwrap();
        assert_eq!(add.export.as_deref(), Some("add"));
        assert!(!add.enabled);
        assert_eq!(catalog.get("math_multiply").unwrap().timeout_ms, 5000);
        assert!(catalog.get("math").is_none());
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        let mut registry = ToolRegistry::with_builtins(root.clone());
        assert_eq!(
            catalog.register_into(&mut registry),
            vec!["math_add", "math_multiply"]
        );
        assert!(!registry.is_read_only("math_add"));
        // A trusted single tool blocks only its composed name;
        // the sibling export still loads.
        write(
            &config.join("tools/math_add.json"),
            r#"{"description":"User add","command":["python3","user.py"]}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        assert_eq!(catalog.get("math_add").unwrap().description, "User add");
        assert!(catalog.get("math_add").unwrap().export.is_none());
        assert!(catalog.get("math_multiply").is_some());
        assert!(catalog
            .errors
            .iter()
            .any(|e| e.message.contains("already defined by user")));
        // Atomic refusals: mixed keys, empty map, bad export,
        // one invalid entry — none of
        // the file's tools register.
        for (file, body) in [
            (
                "mixed.json",
                r#"{"description":"x","tools":{"a":{"description":"A","command":["python3","x.py"]}}}"#,
            ),
            ("empty.json", r#"{"tools":{}}"#),
            (
                "badexport.json",
                r#"{"tools":{"Add":{"description":"A","command":["python3","x.py"]}}}"#,
            ),
            (
                "broken.json",
                r#"{"tools":{"ok":{"description":"OK","command":["python3","x.py"]},"no":{"description":"No","command":"rm -rf /"}}}"#,
            ),
        ] {
            write(&root.join(format!(".opencode/tools/{file}")), body);
        }
        // bash.json in multi form: bash_run is a fresh name,
        // not a built-in shadow, so it loads.
        write(
            &root.join(".opencode/tools/bash.json"),
            r#"{"tools":{"run":{"description":"Run","command":["python3","x.py"]}}}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        for absent in ["mixed_a", "badexport_Add", "broken_ok", "broken_no"] {
            assert!(catalog.get(absent).is_none(), "{absent} loaded");
        }
        assert!(catalog.get("bash_run").is_some());
        let messages: Vec<&str> = catalog.errors.iter().map(|e| e.message.as_str()).collect();
        for needle in [
            "only top-level key",
            "must define 1-16",
            "export name",
            "no tool from this file loads",
        ] {
            assert!(
                messages.iter().any(|m| m.contains(needle)),
                "{needle}: {messages:?}"
            );
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn multi_tool_execution_names_the_export() {
        let root = temp_dir("multiexec");
        let config = temp_dir("multiexecfg");
        write(
            &root.join("dispatch.sh"),
            "#!/bin/sh\ncat\necho \"EXPORT=[$BOC_CUSTOM_TOOL_EXPORT] TOOL=[$BOC_CUSTOM_TOOL]\"\n",
        );
        write(
            &root.join(".boc/tools/text.json"),
            r#"{"tools":{"upper":{"description":"Upper","command":["sh","dispatch.sh"],"args":{"s":{"type":"string","required":true}}}}}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        let tool = catalog.get("text_upper").unwrap().clone();
        let out = run_custom_tool(&tool, &root, &json!({"s": "hi"}))
            .await
            .unwrap();
        assert!(out.contains(r#""export":"upper""#), "{out}");
        assert!(out.contains(r#""tool":"text_upper""#), "{out}");
        assert!(out.contains("EXPORT=[upper] TOOL=[text_upper]"), "{out}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn invocation_context_is_reported_safely() {
        // Round 382: sessionID/messageID/callID/
        // agent/abort on stdin + env mirrors; unknown
        // or malformed identifiers are null/absent,
        // never echoed.
        let root = temp_dir("ctx");
        let config = temp_dir("ctxcfg");
        write(
            &root.join("echo.sh"),
            "#!/bin/sh\ncat\necho \"S=[$BOC_CUSTOM_TOOL_SESSION_ID] M=[$BOC_CUSTOM_TOOL_MESSAGE_ID] C=[$BOC_CUSTOM_TOOL_CALL_ID] A=[$BOC_CUSTOM_TOOL_AGENT]\"\n",
        );
        write(
            &root.join(".boc/tools/echoer.json"),
            r#"{"description":"Echo","command":["sh","echo.sh"],"timeout_ms":5000}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        let tool = catalog.get("echoer").unwrap().clone();
        let token = crate::tools::CancelToken::new();
        let invocation = ToolInvocationContext {
            session_id: Some("sess-1".into()),
            message_id: Some("msg_abc".into()),
            call_id: Some("call_1".into()),
            agent: Some("team/reviewer".into()),
            cancel_token: Some(token),
        };
        let out = run_custom_tool_with_context(&tool, &root, &json!({}), &invocation)
            .await
            .unwrap();
        for needle in [
            r#""sessionID":"sess-1""#,
            r#""messageID":"msg_abc""#,
            r#""callID":"call_1""#,
            r#""agent":"team/reviewer""#,
            r#""supported":true"#,
            r#""mode":"host-kills-process""#,
            r#""timeout_ms":5000"#,
            "S=[sess-1] M=[msg_abc] C=[call_1] A=[team/reviewer]",
        ] {
            assert!(out.contains(needle), "{needle}: {out}");
        }
        // Malformed/oversize identifiers drop to
        // null and leave no env mirror; the raw
        // values never reach the script.
        let invocation = ToolInvocationContext {
            session_id: Some("bad id\nINJECTED".into()),
            message_id: Some("x".repeat(200)),
            call_id: Some("call|pipe".into()),
            agent: Some("".into()),
            cancel_token: None,
        };
        let out = run_custom_tool_with_context(&tool, &root, &json!({}), &invocation)
            .await
            .unwrap();
        for needle in [
            r#""sessionID":null"#,
            r#""messageID":null"#,
            r#""callID":null"#,
            r#""agent":null"#,
            r#""supported":false"#,
            r#""mode":"none""#,
            "S=[] M=[] C=[] A=[]",
        ] {
            assert!(out.contains(needle), "{needle}: {out}");
        }
        assert!(!out.contains("INJECTED"), "{out}");
        // The legacy direct call reports the same
        // honest nulls.
        let out = run_custom_tool(&tool, &root, &json!({})).await.unwrap();
        assert!(out.contains(r#""sessionID":null"#), "{out}");
        assert!(out.contains(r#""supported":false"#), "{out}");
    }

    #[test]
    fn context_worktree_is_distinct_and_honest() {
        // Round 389: directory vs worktree.
        let root = temp_dir("wt");
        let canonical = root.canonicalize().unwrap();
        // No marker: not a repo.
        assert_eq!(context_worktree(&root), None);
        // Checkout root: worktree == directory.
        write(&root.join(".git/HEAD"), "ref: refs/heads/main\n");
        assert_eq!(context_worktree(&root), Some(canonical.clone()));
        // Subdirectory session: worktree is the
        // ancestor checkout root, distinct from the
        // directory.
        let sub = root.join("crates/core");
        std::fs::create_dir_all(&sub).unwrap();
        assert_eq!(context_worktree(&sub), Some(canonical.clone()));
        // Nested repo: nearest marker wins.
        write(&sub.join(".git/HEAD"), "ref: refs/heads/main\n");
        assert_eq!(context_worktree(&sub), Some(sub.canonicalize().unwrap()));
        // Inside a .git directory: no worktree.
        assert_eq!(context_worktree(&root.join(".git")), None);
        // Linked worktree / submodule shape: a
        // `gitdir:` file names the linked checkout
        // itself, never the main checkout.
        let linked = temp_dir("wtlinked");
        let git_dir = temp_dir("wtgitdir");
        write(&git_dir.join("HEAD"), "ref: refs/heads/boc/x\n");
        write(
            &linked.join(".git"),
            &format!("gitdir: {}\n", git_dir.display()),
        );
        assert_eq!(
            context_worktree(&linked),
            Some(linked.canonicalize().unwrap())
        );
        // Malformed marker stops the walk: a broken
        // nested marker must not claim the parent
        // repo, and its contents are never echoed.
        let broken = root.join("broken");
        write(&broken.join(".git"), "not-a-gitdir INJECTED\n");
        assert_eq!(context_worktree(&broken), None);
        // A .git directory without HEAD is malformed
        // the same way.
        let headless = root.join("headless");
        std::fs::create_dir_all(headless.join(".git")).unwrap();
        assert_eq!(context_worktree(&headless), None);
        // Bare-repo shape (HEAD at the root, no .git
        // marker) and a vanished directory: null.
        let bare = temp_dir("wtbare");
        write(&bare.join("HEAD"), "ref: refs/heads/main\n");
        assert_eq!(context_worktree(&bare), None);
        assert_eq!(context_worktree(&root.join("gone")), None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn worktree_context_rides_stdin_and_env() {
        // Round 389: a session bound to a
        // subdirectory of a checkout reports
        // directory=<subdir> and
        // worktree=<checkout root> on stdin and in
        // BOC_CUSTOM_TOOL_WORKTREE; outside a repo
        // both report null/absent, and a manifest
        // declaring the mirror name cannot spoof it.
        let repo = temp_dir("wtrun");
        write(&repo.join(".git/HEAD"), "ref: refs/heads/main\n");
        let sub = repo.join("sub");
        let config = temp_dir("wtruncfg");
        write(
            &sub.join("echo.sh"),
            "#!/bin/sh\ncat\necho \"W=[$BOC_CUSTOM_TOOL_WORKTREE] E=[$BOC_CUSTOM_TOOL_EXPORT]\"\n",
        );
        write(
            &sub.join(".boc/tools/echoer.json"),
            r#"{"description":"Echo","command":["sh","echo.sh"],"env":["BOC_CUSTOM_TOOL_WORKTREE","BOC_CUSTOM_TOOL_EXPORT"]}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&sub), &config, None, true);
        let tool = catalog.get("echoer").unwrap().clone();
        let out = run_custom_tool(&tool, &sub, &json!({})).await.unwrap();
        let repo_display = repo.canonicalize().unwrap().display().to_string();
        let sub_display = sub.canonicalize().unwrap().display().to_string();
        assert!(
            out.contains(&format!(r#""directory":"{sub_display}""#)),
            "{out}"
        );
        assert!(
            out.contains(&format!(r#""worktree":"{repo_display}""#)),
            "{out}"
        );
        assert!(out.contains(&format!("W=[{repo_display}] E=[]")), "{out}");
        // Outside a repo: null + absent mirror, even
        // though the manifest declares the name (the
        // host value, not an inherited one, decides).
        let plain = temp_dir("wtplain");
        write(
            &plain.join("echo.sh"),
            "#!/bin/sh\ncat\necho \"W=[$BOC_CUSTOM_TOOL_WORKTREE]\"\n",
        );
        write(
            &plain.join(".boc/tools/echoer.json"),
            r#"{"description":"Echo","command":["sh","echo.sh"],"env":["BOC_CUSTOM_TOOL_WORKTREE"]}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&plain), &config, None, true);
        let tool = catalog.get("echoer").unwrap().clone();
        std::env::set_var("BOC_CUSTOM_TOOL_WORKTREE", "SPOOFED");
        let out = run_custom_tool(&tool, &plain, &json!({})).await.unwrap();
        std::env::remove_var("BOC_CUSTOM_TOOL_WORKTREE");
        assert!(out.contains(r#""worktree":null"#), "{out}");
        assert!(out.contains("W=[]"), "{out}");
        assert!(!out.contains("SPOOFED"), "{out}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn abort_kills_a_running_tool_and_pre_cancel_spawns_nothing() {
        // Round 382: host-enforced abort — the stop
        // switch kills and reaps a running child
        // promptly (not at its timeout), and a call
        // cancelled before spawn creates no process.
        let root = temp_dir("abort");
        let config = temp_dir("abortcfg");
        write(
            &root.join("slow.sh"),
            "#!/bin/sh\ncat >/dev/null\ntouch STARTED\nsleep 30\n",
        );
        write(
            &root.join(".boc/tools/slow.json"),
            r#"{"description":"Slow","command":["sh","slow.sh"],"timeout_ms":60000}"#,
        );
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        let tool = catalog.get("slow").unwrap().clone();
        // Pre-cancelled: nothing spawns.
        let token = crate::tools::CancelToken::new();
        token.cancel();
        let invocation = ToolInvocationContext {
            cancel_token: Some(token),
            ..Default::default()
        };
        let err = run_custom_tool_with_context(&tool, &root, &json!({}), &invocation)
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("cancelled before it started"), "{err}");
        assert!(!root.join("STARTED").exists());
        // Running: cancel kills it well before the
        // 30 s sleep / 60 s timeout.
        let token = crate::tools::CancelToken::new();
        let invocation = ToolInvocationContext {
            cancel_token: Some(token.clone()),
            ..Default::default()
        };
        let run_root = root.clone();
        let run_tool = tool.clone();
        let handle = tokio::spawn(async move {
            run_custom_tool_with_context(&run_tool, &run_root, &json!({}), &invocation).await
        });
        for _ in 0..200 {
            if root.join("STARTED").exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(root.join("STARTED").exists(), "tool never started");
        token.cancel();
        let err = tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .expect("abort must kill promptly")
            .unwrap()
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("cancelled by the user and was killed"),
            "{err}"
        );
    }

    #[test]
    fn registry_registration_excludes_disabled_and_plan() {
        let root = temp_dir("reg");
        let config = temp_dir("regcfg");
        write(&root.join(".opencode/tools/add.json"), ADD);
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, false);
        let mut registry = ToolRegistry::with_builtins(root.clone());
        assert!(catalog.register_into(&mut registry).is_empty());
        assert!(registry.get("add").is_none());
        let catalog = discover_custom_tools_with_global(Some(&root), &config, None, true);
        assert_eq!(catalog.register_into(&mut registry), vec!["add"]);
        assert!(!registry.is_read_only("add"));
        let plan = registry.definitions_for_mode(crate::types::AgentMode::Plan);
        assert!(!plan.iter().any(|d| d["function"]["name"] == json!("add")));
        // Permission gate default for an unknown/custom tool: ask.
        let gate = crate::permissions::PermissionGate::new();
        assert_eq!(gate.check("add", None), crate::permissions::Decision::Ask);
    }
}
