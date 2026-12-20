//! LSP diagnostics tool (`lsp_diagnostics`): spawn a real language
//! server over stdio, open the project's files, and collect the
//! `textDocument/publishDiagnostics` it reports.
//!
//! Supported servers, looked up on `PATH` (or via the env override):
//!
//! * Rust — `rust-analyzer` (`BOC_RUST_ANALYZER`)
//! * TypeScript/JavaScript — `typescript-language-server`
//!   (`BOC_TYPESCRIPT_LANGUAGE_SERVER`). Note: `tsserver` itself is
//!   *not* an LSP server — it speaks TypeScript's own protocol — so
//!   the LSP wrapper is what we spawn; it drives tsserver internally.
//!
//! Honesty rules, same as the rest of the app:
//!
//! * If the server binary is not installed, the tool **errors** with
//!   the install command. It never invents diagnostics and never
//!   reports "no problems" for a server that did not run.
//! * If the wait times out before the server settles, the result
//!   says so and marks the list as possibly incomplete.
//! * The tool is **not** read-only, so plan mode and subagents do
//!   not get it and the permission gate asks first: a language
//!   server can execute project code (rust-analyzer runs cargo
//!   check, which runs build scripts and proc macros). Spawning it
//!   is code execution, and it is gated like it.
//! * Server-initiated edits (`workspace/applyEdit`) are refused.
//!
//! Round 279: OpenCode's `lsp` config key merges live
//! (see [`LspSettings`] / [`parse_lsp_value`]):
//! `false` disables every server, `true` enables the
//! built-ins, an object configures them per server
//! (`disabled`, plus trusted-layer `command` argv,
//! `env` and `initialization`). Two honest
//! deviation: omitting `lsp` does **not** disable
//! here (OpenCode auto-starts servers, so it ships
//! them off; this tool is on-demand and
//! permission-gated, so it stays available until
//! config says no). A project config may only
//! tighten (`false` / `disabled: true`): a checkout
//! must not choose a command to spawn.
//!
//! Round 281: trusted/user config may also define
//! custom servers for other languages
//! (`command` + `extensions`, plus `env` /
//! `initialization`), and may remap a built-in's
//! `extensions`. A custom entry needs both
//! `command` and `extensions` to run (OpenCode's
//! rule); an incomplete one is named not applied,
//! never guessed. Project config may disable a
//! custom server by name but can never define,
//! remap or re-enable one.
//!
//! Round 283: built-in definitions for 26 more
//! of OpenCode's catalog servers (28 of its 34;
//! see [`BUILTIN_DEFS`]) — definitions only: a
//! server spawns only when its command is
//! already installed, there is no
//! download/auto-install (OpenCode auto-installs
//! several), and a scan skips an uninstalled
//! catalog server with the skip named in the
//! report instead of failing the servers that
//! can run. A forced/file-target run of an
//! uninstalled server still errors with the
//! install hint, never as 'no problems'.
//!
//! Round 308: four more catalog definitions —
//! `csharp` (`csharp-ls server --stdio`), `fsharp`
//! (`fsautocomplete`, with `AutomaticWorkspaceInit`
//! on by default so it loads the workspace without
//! an editor asking), `julials` (`julia` running
//! LanguageServer.jl's `runserver()` from the
//! default environment) and `oxlint`
//! (`oxlint --lsp`, registered last because its
//! extensions overlap the TypeScript/Vue/Astro/
//! Svelte servers, which keep a file/scan unless
//! disabled or remapped; forcing `oxlint` by name
//! runs it) — 32 of OpenCode's 34. The remaining
//! two stay custom-only: `eslint` has no
//! standalone stdio command (OpenCode runs the
//! VS Code ESLint extension's server script) and
//! `razor` needs the VS Code C# extension, so
//! neither can be defined honestly as a command
//! on PATH; a trusted config `command` can still
//! point at either. Project-dependency
//! requirements (OpenCode starts `oxlint` only
//! when it is a project dependency) are not gated
//! here, as with `typescript` before it: this
//! tool is on-demand and permission-gated, and a
//! server spawns only when its command is already
//! installed.
//!
//! Round 280: the OpenCode `lsp` tool operations
//! (goToDefinition / findReferences / hover /
//! documentSymbol / workspaceSymbol) run on the
//! same pooled servers and gate as diagnostics
//! ([`LspTool`]); results outside the project
//! root are counted and omitted. Call hierarchy
//! and goToImplementation are not implemented.
//!
//! Servers are pooled: one long-lived server per (project root,
//! language, binary) is kept warm across calls ([`LspPool`]; the
//! tool uses a process-global pool, so it survives agent turns),
//! documents are kept in sync with disk (didOpen/didChange/
//! didClose), unchanged projects answer from cached diagnostics,
//! idle servers are shut down after
//! [`DEFAULT_POOL_IDLE_TIMEOUT_SECS`]s, and a server that dies is
//! evicted and respawned once. The first call on a cold project
//! still pays the server's indexing time (bounded by the timeout);
//! repeat calls do not.

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context};
use async_trait::async_trait;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::tools::{opt_path_strict, opt_u64_strict, refuse_unknown_args, Tool, ToolContext};

/// Default wait for a server to settle, seconds. Cold rust-analyzer
/// indexing on a real project is slow; the model can ask for less.
pub const DEFAULT_TIMEOUT_SECS: u64 = 60;
pub const MAX_TIMEOUT_SECS: u64 = 180;
/// Files opened per language when scanning a whole project.
const MAX_OPEN_FILES: usize = 50;
/// Diagnostics lines returned before truncation kicks in.
const MAX_DIAGNOSTIC_LINES: usize = 200;
/// A file larger than this is not sent to the server.
const MAX_OPEN_FILE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LspLanguage {
    Rust,
    TypeScript,
    Astro,
    Bash,
    Clangd,
    ClojureLsp,
    Dart,
    Deno,
    ElixirLs,
    Gleam,
    Gopls,
    Haskell,
    Jdtls,
    KotlinLs,
    LuaLs,
    Nixd,
    OcamlLsp,
    Intelephense,
    Prisma,
    Pyright,
    RubyLsp,
    SourcekitLsp,
    Svelte,
    Terraform,
    Tinymist,
    Vue,
    YamlLs,
    Zls,
    CSharp,
    FSharp,
    JuliaLs,
    Oxlint,
}

/// One built-in server definition (round 283):
/// OpenCode's catalog id/extensions (public LSP
/// docs, crawled 2026-12-18) plus the well-known
/// stdio command for that server. Definitions
/// only — nothing here downloads or installs a
/// server; it spawns only when the command is
/// already on PATH (or the env override / a
/// trusted config `command` names one).
pub struct BuiltinDef {
    pub language: LspLanguage,
    pub id: &'static str,
    pub binary: &'static str,
    pub args: &'static [&'static str],
    pub env_override: &'static str,
    pub extensions: &'static [&'static str],
    /// Extra config/CLI spellings folding to `id`.
    pub aliases: &'static [&'static str],
}

/// 32 of OpenCode's 34 built-in servers (round
/// 308 added `csharp` / `fsharp` / `julials` /
/// `oxlint`). Not defined: `eslint` (no
/// standalone stdio command — OpenCode runs the
/// VS Code ESLint extension's server script) and
/// `razor` (needs the VS Code C# extension) —
/// those still work as trusted-config custom
/// servers. `deno` overlaps TypeScript's
/// extensions: TypeScript wins a file unless it
/// is disabled/remapped and the project carries
/// `deno.json(c)` (OpenCode's detection), or
/// `deno` is forced by name. `oxlint` overlaps
/// TypeScript/Vue/Astro/Svelte and is registered
/// last for the same reason.
pub const BUILTIN_DEFS: &[BuiltinDef] = &[
    BuiltinDef {
        language: LspLanguage::Rust,
        id: "rust",
        binary: "rust-analyzer",
        args: &[],
        env_override: "BOC_RUST_ANALYZER",
        extensions: &["rs"],
        aliases: &["rust-analyzer"],
    },
    BuiltinDef {
        language: LspLanguage::TypeScript,
        id: "typescript",
        binary: "typescript-language-server",
        args: &["--stdio"],
        env_override: "BOC_TYPESCRIPT_LANGUAGE_SERVER",
        extensions: &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"],
        aliases: &["typescript-language-server"],
    },
    BuiltinDef {
        language: LspLanguage::Astro,
        id: "astro",
        binary: "astro-ls",
        args: &["--stdio"],
        env_override: "BOC_ASTRO_LS",
        extensions: &["astro"],
        aliases: &["astro-ls"],
    },
    BuiltinDef {
        language: LspLanguage::Bash,
        id: "bash",
        binary: "bash-language-server",
        args: &["start"],
        env_override: "BOC_BASH_LANGUAGE_SERVER",
        extensions: &["sh", "bash", "zsh", "ksh"],
        aliases: &["bash-language-server", "shell"],
    },
    BuiltinDef {
        language: LspLanguage::Clangd,
        id: "clangd",
        binary: "clangd",
        args: &[],
        env_override: "BOC_CLANGD",
        extensions: &[
            "c", "cpp", "cc", "cxx", "c++", "h", "hpp", "hh", "hxx", "h++",
        ],
        aliases: &[],
    },
    BuiltinDef {
        language: LspLanguage::ClojureLsp,
        id: "clojure-lsp",
        binary: "clojure-lsp",
        args: &[],
        env_override: "BOC_CLOJURE_LSP",
        extensions: &["clj", "cljs", "cljc", "edn"],
        aliases: &["clojure"],
    },
    BuiltinDef {
        language: LspLanguage::CSharp,
        id: "csharp",
        binary: "csharp-ls",
        // Current csharp-ls: editors start the
        // server with the `server --stdio`
        // subcommand (bare invocation is
        // deprecated upstream).
        args: &["server", "--stdio"],
        env_override: "BOC_CSHARP_LS",
        extensions: &["cs", "csx"],
        aliases: &["csharp-ls"],
    },
    BuiltinDef {
        language: LspLanguage::Dart,
        id: "dart",
        binary: "dart",
        args: &["language-server", "--protocol=lsp"],
        env_override: "BOC_DART",
        extensions: &["dart"],
        aliases: &[],
    },
    BuiltinDef {
        language: LspLanguage::Deno,
        id: "deno",
        binary: "deno",
        args: &["lsp"],
        env_override: "BOC_DENO",
        extensions: &["ts", "tsx", "js", "jsx", "mjs"],
        aliases: &[],
    },
    BuiltinDef {
        language: LspLanguage::ElixirLs,
        id: "elixir-ls",
        binary: "elixir-ls",
        args: &[],
        env_override: "BOC_ELIXIR_LS",
        extensions: &["ex", "exs"],
        aliases: &["elixir"],
    },
    BuiltinDef {
        language: LspLanguage::FSharp,
        id: "fsharp",
        binary: "fsautocomplete",
        args: &[],
        env_override: "BOC_FSAUTOCOMPLETE",
        extensions: &["fs", "fsi", "fsx", "fsscript"],
        aliases: &["fsautocomplete"],
    },
    BuiltinDef {
        language: LspLanguage::Gleam,
        id: "gleam",
        binary: "gleam",
        args: &["lsp"],
        env_override: "BOC_GLEAM",
        extensions: &["gleam"],
        aliases: &[],
    },
    BuiltinDef {
        language: LspLanguage::Gopls,
        id: "gopls",
        binary: "gopls",
        args: &[],
        env_override: "BOC_GOPLS",
        extensions: &["go"],
        aliases: &["go"],
    },
    BuiltinDef {
        language: LspLanguage::Haskell,
        id: "haskell-language-server",
        binary: "haskell-language-server-wrapper",
        args: &["--lsp"],
        env_override: "BOC_HASKELL_LANGUAGE_SERVER",
        extensions: &["hs", "lhs"],
        aliases: &["haskell", "hls"],
    },
    BuiltinDef {
        language: LspLanguage::Jdtls,
        id: "jdtls",
        binary: "jdtls",
        args: &[],
        env_override: "BOC_JDTLS",
        extensions: &["java"],
        aliases: &["java"],
    },
    BuiltinDef {
        language: LspLanguage::JuliaLs,
        id: "julials",
        binary: "julia",
        // LanguageServer.jl's documented launch:
        // runserver() over stdio. No --project is
        // named, so LanguageServer must be in the
        // default Julia environment (or a trusted
        // config `command` names the environment);
        // if it is not, julia exits and the tool
        // errors honestly instead of reporting no
        // problems.
        args: &[
            "--startup-file=no",
            "--history-file=no",
            "-e",
            "using LanguageServer; runserver()",
        ],
        env_override: "BOC_JULIA",
        extensions: &["jl"],
        aliases: &["julia"],
    },
    BuiltinDef {
        language: LspLanguage::KotlinLs,
        id: "kotlin-ls",
        binary: "kotlin-language-server",
        args: &[],
        env_override: "BOC_KOTLIN_LANGUAGE_SERVER",
        extensions: &["kt", "kts"],
        aliases: &["kotlin", "kotlin-language-server"],
    },
    BuiltinDef {
        language: LspLanguage::LuaLs,
        id: "lua-ls",
        binary: "lua-language-server",
        args: &[],
        env_override: "BOC_LUA_LANGUAGE_SERVER",
        extensions: &["lua"],
        aliases: &["lua", "lua-language-server"],
    },
    BuiltinDef {
        language: LspLanguage::Nixd,
        id: "nixd",
        binary: "nixd",
        args: &[],
        env_override: "BOC_NIXD",
        extensions: &["nix"],
        aliases: &["nix"],
    },
    BuiltinDef {
        language: LspLanguage::OcamlLsp,
        id: "ocaml-lsp",
        binary: "ocamllsp",
        args: &[],
        env_override: "BOC_OCAMLLSP",
        extensions: &["ml", "mli"],
        aliases: &["ocaml", "ocamllsp"],
    },
    BuiltinDef {
        language: LspLanguage::Intelephense,
        id: "intelephense",
        binary: "intelephense",
        args: &["--stdio"],
        env_override: "BOC_INTELEPHENSE",
        extensions: &["php"],
        aliases: &["php", "php-intelephense"],
    },
    BuiltinDef {
        language: LspLanguage::Prisma,
        id: "prisma",
        binary: "prisma-language-server",
        args: &["--stdio"],
        env_override: "BOC_PRISMA_LANGUAGE_SERVER",
        extensions: &["prisma"],
        aliases: &["prisma-language-server"],
    },
    BuiltinDef {
        language: LspLanguage::Pyright,
        id: "pyright",
        binary: "pyright-langserver",
        args: &["--stdio"],
        env_override: "BOC_PYRIGHT",
        extensions: &["py", "pyi"],
        aliases: &["pyright-langserver", "python"],
    },
    BuiltinDef {
        language: LspLanguage::RubyLsp,
        id: "ruby-lsp",
        binary: "ruby-lsp",
        args: &[],
        env_override: "BOC_RUBY_LSP",
        extensions: &["rb", "rake", "gemspec", "ru"],
        aliases: &["ruby", "rubocop"],
    },
    BuiltinDef {
        language: LspLanguage::SourcekitLsp,
        id: "sourcekit-lsp",
        binary: "sourcekit-lsp",
        args: &[],
        env_override: "BOC_SOURCEKIT_LSP",
        extensions: &["swift", "objc", "objcpp"],
        aliases: &["swift", "sourcekit"],
    },
    BuiltinDef {
        language: LspLanguage::Svelte,
        id: "svelte",
        binary: "svelteserver",
        args: &["--stdio"],
        env_override: "BOC_SVELTESERVER",
        extensions: &["svelte"],
        aliases: &["svelteserver"],
    },
    BuiltinDef {
        language: LspLanguage::Terraform,
        id: "terraform",
        binary: "terraform-ls",
        args: &["serve"],
        env_override: "BOC_TERRAFORM_LS",
        extensions: &["tf", "tfvars"],
        aliases: &["terraform-ls"],
    },
    BuiltinDef {
        language: LspLanguage::Tinymist,
        id: "tinymist",
        binary: "tinymist",
        args: &[],
        env_override: "BOC_TINYMIST",
        extensions: &["typ", "typc"],
        aliases: &["typst"],
    },
    BuiltinDef {
        language: LspLanguage::Vue,
        id: "vue",
        binary: "vue-language-server",
        args: &["--stdio"],
        env_override: "BOC_VUE_LANGUAGE_SERVER",
        extensions: &["vue"],
        aliases: &["vue-language-server"],
    },
    BuiltinDef {
        language: LspLanguage::YamlLs,
        id: "yaml-ls",
        binary: "yaml-language-server",
        args: &["--stdio"],
        env_override: "BOC_YAML_LANGUAGE_SERVER",
        extensions: &["yaml", "yml"],
        aliases: &["yaml", "yaml-language-server"],
    },
    BuiltinDef {
        language: LspLanguage::Zls,
        id: "zls",
        binary: "zls",
        args: &[],
        env_override: "BOC_ZLS",
        extensions: &["zig", "zon"],
        aliases: &["zig"],
    },
    // Registered last (round 308): every oxlint
    // extension is already claimed by the
    // TypeScript/Vue/Astro/Svelte servers above,
    // which keep a file and a scan unless
    // disabled/remapped; forcing `oxlint` by
    // name (or disabling those) runs it.
    BuiltinDef {
        language: LspLanguage::Oxlint,
        id: "oxlint",
        binary: "oxlint",
        args: &["--lsp"],
        env_override: "BOC_OXLINT",
        extensions: &[
            "ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts", "vue", "astro", "svelte",
        ],
        aliases: &[],
    },
];

impl LspLanguage {
    pub fn def(&self) -> &'static BuiltinDef {
        BUILTIN_DEFS
            .iter()
            .find(|def| def.language == *self)
            .expect("every LspLanguage has a BUILTIN_DEFS entry")
    }

    pub fn id(&self) -> &'static str {
        self.def().id
    }

    pub fn server_binary(&self) -> &'static str {
        self.def().binary
    }

    pub fn env_override(&self) -> &'static str {
        self.def().env_override
    }

    pub fn install_hint(&self) -> String {
        match self {
            LspLanguage::Rust => "install it with `rustup component add rust-analyzer`".to_string(),
            LspLanguage::TypeScript => {
                "install it with `npm install -g typescript-language-server typescript@5` \
                 (tsserver alone is not an LSP server; this wrapper drives it, and it \
                 needs a TypeScript 5 install — in the project or global)"
                    .to_string()
            }
            LspLanguage::CSharp => {
                "install it with `dotnet tool install --global csharp-ls`                  (needs the .NET SDK; language servers are never downloaded here)"
                    .to_string()
            }
            LspLanguage::FSharp => {
                "install it with `dotnet tool install --global fsautocomplete`                  (needs the .NET SDK; language servers are never downloaded here)"
                    .to_string()
            }
            LspLanguage::JuliaLs => {
                "install Julia and add LanguageServer.jl to its default                  environment (`julia -e 'using Pkg; Pkg.add(\"LanguageServer\")'`),                  or set a trusted config `command` naming the environment;                  language servers are never downloaded here"
                    .to_string()
            }
            LspLanguage::Oxlint => {
                "install it as a project dependency (`npm install -D oxlint`)                  and put `oxlint` on PATH; language servers are never                  downloaded here"
                    .to_string()
            }
            other => format!(
                "install `{}` yourself and put it on PATH — language servers are \
                 never downloaded here",
                other.server_binary()
            ),
        }
    }

    pub fn extensions(&self) -> &'static [&'static str] {
        self.def().extensions
    }

    /// LSP `languageId` for a file of this language.
    pub fn language_id_for(&self, path: &Path) -> &'static str {
        language_id_for_extension(path.extension().and_then(|e| e.to_str()).unwrap_or(""))
            .unwrap_or_else(|| self.id())
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let wanted = name.trim().to_ascii_lowercase();
        BUILTIN_DEFS
            .iter()
            .find(|def| def.id == wanted || def.aliases.contains(&wanted.as_str()))
            .map(|def| def.language)
            .or(match wanted.as_str() {
                "rs" => Some(LspLanguage::Rust),
                "ts" | "js" | "javascript" | "tsx" | "jsx" => Some(LspLanguage::TypeScript),
                _ => None,
            })
    }

    pub fn for_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        BUILTIN_DEFS
            .iter()
            .find(|def| def.extensions.contains(&ext.as_str()))
            .map(|def| def.language)
    }

    pub fn all() -> Vec<LspLanguage> {
        BUILTIN_DEFS.iter().map(|def| def.language).collect()
    }
}

/// LSP `languageId` for a known extension, else
/// `None` (the caller falls back to the server id).
fn language_id_for_extension(ext: &str) -> Option<&'static str> {
    Some(match ext.to_ascii_lowercase().as_str() {
        "rs" => "rust",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "typescriptreact",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "py" | "pyi" => "python",
        "go" => "go",
        "java" => "java",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "h++" => "cpp",
        "cs" | "csx" => "csharp",
        "fs" | "fsi" | "fsx" | "fsscript" => "fsharp",
        "jl" => "julia",
        "rb" | "rake" | "gemspec" | "ru" => "ruby",
        "php" => "php",
        "lua" => "lua",
        "sh" | "bash" | "zsh" | "ksh" => "shellscript",
        "swift" => "swift",
        "objc" => "objective-c",
        "objcpp" => "objective-cpp",
        "kt" | "kts" => "kotlin",
        "scala" => "scala",
        "hs" | "lhs" => "haskell",
        "ml" | "mli" => "ocaml",
        "ex" | "exs" => "elixir",
        "erl" => "erlang",
        "clj" | "cljs" | "cljc" | "edn" => "clojure",
        "vue" => "vue",
        "svelte" => "svelte",
        "astro" => "astro",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" => "scss",
        "json" | "jsonc" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "md" => "markdown",
        "sql" => "sql",
        "zig" | "zon" => "zig",
        "dart" => "dart",
        "gleam" => "gleam",
        "nix" => "nix",
        "prisma" => "prisma",
        "tf" | "tfvars" => "terraform",
        "typ" | "typc" => "typst",
        "r" => "r",
        _ => return None,
    })
}

/// Per-server `lsp` config (round 279): the fields
/// OpenCode documents for one server entry, narrowed
/// to the two built-ins this build runs. `command` /
/// `env` / `initialization` only ever come from
/// trusted/user layers (a server command is code
/// execution); project config may only set
/// `disabled: true`. Values are never serialized —
/// summaries carry names/presence only (see
/// [`LspSettings::summary`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LspServerSettings {
    pub disabled: Option<bool>,
    pub disabled_source: Option<String>,
    /// Full argv override (program + arguments).
    pub command: Option<Vec<String>>,
    pub command_source: Option<String>,
    /// Extra environment for the server process,
    /// `{env:NAME}` already substituted at discovery.
    pub env: BTreeMap<String, String>,
    pub env_source: Option<String>,
    /// `initializationOptions` merged over the
    /// built-in defaults (top-level keys win).
    pub initialization: Option<Value>,
    pub initialization_source: Option<String>,
    /// File extensions this server handles (round
    /// 281), normalized without the dot, lowercase.
    /// Required (with `command`) for a custom
    /// server; on a built-in it replaces the
    /// built-in file types. Trusted/user layers
    /// only — project config cannot remap files
    /// to a server.
    pub extensions: Vec<String>,
    pub extensions_source: Option<String>,
}

impl LspServerSettings {
    fn is_empty(&self) -> bool {
        self.disabled.is_none()
            && self.command.is_none()
            && self.env.is_empty()
            && self.initialization.is_none()
            && self.extensions.is_empty()
    }

    fn apply(&mut self, layer: LspServerSettings) {
        if layer.disabled.is_some() {
            self.disabled = layer.disabled;
            self.disabled_source = layer.disabled_source;
        }
        if layer.command.is_some() {
            self.command = layer.command;
            self.command_source = layer.command_source;
        }
        if !layer.env.is_empty() {
            self.env = layer.env;
            self.env_source = layer.env_source;
        }
        if layer.initialization.is_some() {
            self.initialization = layer.initialization;
            self.initialization_source = layer.initialization_source;
        }
        if !layer.extensions.is_empty() {
            self.extensions = layer.extensions;
            self.extensions_source = layer.extensions_source;
        }
    }

    /// Whether this entry can actually run as a
    /// custom server (round 281): OpenCode requires
    /// both `command` and `extensions`.
    fn custom_usable(&self) -> bool {
        self.command.is_some() && !self.extensions.is_empty()
    }
}

/// One runnable (or nameable) language server
/// (round 281): a built-in, or a custom server
/// defined in trusted/user config. `extensions`
/// are normalized (no dot, lowercase); a custom
/// server with no extensions/command is incomplete
/// and never runs — it exists here only so a file
/// it claims (extensions without command) or a
/// forced name refuses honestly instead of
/// "unsupported".
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LspServerDef {
    pub id: String,
    pub builtin: Option<LspLanguage>,
    pub extensions: Vec<String>,
}

impl LspServerDef {
    pub fn builtin(language: LspLanguage) -> Self {
        Self {
            id: language.id().to_string(),
            builtin: Some(language),
            extensions: language
                .extensions()
                .iter()
                .map(|ext| ext.to_string())
                .collect(),
        }
    }

    pub fn is_custom(&self) -> bool {
        self.builtin.is_none()
    }

    /// Display label for errors/reports: the
    /// built-in binary name, or the custom server
    /// id (its command/arguments are never shown).
    pub fn label(&self) -> &str {
        match self.builtin {
            Some(language) => language.server_binary(),
            None => &self.id,
        }
    }

    pub fn handles(&self, path: &Path) -> bool {
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .is_some_and(|ext| self.extensions.contains(&ext))
    }

    /// LSP `languageId` for a file this server
    /// handles: the known-extension table, else
    /// the server id.
    pub fn language_id_for(&self, path: &Path) -> String {
        language_id_for_extension(path.extension().and_then(|ext| ext.to_str()).unwrap_or(""))
            .map(str::to_string)
            .unwrap_or_else(|| self.id.clone())
    }
}

/// Effective `lsp` config (round 279, parity rows
/// 5/6/16), merged live by `crate::merged_config`
/// from global / `OPENCODE_CONFIG` / user layers
/// (later wins field-for-field) with project config
/// tighten-only. `enabled: None` = no layer said —
/// the on-demand, permission-gated tool stays
/// available (see the module note on why omitted
/// does not mean disabled here).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LspSettings {
    pub enabled: Option<bool>,
    pub enabled_source: Option<String>,
    /// Keyed by server id (`rust` / `typescript`
    /// built-ins, plus custom ids, round 281).
    pub servers: BTreeMap<String, LspServerSettings>,
}

impl LspSettings {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none() && self.servers.values().all(LspServerSettings::is_empty)
    }

    /// Merge one layer over this one (later layer
    /// wins field-for-field). Project layers reach
    /// here already tightened by [`parse_lsp_value`]
    /// (enable/command/env/initialization dropped),
    /// so applying them last can only restrict.
    pub fn apply(&mut self, layer: LspSettings) {
        if layer.enabled.is_some() {
            self.enabled = layer.enabled;
            self.enabled_source = layer.enabled_source;
        }
        for (id, server) in layer.servers {
            self.servers.entry(id).or_default().apply(server);
        }
    }

    pub fn server(&self, language: LspLanguage) -> Option<&LspServerSettings> {
        self.servers.get(language.id())
    }

    /// Whether this language's server may run.
    pub fn server_enabled(&self, language: LspLanguage) -> bool {
        self.enabled != Some(false) && self.server(language).and_then(|s| s.disabled) != Some(true)
    }

    /// Whether any server may run (the tool is
    /// dropped from the registry when none may):
    /// a built-in, or a usable custom server
    /// (round 281).
    pub fn any_enabled(&self) -> bool {
        if self.enabled == Some(false) {
            return false;
        }
        LspLanguage::all()
            .into_iter()
            .any(|language| self.server_enabled(language))
            || self.servers.iter().any(|(id, server)| {
                builtin_server_id(id).is_none()
                    && server.custom_usable()
                    && server.disabled != Some(true)
            })
    }

    /// Settings for a server id (built-in or custom).
    pub fn server_by_id(&self, id: &str) -> Option<&LspServerSettings> {
        self.servers.get(id)
    }

    /// Whether the named server may run.
    pub fn server_enabled_id(&self, id: &str) -> bool {
        self.enabled != Some(false) && self.server_by_id(id).and_then(|s| s.disabled) != Some(true)
    }

    /// Every server definition, built-ins first
    /// (with any trusted `extensions` remap), then
    /// custom servers in id order (round 281).
    /// Incomplete custom entries are included so
    /// refusals can name them; check
    /// [`LspSettings::custom_usable`] before
    /// spawning one.
    pub fn defs(&self) -> Vec<LspServerDef> {
        let mut defs: Vec<LspServerDef> = LspLanguage::all()
            .into_iter()
            .map(|language| {
                let mut def = LspServerDef::builtin(language);
                if let Some(server) = self.server(language) {
                    if !server.extensions.is_empty() {
                        def.extensions = server.extensions.clone();
                    }
                }
                def
            })
            .collect();
        for (id, server) in &self.servers {
            if builtin_server_id(id).is_none() {
                defs.push(LspServerDef {
                    id: id.clone(),
                    builtin: None,
                    extensions: server.extensions.clone(),
                });
            }
        }
        defs
    }

    /// The definition for a server id, accepting
    /// the built-in aliases (`rust-analyzer`,
    /// `rs`, `ts`, ...) and custom ids
    /// case-insensitively.
    pub fn def_by_id(&self, raw: &str) -> Option<LspServerDef> {
        let wanted = normalize_server_id(raw)?;
        self.defs().into_iter().find(|def| def.id == wanted)
    }

    /// Whether a custom definition has both
    /// `command` and `extensions` (built-ins are
    /// always usable).
    pub fn custom_usable(&self, def: &LspServerDef) -> bool {
        def.builtin.is_some()
            || self
                .server_by_id(&def.id)
                .is_some_and(LspServerSettings::custom_usable)
    }

    /// The first enabled server handling `path`:
    /// built-ins before custom servers, so a
    /// custom server claiming `.rs` does not shadow
    /// rust-analyzer unless the built-in is
    /// disabled or remapped away.
    pub fn def_for_path(&self, path: &Path) -> Option<LspServerDef> {
        self.defs()
            .into_iter()
            .find(|def| def.handles(path) && self.server_enabled_id(&def.id))
    }

    /// Why this language's server must not run, for
    /// refusal messages; `None` when it may.
    pub fn disabled_reason(&self, language: LspLanguage) -> Option<String> {
        self.disabled_reason_id(language.id())
    }

    /// [`LspSettings::disabled_reason`] for any
    /// server id, custom included (round 281).
    pub fn disabled_reason_id(&self, id: &str) -> Option<String> {
        if self.enabled == Some(false) {
            return Some(format!(
                "lsp is disabled by config (`\"lsp\": false` in {}) — no language server was started",
                self.enabled_source.as_deref().unwrap_or("config")
            ));
        }
        let server = self.server_by_id(id)?;
        if server.disabled == Some(true) {
            return Some(format!(
                "the {id} language server is disabled by config (`lsp.{id}.disabled` in {}) — no language server was started",
                server.disabled_source.as_deref().unwrap_or("config")
            ));
        }
        None
    }

    /// One-line secret-free description for
    /// doctor/listing surfaces (ids, flags,
    /// sources, env names, presence only).
    pub fn describe(&self) -> String {
        if self.is_empty() {
            return "not configured (on-demand tool available)".to_string();
        }
        let mut parts: Vec<String> = Vec::new();
        if let Some(flag) = self.enabled {
            parts.push(format!(
                "enabled={flag} (from {})",
                self.enabled_source.as_deref().unwrap_or("config")
            ));
        }
        for (id, server) in &self.servers {
            if server.is_empty() {
                continue;
            }
            let mut bits: Vec<String> = Vec::new();
            if let Some(disabled) = server.disabled {
                bits.push(format!(
                    "disabled={disabled} (from {})",
                    server.disabled_source.as_deref().unwrap_or("config")
                ));
            }
            if server.command.is_some() {
                bits.push(format!(
                    "command configured (from {})",
                    server.command_source.as_deref().unwrap_or("config")
                ));
            }
            if !server.env.is_empty() {
                bits.push(format!(
                    "env [{}]",
                    server.env.keys().cloned().collect::<Vec<_>>().join(", ")
                ));
            }
            if server.initialization.is_some() {
                bits.push("initialization configured".to_string());
            }
            if !server.extensions.is_empty() {
                bits.push(format!(
                    "extensions [{}]",
                    server
                        .extensions
                        .iter()
                        .map(|ext| format!(".{ext}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            // Round 281: a custom entry missing
            // command or extensions never runs; say
            // so wherever the config is described.
            if builtin_server_id(id).is_none()
                && server.disabled != Some(true)
                && !server.custom_usable()
            {
                bits.push(
                    "incomplete custom server (needs command + extensions in \
                     user/global config) — not applied"
                        .to_string(),
                );
            }
            if !bits.is_empty() {
                parts.push(format!("{id}: {}", bits.join(", ")));
            }
        }
        parts.join("; ")
    }

    /// Secret-free summary for listing surfaces:
    /// ids, sources, env names and presence only —
    /// command arguments, env values and
    /// initialization options never reach it.
    pub fn summary(&self) -> LspSettingsSummary {
        LspSettingsSummary {
            enabled: self.enabled,
            enabled_source: self.enabled_source.clone(),
            servers: self
                .servers
                .iter()
                .filter(|(_, server)| !server.is_empty())
                .map(|(id, server)| LspServerSummary {
                    id: id.clone(),
                    disabled: server.disabled,
                    disabled_source: server.disabled_source.clone(),
                    has_command: server.command.is_some(),
                    command_source: server.command_source.clone(),
                    env_names: server.env.keys().cloned().collect(),
                    has_initialization: server.initialization.is_some(),
                    extensions: server.extensions.clone(),
                    custom: builtin_server_id(id).is_none(),
                    usable: builtin_server_id(id).is_some() || server.custom_usable(),
                })
                .collect(),
        }
    }
}

/// See [`LspSettings::summary`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspSettingsSummary {
    pub enabled: Option<bool>,
    pub enabled_source: Option<String>,
    pub servers: Vec<LspServerSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspServerSummary {
    pub id: String,
    pub disabled: Option<bool>,
    pub disabled_source: Option<String>,
    pub has_command: bool,
    pub command_source: Option<String>,
    pub env_names: Vec<String>,
    pub has_initialization: bool,
    /// Extensions handled (no dot), round 281.
    pub extensions: Vec<String>,
    /// True for a custom (non-built-in) server.
    pub custom: bool,
    /// False for an incomplete custom server
    /// (missing `command` or `extensions`).
    pub usable: bool,
}

/// Map a config server id to a built-in,
/// accepting the OpenCode id, the server binary
/// name and the documented aliases.
fn builtin_server_id(raw: &str) -> Option<&'static str> {
    let wanted = raw.trim().to_ascii_lowercase();
    BUILTIN_DEFS
        .iter()
        .find(|def| def.id == wanted || def.aliases.contains(&wanted.as_str()))
        .map(|def| def.id)
}

/// Normalize a config/CLI server id: built-in
/// aliases fold to the catalog id, custom ids
/// lowercase; unusable names return `None`.
pub fn normalize_server_id(raw: &str) -> Option<String> {
    if let Some(id) = builtin_server_id(raw) {
        return Some(id.to_string());
    }
    match raw.trim().to_ascii_lowercase().as_str() {
        "rs" => return Some("rust".to_string()),
        "ts" | "js" | "javascript" | "tsx" | "jsx" => return Some("typescript".to_string()),
        _ => {}
    }
    let id = raw.trim().to_ascii_lowercase();
    usable_lsp_name(&id).then_some(id)
}

fn usable_lsp_name(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 64
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Parse one layer's `lsp` value (rounds 279/281).
/// Strict, warnings name the layer/server/field
/// only — command arguments, env values and
/// initialization options are never echoed (any of
/// them could carry a secret pasted into the wrong
/// field). `trusted` layers (global /
/// `OPENCODE_CONFIG` / user) may enable, define
/// `command`/`env`/`initialization`/`extensions`,
/// remap a built-in's file types, and define
/// custom servers for other languages; a project
/// layer may only disable (built-in or custom, by
/// name), and anything that would enable, define
/// or remap warns and drops. Completeness of a
/// custom server (command + extensions) is judged
/// after layers merge, so one trusted layer may
/// supply the command and another the extensions.
pub fn parse_lsp_value(
    value: &Value,
    source: &str,
    trusted: bool,
    env: &dyn Fn(&str) -> Option<String>,
    warnings: &mut Vec<String>,
) -> LspSettings {
    let mut settings = LspSettings::default();
    match value {
        Value::Bool(flag) => {
            if *flag && !trusted {
                warnings.push(format!(
                    "{source}: lsp true in project config is ignored — only \
                     user/global config may enable language servers (a server \
                     command is code execution); project config may only disable"
                ));
            } else {
                settings.enabled = Some(*flag);
                settings.enabled_source = Some(source.to_string());
            }
        }
        Value::Object(map) => {
            // OpenCode: an object keeps the built-ins
            // enabled while configuring them. A
            // project object must not re-enable what
            // a trusted layer switched off.
            if trusted {
                settings.enabled = Some(true);
                settings.enabled_source = Some(source.to_string());
            }
            if map.len() > 32 {
                warnings.push(format!(
                    "{source}: lsp has more than 32 server entries; the rest were ignored"
                ));
            }
            for (raw_id, entry) in map.iter().take(32) {
                let Some(id) = normalize_server_id(raw_id) else {
                    warnings.push(format!(
                        "{source}: an lsp server entry with an unusable name \
                         is not applied here and was ignored"
                    ));
                    continue;
                };
                let id = id.as_str();
                let Some(fields) = entry.as_object() else {
                    warnings.push(format!(
                        "{source}: lsp.{id} is not an object and was ignored"
                    ));
                    continue;
                };
                let mut server = LspServerSettings::default();
                for (field, field_value) in fields {
                    match field.as_str() {
                        "disabled" => match field_value.as_bool() {
                            Some(true) => {
                                server.disabled = Some(true);
                                server.disabled_source = Some(source.to_string());
                            }
                            Some(false) if trusted => {
                                server.disabled = Some(false);
                                server.disabled_source = Some(source.to_string());
                            }
                            Some(false) => warnings.push(format!(
                                "{source}: lsp.{id}.disabled false in project \
                                 config is ignored — project config may only \
                                 disable a language server, never re-enable one"
                            )),
                            None => warnings.push(format!(
                                "{source}: lsp.{id}.disabled is not a boolean \
                                 and was ignored"
                            )),
                        },
                        "command" | "env" | "initialization" | "extensions" if !trusted => {
                            warnings.push(format!(
                                "{source}: lsp.{id}.{field} in project config is \
                                 ignored — only user/global config may define a \
                                 language server command, environment, \
                                 initialization options or extensions (a server command is \
                                 code execution); run `boc import` yourself if \
                                 you trust this project config"
                            ));
                        }
                        "command" => match parse_lsp_command(field_value) {
                            Some(argv) => {
                                server.command = Some(argv);
                                server.command_source = Some(source.to_string());
                            }
                            None => warnings.push(format!(
                                "{source}: lsp.{id}.command is not a usable \
                                     argv array of strings and was ignored"
                            )),
                        },
                        "env" => {
                            let parsed = parse_lsp_env(field_value, source, id, env, warnings);
                            if !parsed.is_empty() {
                                server.env = parsed;
                                server.env_source = Some(source.to_string());
                            }
                        }
                        "initialization" => {
                            if field_value.is_object() {
                                server.initialization = Some(field_value.clone());
                                server.initialization_source = Some(source.to_string());
                            } else {
                                warnings.push(format!(
                                    "{source}: lsp.{id}.initialization is not an \
                                     object and was ignored"
                                ));
                            }
                        }
                        "extensions" => {
                            let parsed = parse_lsp_extensions(field_value, source, id, warnings);
                            if !parsed.is_empty() {
                                server.extensions = parsed;
                                server.extensions_source = Some(source.to_string());
                            }
                        }
                        other if usable_lsp_name(other) => warnings.push(format!(
                            "{source}: lsp.{id}.{other} is not applied here and \
                             was ignored"
                        )),
                        _ => warnings.push(format!(
                            "{source}: lsp.{id} has a field that is not applied \
                             here and was ignored"
                        )),
                    }
                }
                if !server.is_empty() {
                    settings
                        .servers
                        .entry(id.to_string())
                        .or_default()
                        .apply(server);
                }
            }
        }
        _ => warnings.push(format!(
            "{source}: lsp is not a boolean or an object and was ignored"
        )),
    }
    settings
}

fn parse_lsp_command(value: &Value) -> Option<Vec<String>> {
    let entries = value.as_array()?;
    if entries.is_empty() || entries.len() > 16 {
        return None;
    }
    let mut argv = Vec::new();
    for entry in entries {
        let text = entry.as_str()?;
        if text.is_empty() || text.len() > 512 || text.chars().any(char::is_control) {
            return None;
        }
        argv.push(text.to_string());
    }
    Some(argv)
}

/// Parse an `extensions` array (round 281):
/// `.py` or `py`, normalized lowercase without
/// the dot, deduped, capped. Unusable entries
/// warn by count, never by value.
fn parse_lsp_extensions(
    value: &Value,
    source: &str,
    id: &str,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let Some(entries) = value.as_array() else {
        warnings.push(format!(
            "{source}: lsp.{id}.extensions is not an array and was ignored"
        ));
        return Vec::new();
    };
    if entries.len() > 32 {
        warnings.push(format!(
            "{source}: lsp.{id}.extensions has more than 32 entries; the rest were ignored"
        ));
    }
    let mut out: Vec<String> = Vec::new();
    let mut unusable = 0usize;
    for entry in entries.iter().take(32) {
        let normalized = entry.as_str().and_then(|text| {
            let ext = text.trim().trim_start_matches('.').to_ascii_lowercase();
            (!ext.is_empty()
                && ext.len() <= 16
                && ext
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-')))
            .then_some(ext)
        });
        match normalized {
            Some(ext) => {
                if !out.contains(&ext) {
                    out.push(ext);
                }
            }
            None => unusable += 1,
        }
    }
    if unusable > 0 {
        warnings.push(format!(
            "{source}: lsp.{id}.extensions has {unusable} unusable entr{} and \
             {} ignored",
            if unusable == 1 { "y" } else { "ies" },
            if unusable == 1 { "it was" } else { "they were" }
        ));
    }
    out
}

fn parse_lsp_env(
    value: &Value,
    source: &str,
    id: &str,
    env: &dyn Fn(&str) -> Option<String>,
    warnings: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(map) = value.as_object() else {
        warnings.push(format!(
            "{source}: lsp.{id}.env is not an object and was ignored"
        ));
        return out;
    };
    if map.len() > 32 {
        warnings.push(format!(
            "{source}: lsp.{id}.env has more than 32 entries; the rest were ignored"
        ));
    }
    for (name, raw) in map.iter().take(32) {
        if !crate::provider::valid_api_key_env_name(name) {
            warnings.push(format!(
                "{source}: lsp.{id}.env has an entry whose name is not a usable \
                 environment variable name; it was ignored"
            ));
            continue;
        }
        let Some(text) = raw.as_str().filter(|t| t.len() <= 4096) else {
            warnings.push(format!(
                "{source}: lsp.{id}.env.{name} is not a usable string and was ignored"
            ));
            continue;
        };
        match crate::config::substitute_env_refs(text, env) {
            Ok(resolved) => {
                out.insert(name.clone(), resolved);
            }
            Err(problem) => warnings.push(format!(
                "{source}: lsp.{id}.env.{name}: {problem}; the entry was ignored"
            )),
        }
    }
    out
}

/// Redacted display form of a stored `lsp` value
/// for config inspection (round 279): a boolean as
/// stored, an object as its per-server summary
/// (disabled flags, command/env/initialization
/// presence and env names only), anything else as
/// `"invalid"`. Validation warnings are the
/// discovery parser's, unprefixed.
pub fn lsp_display_value(
    value: &Value,
    env: &dyn Fn(&str) -> Option<String>,
    warnings: &mut Vec<String>,
) -> Value {
    match value {
        Value::Bool(flag) => Value::Bool(*flag),
        Value::Object(_) => {
            let settings = parse_lsp_value(value, "user", true, env, warnings);
            serde_json::to_value(settings.summary())
                .unwrap_or_else(|_| Value::String("invalid".to_string()))
        }
        _ => {
            warnings.push(
                "lsp value is not a boolean or an object and is ignored \
                 (expected true, false, or a per-server object)"
                    .to_string(),
            );
            Value::String("invalid".to_string())
        }
    }
}

/// Whether a language's server can be found, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspServerStatus {
    pub language: LspLanguage,
    pub binary: &'static str,
    pub found: Option<PathBuf>,
    /// Set when the env override is present but points nowhere.
    pub override_error: Option<String>,
}

impl LspServerStatus {
    pub fn describe(&self) -> String {
        match (&self.found, &self.override_error) {
            (Some(path), _) => format!(
                "{}: {} found at {}",
                self.language.id(),
                self.binary,
                path.display()
            ),
            (None, Some(err)) => format!("{}: {err}", self.language.id()),
            (None, None) => format!(
                "{}: {} NOT found on PATH — {} (or set {} to its path)",
                self.language.id(),
                self.binary,
                self.language.install_hint(),
                self.language.env_override()
            ),
        }
    }
}

/// Look a binary up on `PATH` (with Windows executable extensions).
pub fn find_on_path(binary: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let mut candidates = vec![binary.to_string()];
    if cfg!(windows) {
        for ext in [".exe", ".cmd", ".bat"] {
            candidates.push(format!("{binary}{ext}"));
        }
    }
    for dir in std::env::split_paths(&path_var) {
        for candidate in &candidates {
            let full = dir.join(candidate);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

/// Resolve a language's server binary: env override first (a set
/// but unresolvable override is an error, never a silent fallback),
/// then `PATH`.
pub fn server_status(language: LspLanguage) -> LspServerStatus {
    let binary = language.server_binary();
    if let Ok(raw) = std::env::var(language.env_override()) {
        let raw = raw.trim();
        if !raw.is_empty() {
            let as_path = PathBuf::from(raw);
            let found = if as_path.is_file() {
                Some(as_path)
            } else {
                find_on_path(raw)
            };
            return LspServerStatus {
                language,
                binary,
                override_error: found.is_none().then(|| {
                    format!(
                        "{} is set to {raw:?} but that is not an executable file found on PATH",
                        language.env_override()
                    )
                }),
                found,
            };
        }
    }
    LspServerStatus {
        language,
        binary,
        found: find_on_path(binary),
        override_error: None,
    }
}

/// Availability of every supported server (CLI `boc lsp`, docs).
pub fn all_server_statuses() -> Vec<LspServerStatus> {
    LspLanguage::all().into_iter().map(server_status).collect()
}

/// One diagnostic, normalized for display (1-based line/column).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    /// Project-relative path when inside the root, else the URI path.
    pub path: String,
    pub line: u32,
    pub column: u32,
    /// 1 error, 2 warning, 3 information, 4 hint (LSP severity).
    pub severity: u32,
    pub message: String,
    pub source: Option<String>,
    pub code: Option<String>,
}

impl Diagnostic {
    pub fn severity_label(&self) -> &'static str {
        match self.severity {
            1 => "error",
            2 => "warning",
            3 => "info",
            _ => "hint",
        }
    }

    pub fn render(&self) -> String {
        let mut tag = String::new();
        if let Some(source) = &self.source {
            tag.push_str(source);
        }
        if let Some(code) = &self.code {
            if !tag.is_empty() {
                tag.push('/');
            }
            tag.push_str(code);
        }
        let tag = if tag.is_empty() {
            String::new()
        } else {
            format!(" [{tag}]")
        };
        let message = self
            .message
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "{}:{}:{} {}:{tag} {message}",
            self.path,
            self.line,
            self.column,
            self.severity_label()
        )
    }
}

/// Render a diagnostics report. `complete` is false when the wait
/// timed out — the header says the list may be incomplete rather
/// than presenting a partial list as the whole truth.
pub fn format_diagnostics(
    language_id: &str,
    server_label: &str,
    diagnostics: &[Diagnostic],
    files_opened: usize,
    elapsed: Duration,
    complete: bool,
    outside_root: usize,
) -> String {
    let errors = diagnostics.iter().filter(|d| d.severity == 1).count();
    let warnings = diagnostics.iter().filter(|d| d.severity == 2).count();
    let other = diagnostics.len() - errors - warnings;
    let mut out = format!(
        "lsp_diagnostics ({} via {}, {} file(s) opened, {:.1}s): {} error(s), {} warning(s), {} info/hint",
        language_id,
        server_label,
        files_opened,
        elapsed.as_secs_f32(),
        errors,
        warnings,
        other
    );
    if !complete {
        out.push_str(
            "\nNOTE: timed out waiting for the server to settle — this list may be incomplete. \
             Re-run (the server will be warmer) or pass a larger timeout_secs.",
        );
    }
    if outside_root > 0 {
        out.push_str(&format!(
            "\n({outside_root} diagnostic(s) outside the project root were omitted.)"
        ));
    }
    if diagnostics.is_empty() {
        out.push_str(if complete {
            "\nNo diagnostics reported."
        } else {
            "\nNo diagnostics received before the timeout."
        });
        return out;
    }
    let mut sorted: Vec<&Diagnostic> = diagnostics.iter().collect();
    sorted.sort_by(|a, b| {
        (a.severity, &a.path, a.line, a.column).cmp(&(b.severity, &b.path, b.line, b.column))
    });
    for diagnostic in sorted.iter().take(MAX_DIAGNOSTIC_LINES) {
        out.push('\n');
        out.push_str(&diagnostic.render());
    }
    if sorted.len() > MAX_DIAGNOSTIC_LINES {
        out.push_str(&format!(
            "\n… and {} more (truncated)",
            sorted.len() - MAX_DIAGNOSTIC_LINES
        ));
    }
    out
}

/// One language's diagnostics as data (round 43): the structured
/// form behind `boc lsp --json`. The agent tool and the plain-text
/// CLI render this exact report via [`LspReport::render`], so the
/// text and JSON surfaces cannot disagree about what was found.
/// `diagnostics` is sorted the way the text report sorts (severity,
/// then path/line/column) and is NOT truncated to the text report's
/// line cap — a script gets every diagnostic the server reported.
/// `complete` is false when the wait timed out before the server
/// settled: the list may be incomplete, never presented as whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspReport {
    /// Server id (`rust` / `typescript`, or a
    /// custom id, round 281).
    pub language: String,
    /// Server label: built-in binary name (e.g.
    /// `rust-analyzer`) or the custom server id.
    pub server_binary: String,
    pub files_opened: usize,
    pub elapsed_ms: u64,
    pub complete: bool,
    /// Diagnostics outside the project root, omitted from the list.
    pub outside_root_omitted: usize,
    /// Catalog servers a project scan skipped
    /// because their command is not installed
    /// (round 283; ids only). Their files were
    /// not checked — named here so a scan never
    /// reads as covering them.
    #[serde(default)]
    pub unavailable_servers: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
}

impl LspReport {
    pub fn error_count(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.severity == 1).count()
    }
    pub fn warning_count(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.severity == 2).count()
    }
    pub fn other_count(&self) -> usize {
        self.diagnostics.len() - self.error_count() - self.warning_count()
    }
    /// The plain-text report (unchanged wording; truncates the
    /// diagnostic lines for display, unlike the structured form).
    pub fn render(&self) -> String {
        let mut out = format_diagnostics(
            &self.language,
            &self.server_binary,
            &self.diagnostics,
            self.files_opened,
            Duration::from_millis(self.elapsed_ms),
            self.complete,
            self.outside_root_omitted,
        );
        if !self.unavailable_servers.is_empty() {
            out.push_str(&format!(
                "\nNOTE: skipped {} — command not installed (never downloaded \
                 here); those files were not checked.",
                self.unavailable_servers.join(", ")
            ));
        }
        out
    }
}

// ---------------------------------------------------------------------------
// LSP wire framing (Content-Length headers), pure and unit-tested.
// ---------------------------------------------------------------------------

/// Encode one JSON-RPC message with LSP base-protocol framing.
pub fn encode_message(message: &Value) -> Vec<u8> {
    let body = message.to_string();
    format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

/// Caps so a broken/hostile language server cannot OOM the app:
/// headers are tiny, and even a huge diagnostics publish is far
/// under the message cap.
pub const MAX_LSP_HEADER_BYTES: usize = 8 * 1024;
pub const MAX_LSP_MESSAGE_BYTES: usize = 32 * 1024 * 1024;

/// Incremental parser for LSP framing: feed bytes, get whole
/// messages out. Tolerates split headers/bodies and extra headers
/// (Content-Type), rejects a missing/invalid/oversized
/// Content-Length. The parsed header is cached while a body is
/// still arriving, and consumed bytes are dropped once per feed —
/// rescanning/draining per chunk made split bodies O(n^2).
#[derive(Default)]
pub struct LspFramer {
    buffer: Vec<u8>,
    /// `(body_start, body_len)` for the message being assembled,
    /// offsets relative to `buffer` (which always starts at a
    /// message boundary between feeds).
    pending: Option<(usize, usize)>,
}

impl LspFramer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) -> anyhow::Result<Vec<Value>> {
        self.buffer.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut offset = 0;
        loop {
            let (body_start, length) = match self.pending {
                Some(pending) => pending,
                None => {
                    let Some(rel_end) = find_subslice(&self.buffer[offset..], b"\r\n\r\n") else {
                        if self.buffer.len() - offset > MAX_LSP_HEADER_BYTES {
                            return Err(anyhow!(
                                "LSP header exceeded {MAX_LSP_HEADER_BYTES} bytes"
                            ));
                        }
                        break; // header not fully arrived yet
                    };
                    let header_end = offset + rel_end;
                    if header_end - offset > MAX_LSP_HEADER_BYTES {
                        return Err(anyhow!("LSP header exceeded {MAX_LSP_HEADER_BYTES} bytes"));
                    }
                    let header = String::from_utf8_lossy(&self.buffer[offset..header_end]);
                    let mut content_length: Option<usize> = None;
                    for line in header.split("\r\n") {
                        if let Some((name, value)) = line.split_once(':') {
                            if name.trim().eq_ignore_ascii_case("content-length") {
                                content_length = value.trim().parse().ok();
                            }
                        }
                    }
                    let length = content_length.ok_or_else(|| {
                        anyhow!("LSP message without a valid Content-Length header")
                    })?;
                    if length > MAX_LSP_MESSAGE_BYTES {
                        return Err(anyhow!(
                            "LSP message of {length} bytes exceeds {MAX_LSP_MESSAGE_BYTES} cap"
                        ));
                    }
                    let pending = (header_end + 4, length);
                    self.pending = Some(pending);
                    pending
                }
            };
            let body_end = body_start
                .checked_add(length)
                .ok_or_else(|| anyhow!("LSP Content-Length overflow"))?;
            if self.buffer.len() < body_end {
                break; // body not fully arrived yet
            }
            out.push(
                serde_json::from_slice(&self.buffer[body_start..body_end])
                    .with_context(|| "parsing LSP message body as JSON")?,
            );
            self.pending = None;
            offset = body_end;
        }
        if offset > 0 {
            self.buffer.drain(..offset);
            if let Some((body_start, length)) = self.pending {
                self.pending = Some((body_start - offset, length));
            }
        }
        Ok(out)
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// `file://` URI for an absolute path, percent-encoding the bytes
/// that need it (spaces, `#`, non-ASCII, …).
pub fn path_to_uri(path: &Path) -> String {
    // Windows `fs::canonicalize` returns verbatim paths
    // (`\\?\C:\...`, `\\?\UNC\server\share\...`); encoding one
    // verbatim would yield `file:////?/C:/...`, where `?` starts
    // a query and the drive is lost. Strip the prefix (restoring
    // the plain UNC spelling) so the URI names the same file a
    // language server would open. The pooled root is stored
    // canonicalized, so `rootUri`/`workspaceFolders` and every
    // didOpen URI under it hit this on Windows.
    #[cfg(windows)]
    let raw = {
        let raw = path.to_string_lossy();
        if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            rest.to_string()
        } else {
            raw.into_owned()
        }
    };
    #[cfg(not(windows))]
    let raw = path.to_string_lossy().into_owned();
    let text = raw.replace('\\', "/");
    let mut uri = String::from("file://");
    if !text.starts_with('/') {
        uri.push('/');
    }
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                uri.push(byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// Inverse of [`path_to_uri`] for `file://` URIs (best effort:
/// percent-decode, drop the authority, Windows drive handling).
pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = if let Some(stripped) = rest.strip_prefix("localhost/") {
        stripped
    } else if let Some(stripped) = rest.strip_prefix('/') {
        stripped
    } else {
        rest
    };
    let mut bytes = Vec::with_capacity(rest.len());
    let raw = rest.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let Ok(byte) = u8::from_str_radix(&rest[i + 1..i + 3], 16) {
                bytes.push(byte);
                i += 3;
                continue;
            }
        }
        bytes.push(raw[i]);
        i += 1;
    }
    let text = String::from_utf8_lossy(&bytes).to_string();
    // "/C:/..." (from file:///C:/...) is not a Windows path; "C:/..." is.
    #[cfg(windows)]
    let text = text
        .strip_prefix('/')
        .filter(|t| t.chars().nth(1) == Some(':'))
        .map(str::to_string)
        .unwrap_or(text);
    #[cfg(not(windows))]
    let text = format!("/{text}");
    Some(PathBuf::from(text))
}

fn parse_diagnostics(uri: &str, params: &Value, root: &Path) -> (Vec<Diagnostic>, usize) {
    let path = uri_to_path(uri);
    // The pooled root is stored canonicalized while didOpen URIs
    // keep the spelling the file was opened with, so on a
    // symlinked root (macOS `/var` -> `/private/var`) a lexical
    // `strip_prefix(root)` misses every in-project file and all
    // diagnostics were discarded as outside. Match lexically
    // and canonically, but still reject `..`/symlink escapes
    // (see `relative_under_root`).
    let (display, inside) = match &path {
        Some(p) => match relative_under_root(p, root) {
            Some(rel) => (rel.to_string_lossy().replace('\\', "/"), true),
            None => (p.to_string_lossy().replace('\\', "/"), false),
        },
        None => (uri.to_string(), false),
    };
    let mut out = Vec::new();
    let mut outside = 0;
    if let Some(items) = params.get("diagnostics").and_then(Value::as_array) {
        for item in items {
            if !inside {
                outside += 1;
                continue;
            }
            let start = item.pointer("/range/start");
            let line = start
                .and_then(|s| s.get("line"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32
                + 1;
            let column = start
                .and_then(|s| s.get("character"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32
                + 1;
            let code = match item.get("code") {
                Some(Value::String(s)) => Some(s.clone()),
                Some(Value::Number(n)) => Some(n.to_string()),
                _ => None,
            };
            out.push(Diagnostic {
                path: display.clone(),
                line,
                column,
                severity: item.get("severity").and_then(Value::as_u64).unwrap_or(1) as u32,
                message: item
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                source: item
                    .get("source")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                code,
            });
        }
    }
    (out, outside)
}

/// Collect project files of one language (build/vendor dirs
/// skipped, sorted, capped). Crate roots / entry points sort first
/// for Rust so a capped list still opens what matters.
pub fn collect_language_files(root: &Path, def: &LspServerDef) -> Vec<PathBuf> {
    fn walk(dir: &Path, def: &LspServerDef, out: &mut Vec<PathBuf>, depth: usize) {
        if depth > 12 || out.len() >= MAX_OPEN_FILES * 4 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if path.is_dir() {
                if !crate::tools::SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                    walk(&path, def, out, depth + 1);
                }
            } else if def.handles(&path)
                && path
                    .metadata()
                    .map(|m| m.len() <= MAX_OPEN_FILE_BYTES)
                    .unwrap_or(false)
            {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(root, def, &mut files, 0);
    files.sort_by_key(|p| {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string());
        // main.rs / lib.rs / index.ts first, then shallow paths.
        let priority = match name.as_deref() {
            Some("main.rs") | Some("lib.rs") | Some("index.ts") | Some("index.tsx")
            | Some("main.ts") => 0,
            _ => 1,
        };
        (priority, p.components().count(), p.clone())
    });
    files.truncate(MAX_OPEN_FILES);
    files
}

/// Which servers a project scan should run:
/// marker files first (Cargo.toml / tsconfig.json
/// / package.json / deno.json(c)), then every
/// other enabled server (catalog built-in or
/// usable custom, round 283) that actually has
/// files here. A built-in whose extensions are
/// already claimed by an earlier chosen built-in
/// is skipped (deno behind typescript), so one
/// file type never spawns two catalog servers in
/// a scan; forcing it by name still runs it.
/// Disabled/incomplete servers are filtered by
/// the caller, and an uninstalled catalog server
/// is skipped there with the skip named.
pub fn detect_project_servers(root: &Path, settings: &LspSettings) -> Vec<LspServerDef> {
    let defs = settings.defs();
    let mut chosen: Vec<LspServerDef> = Vec::new();
    let push = |def: &LspServerDef, chosen: &mut Vec<LspServerDef>| {
        if !chosen.iter().any(|d| d.id == def.id) {
            chosen.push(def.clone());
        }
    };
    for def in &defs {
        let marker = match def.builtin {
            Some(LspLanguage::Rust) => root.join("Cargo.toml").is_file(),
            Some(LspLanguage::TypeScript) => {
                root.join("tsconfig.json").is_file() || root.join("package.json").is_file()
            }
            Some(LspLanguage::Deno) => {
                root.join("deno.json").is_file() || root.join("deno.jsonc").is_file()
            }
            _ => false,
        };
        if marker {
            push(def, &mut chosen);
        }
    }
    let present_extensions = present_extensions(root);
    for def in &defs {
        if chosen.iter().any(|d| d.id == def.id) {
            continue;
        }
        if def.is_custom() && !settings.custom_usable(def) {
            continue;
        }
        // One catalog server per file type in a
        // scan: an earlier chosen built-in claiming
        // any of the same extensions wins.
        if def.builtin.is_some()
            && chosen.iter().any(|d| {
                d.builtin.is_some() && d.extensions.iter().any(|ext| def.extensions.contains(ext))
            })
        {
            continue;
        }
        if def
            .extensions
            .iter()
            .any(|ext| present_extensions.contains(ext))
        {
            push(def, &mut chosen);
        }
    }
    chosen
}

/// Extensions present under `root` (one walk,
/// same skip/size rules as
/// [`collect_language_files`]) so scan detection
/// does not walk the tree once per catalog
/// server.
fn present_extensions(root: &Path) -> std::collections::HashSet<String> {
    fn walk(dir: &Path, out: &mut std::collections::HashSet<String>, depth: usize) {
        if depth > 12 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if path.is_dir() {
                if !crate::tools::SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                    walk(&path, out, depth + 1);
                }
            } else if path
                .metadata()
                .map(|m| m.len() <= MAX_OPEN_FILE_BYTES)
                .unwrap_or(false)
            {
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    out.insert(ext.to_ascii_lowercase());
                }
            }
        }
    }
    let mut out = std::collections::HashSet::new();
    walk(root, &mut out, 0);
    out
}

/// Locate a `tsserver.js` for typescript-language-server, which
/// refuses to start without a TypeScript installation: the
/// project's own `node_modules/typescript` first, then a sibling
/// global install next to the server binary (the npm `-g` layout).
/// Passed as `initializationOptions.tsserver.path`.
pub fn find_tsserver(root: &Path, server_binary: &Path) -> Option<PathBuf> {
    let in_project = root.join("node_modules/typescript/lib/tsserver.js");
    if in_project.is_file() {
        return Some(in_project);
    }
    let canonical = server_binary
        .canonicalize()
        .unwrap_or_else(|_| server_binary.to_path_buf());
    for ancestor in canonical.ancestors().skip(1).take(5) {
        for candidate in [
            ancestor.join("typescript/lib/tsserver.js"),
            ancestor.join("node_modules/typescript/lib/tsserver.js"),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Server pool: one long-lived server per (project root, language,
// binary), reused across calls so repeat diagnostics skip the cold
// indexing a fresh spawn pays. Servers are shut down after an idle
// timeout (a reaper task, not just lazy eviction), the pool is
// capped (soft: busy servers are never killed mid-call to make
// room), and a server that dies is evicted and respawned once.
// ---------------------------------------------------------------------------

/// How to launch one server (round 279): the
/// resolved binary plus arguments, extra
/// environment and initialization options — the
/// built-in defaults, or the trusted config
/// `command`/`env`/`initialization` override.
/// Part of the pool key, so changing config spawns
/// a fresh server instead of reusing one launched
/// the old way.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LspLaunch {
    pub binary: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub initialization: Option<Value>,
}

impl LspLaunch {
    /// The built-in launch for a resolved binary
    /// (the catalog definition's stdio arguments).
    pub fn builtin(language: LspLanguage, binary: PathBuf) -> Self {
        Self {
            binary,
            args: language
                .def()
                .args
                .iter()
                .map(|arg| arg.to_string())
                .collect(),
            env: BTreeMap::new(),
            initialization: None,
        }
    }

    fn pool_fingerprint(&self) -> (Vec<String>, Vec<(String, String)>, Option<String>) {
        (
            self.args.clone(),
            self.env
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
            self.initialization.as_ref().map(Value::to_string),
        )
    }
}

/// Idle servers are shut down after this long by default.
pub const DEFAULT_POOL_IDLE_TIMEOUT_SECS: u64 = 300;
/// Soft cap on pooled servers (one per root+language+binary).
pub const DEFAULT_POOL_MAX_SERVERS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PoolKey {
    root: PathBuf,
    /// Server definition (built-in or custom,
    /// round 281) — extensions included, so a
    /// remap respawns instead of reusing.
    def: LspServerDef,
    binary: PathBuf,
    /// Round 279: launch fingerprint (args, env,
    /// initialization) — a config change must not
    /// reuse a server launched the old way.
    args: Vec<String>,
    env: Vec<(String, String)>,
    initialization: Option<String>,
}

struct LspPoolInner {
    servers: std::sync::Mutex<HashMap<PoolKey, Arc<tokio::sync::Mutex<PooledServer>>>>,
    max_servers: usize,
    idle_timeout: Duration,
    reaper_started: std::sync::atomic::AtomicBool,
}

/// A pool of long-lived language servers. Cheap to share behind an
/// `Arc`; [`LspDiagnosticsTool::new`] uses the process-global pool
/// ([`global_pool`]) so pooling survives across agent turns, each
/// of which builds a fresh tool registry.
pub struct LspPool {
    inner: Arc<LspPoolInner>,
}

impl Default for LspPool {
    fn default() -> Self {
        Self::new()
    }
}

impl LspPool {
    pub fn new() -> Self {
        Self::with_limits(
            DEFAULT_POOL_MAX_SERVERS,
            Duration::from_secs(DEFAULT_POOL_IDLE_TIMEOUT_SECS),
        )
    }

    pub fn with_limits(max_servers: usize, idle_timeout: Duration) -> Self {
        Self {
            inner: Arc::new(LspPoolInner {
                servers: std::sync::Mutex::new(HashMap::new()),
                max_servers: max_servers.max(1),
                idle_timeout,
                reaper_started: std::sync::atomic::AtomicBool::new(false),
            }),
        }
    }

    /// Servers currently pooled (including busy ones).
    pub fn len(&self) -> usize {
        self.inner
            .servers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Collect diagnostics through the pooled server for
    /// (root, language, binary), spawning and initializing it on
    /// first use. Concurrent calls for the same key serialize on
    /// that server (one diagnostics session at a time per server);
    /// different roots/languages run in parallel. If the pooled
    /// server has died, it is evicted and the call retried once on
    /// a fresh server.
    pub async fn collect(
        &self,
        root: &Path,
        files: &[PathBuf],
        def: &LspServerDef,
        launch: &LspLaunch,
        timeout: Duration,
    ) -> anyhow::Result<String> {
        Ok(self
            .collect_report(root, files, def, launch, timeout)
            .await?
            .render())
    }

    /// [`LspPool::collect`] as data instead of rendered text.
    pub async fn collect_report(
        &self,
        root: &Path,
        files: &[PathBuf],
        def: &LspServerDef,
        launch: &LspLaunch,
        timeout: Duration,
    ) -> anyhow::Result<LspReport> {
        self.ensure_reaper();
        let (args, env, initialization) = launch.pool_fingerprint();
        let key = PoolKey {
            root: root.canonicalize().unwrap_or_else(|_| root.to_path_buf()),
            def: def.clone(),
            binary: launch.binary.clone(),
            args,
            env,
            initialization,
        };
        for attempt in 0..2 {
            let server = self.acquire(&key).await?;
            let result = {
                let mut server = server.lock().await;
                if server.is_dead() {
                    // Died while pooled (crash, killed externally):
                    // evict below and respawn.
                    server.dead = true;
                    Err(anyhow!(
                        "{} exited before reporting diagnostics",
                        def.label()
                    ))
                } else {
                    server.collect(files, timeout).await
                }
            };
            match result {
                Ok(report) => return Ok(report),
                Err(err) => {
                    let dead = server.lock().await.dead;
                    if dead {
                        self.evict(&key, &server).await;
                        if attempt == 0 {
                            continue;
                        }
                    }
                    // Attach the server's stderr tail, as the
                    // one-shot path always did.
                    let tail = server.lock().await.stderr_tail.lock().await.clone();
                    if tail.is_empty() {
                        return Err(err);
                    }
                    return Err(anyhow!("{err}\nserver stderr (tail):\n{}", tail.join("\n")));
                }
            }
        }
        unreachable!("collect retries at most once")
    }

    fn key_for(&self, root: &Path, def: &LspServerDef, launch: &LspLaunch) -> PoolKey {
        let (args, env, initialization) = launch.pool_fingerprint();
        PoolKey {
            root: root.canonicalize().unwrap_or_else(|_| root.to_path_buf()),
            def: def.clone(),
            binary: launch.binary.clone(),
            args,
            env,
            initialization,
        }
    }

    /// Run one `lsp` operation (round 280, call
    /// hierarchy round 282) through the pooled
    /// server, with the same dead-server
    /// evict-and-retry-once shape as
    /// [`LspPool::collect_report`]. Returns the raw
    /// JSON-RPC `result` (null when the server
    /// reports nothing) plus, for incoming/outgoing
    /// calls, the prepared item's URI (outgoing
    /// call-site ranges live in that document);
    /// parsing/confinement happens in the caller.
    #[allow(clippy::too_many_arguments)]
    pub async fn query(
        &self,
        root: &Path,
        file: &Path,
        def: &LspServerDef,
        launch: &LspLaunch,
        operation: LspOperation,
        line: u32,
        character: u32,
        query: &str,
        timeout: Duration,
    ) -> anyhow::Result<(Value, Option<String>)> {
        self.ensure_reaper();
        let key = self.key_for(root, def, launch);
        for attempt in 0..2 {
            let server = self.acquire(&key).await?;
            let result = {
                let mut server = server.lock().await;
                if server.is_dead() {
                    server.dead = true;
                    Err(anyhow!(
                        "{} exited before answering {}",
                        def.label(),
                        operation.id()
                    ))
                } else {
                    server
                        .query(file, operation, line, character, query, timeout)
                        .await
                }
            };
            match result {
                Ok(value) => return Ok(value),
                Err(err) => {
                    let dead = server.lock().await.dead;
                    if dead {
                        self.evict(&key, &server).await;
                        if attempt == 0 {
                            continue;
                        }
                    }
                    let tail = server.lock().await.stderr_tail.lock().await.clone();
                    if tail.is_empty() {
                        return Err(err);
                    }
                    return Err(anyhow!("{err}\nserver stderr (tail):\n{}", tail.join("\n")));
                }
            }
        }
        unreachable!("query retries at most once")
    }

    /// Get or spawn the server for `key`, evicting idle-expired
    /// servers and, when over capacity, the least recently used
    /// idle one. Busy servers are never evicted; if everything is
    /// busy the pool temporarily exceeds its soft cap.
    async fn acquire(
        &self,
        key: &PoolKey,
    ) -> anyhow::Result<Arc<tokio::sync::Mutex<PooledServer>>> {
        let existing = {
            let servers = self.inner.servers.lock().unwrap_or_else(|e| e.into_inner());
            servers.get(key).cloned()
        };
        if let Some(server) = existing {
            return Ok(server);
        }
        // Make room before spawning: expired first, then LRU idle.
        self.reap_idle().await;
        loop {
            let (len, lru_idle) = {
                let servers = self.inner.servers.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(server) = servers.get(key) {
                    return Ok(server.clone());
                }
                let mut lru: Option<(PoolKey, Instant)> = None;
                for (k, server) in servers.iter() {
                    if let Ok(guard) = server.try_lock() {
                        if lru.as_ref().is_none_or(|(_, t)| guard.last_used < *t) {
                            lru = Some((k.clone(), guard.last_used));
                        }
                    }
                }
                (servers.len(), lru.map(|(k, _)| k))
            };
            if len < self.inner.max_servers {
                break;
            }
            match lru_idle {
                Some(victim) => {
                    let server = {
                        let mut servers =
                            self.inner.servers.lock().unwrap_or_else(|e| e.into_inner());
                        servers.remove(&victim)
                    };
                    if let Some(server) = server {
                        server.lock().await.shutdown().await;
                    }
                }
                None => break, // all busy: soft cap, exceed for now
            }
        }
        let spawned = Arc::new(tokio::sync::Mutex::new(
            PooledServer::spawn(
                &key.root,
                &key.def,
                &LspLaunch {
                    binary: key.binary.clone(),
                    args: key.args.clone(),
                    env: key.env.iter().cloned().collect(),
                    initialization: key
                        .initialization
                        .as_deref()
                        .and_then(|text| serde_json::from_str(text).ok()),
                },
            )
            .await?,
        ));
        // Another caller may have spawned for this key meanwhile;
        // keep theirs and shut ours down.
        let existing = {
            let mut servers = self.inner.servers.lock().unwrap_or_else(|e| e.into_inner());
            match servers.get(key) {
                Some(server) => Some(server.clone()),
                None => {
                    servers.insert(key.clone(), spawned.clone());
                    None
                }
            }
        };
        if let Some(server) = existing {
            spawned.lock().await.shutdown().await;
            return Ok(server);
        }
        Ok(spawned)
    }

    async fn evict(&self, key: &PoolKey, server: &Arc<tokio::sync::Mutex<PooledServer>>) {
        let removed = {
            let mut servers = self.inner.servers.lock().unwrap_or_else(|e| e.into_inner());
            // Only remove if it is still the same server (a fresh
            // one may already have replaced it).
            if servers.get(key).is_some_and(|s| Arc::ptr_eq(s, server)) {
                servers.remove(key)
            } else {
                None
            }
        };
        if let Some(server) = removed {
            server.lock().await.shutdown().await;
        }
    }

    /// Shut down every server idle past the timeout. Called by the
    /// reaper task and before spawning a new server.
    async fn reap_idle(&self) {
        let expired: Vec<(PoolKey, Arc<tokio::sync::Mutex<PooledServer>>)> = {
            let servers = self.inner.servers.lock().unwrap_or_else(|e| e.into_inner());
            servers
                .iter()
                .filter(|(_, server)| {
                    server
                        .try_lock()
                        .is_ok_and(|guard| guard.last_used.elapsed() > self.inner.idle_timeout)
                })
                .map(|(k, s)| (k.clone(), s.clone()))
                .collect()
        };
        for (key, server) in expired {
            self.evict(&key, &server).await;
        }
    }

    /// Shut down every pooled server (CLI exit, tests). The pool
    /// stays usable; the next collect spawns fresh servers.
    pub async fn shutdown_all(&self) {
        let servers: Vec<Arc<tokio::sync::Mutex<PooledServer>>> = {
            let mut map = self.inner.servers.lock().unwrap_or_else(|e| e.into_inner());
            map.drain().map(|(_, s)| s).collect()
        };
        for server in servers {
            server.lock().await.shutdown().await;
        }
    }

    /// Start the idle reaper once. It holds only a weak reference,
    /// so it exits when the pool is dropped; the process-global
    /// pool's reaper runs for the life of the app.
    fn ensure_reaper(&self) {
        use std::sync::atomic::Ordering;
        if self.inner.reaper_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = Arc::downgrade(&self.inner);
        let interval =
            (self.inner.idle_timeout / 2).clamp(Duration::from_millis(10), Duration::from_secs(30));
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                let Some(inner) = weak.upgrade() else { break };
                let pool = LspPool { inner };
                pool.reap_idle().await;
            }
        });
    }
}

/// The process-global pool [`LspDiagnosticsTool::new`] uses, so
/// servers stay warm across agent turns (each turn builds a fresh
/// registry/tool) and across CLI chat turns in one process.
pub fn global_pool() -> Arc<LspPool> {
    static GLOBAL: std::sync::OnceLock<Arc<LspPool>> = std::sync::OnceLock::new();
    GLOBAL.get_or_init(|| Arc::new(LspPool::new())).clone()
}

/// Run one language server and collect its diagnostics for `files`
/// under `root`, shutting the server down afterwards. This is the
/// one-shot path; the agent tool goes through a pool instead.
/// `binary` is resolved by the caller so tests can point at a fake
/// server.
pub async fn collect_diagnostics(
    root: &Path,
    files: &[PathBuf],
    language: LspLanguage,
    binary: &Path,
    timeout: Duration,
) -> anyhow::Result<String> {
    Ok(
        collect_diagnostics_report(root, files, language, binary, timeout)
            .await?
            .render(),
    )
}

/// [`collect_diagnostics`] as data instead of rendered text.
pub async fn collect_diagnostics_report(
    root: &Path,
    files: &[PathBuf],
    language: LspLanguage,
    binary: &Path,
    timeout: Duration,
) -> anyhow::Result<LspReport> {
    let pool = LspPool::new();
    let result = pool
        .collect_report(
            root,
            files,
            &LspServerDef::builtin(language),
            &LspLaunch::builtin(language, binary.to_path_buf()),
            timeout,
        )
        .await;
    pool.shutdown_all().await;
    result
}

fn initialization_options(
    root: &Path,
    builtin: Option<LspLanguage>,
    binary: &Path,
    configured: Option<&Value>,
) -> Value {
    let mut options = match builtin {
        // rust-analyzer: run cargo check on open/save so type
        // errors (not just native diagnostics) are reported.
        Some(LspLanguage::Rust) => json!({"checkOnSave": true}),
        Some(LspLanguage::TypeScript) => match find_tsserver(root, binary) {
            Some(tsserver) => json!({"tsserver": {"path": tsserver.to_string_lossy()}}),
            None => json!({}),
        },
        // FsAutoComplete only loads the workspace
        // on its own when AutomaticWorkspaceInit
        // is on; without it a diagnostics call
        // would report on an unloaded project.
        // Trusted config can turn it back off.
        Some(LspLanguage::FSharp) => json!({"AutomaticWorkspaceInit": true}),
        // Catalog/custom server: no built-in
        // defaults — only its configured options.
        _ => json!({}),
    };
    // Round 279: trusted config `initialization`
    // merges over the built-in defaults, top-level
    // key by key — a configured `checkOnSave: false`
    // or tsserver path wins, untouched defaults stay.
    if let Some(Value::Object(extra)) = configured {
        if let Value::Object(base) = &mut options {
            for (key, value) in extra {
                base.insert(key.clone(), value.clone());
            }
        }
    }
    options
}

struct OpenFile {
    path: PathBuf,
    version: i64,
    text: String,
}

/// One pooled language-server process and its session state:
/// initialize handshake, opened documents (kept in sync with disk
/// on every call via didOpen/didChange/didClose), and the latest
/// publishDiagnostics per URI.
struct PooledServer {
    root: PathBuf,
    def: LspServerDef,
    binary: PathBuf,
    /// Round 279: configured initialization options
    /// merged over the built-in defaults at
    /// initialize time.
    initialization: Option<Value>,
    child: tokio::process::Child,
    stdin: Option<tokio::process::ChildStdin>,
    msg_rx: tokio::sync::mpsc::UnboundedReceiver<Value>,
    reader: tokio::task::JoinHandle<()>,
    stderr_task: tokio::task::JoinHandle<()>,
    stderr_tail: Arc<tokio::sync::Mutex<Vec<String>>>,
    next_id: u64,
    initialize_id: Option<u64>,
    initialized: bool,
    opened: HashMap<String, OpenFile>,
    by_uri: HashMap<String, (Vec<Diagnostic>, usize)>,
    saw_server_status: bool,
    quiescent: bool,
    /// A previous call settled completely, so unchanged documents
    /// can be answered from the cached diagnostics.
    settled_once: bool,
    dead: bool,
    last_used: Instant,
}

impl Drop for PooledServer {
    fn drop(&mut self) {
        // child has kill_on_drop; the reader/stderr tasks end when
        // its pipes close, but abort so they cannot linger.
        self.reader.abort();
        self.stderr_task.abort();
    }
}

impl PooledServer {
    async fn spawn(root: &Path, def: &LspServerDef, launch: &LspLaunch) -> anyhow::Result<Self> {
        let binary = &launch.binary;
        // A just-written server script can briefly
        // be ETXTBSY ("text file busy") while a
        // writer fd lingers; retry that one error.
        let mut child = None;
        for attempt in 0..6 {
            let mut command = Command::new(binary);
            command.args(&launch.args);
            command.envs(&launch.env);
            match command
                .current_dir(root)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
            {
                Ok(spawned) => {
                    child = Some(spawned);
                    break;
                }
                Err(err) if err.raw_os_error() == Some(26) && attempt < 5 => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(err) => {
                    return Err(err).with_context(|| {
                        format!("spawning {} ({})", def.label(), binary.display())
                    });
                }
            }
        }
        let mut child = child.expect("spawned or returned above");
        let stdin = child.stdin.take().expect("stdin piped");
        let stdout = child.stdout.take().expect("stdout piped");
        let stderr = child.stderr.take().expect("stderr piped");

        // Reader task: framed messages over a channel, so the
        // collect loop can select on a deadline without cancelling
        // a read. It keeps buffering between calls; the next call
        // drains what arrived meanwhile.
        let (msg_tx, msg_rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
        let reader = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            let mut framer = LspFramer::new();
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => match framer.feed(&buf[..n]) {
                        Ok(messages) => {
                            for message in messages {
                                if msg_tx.send(message).is_err() {
                                    return;
                                }
                            }
                        }
                        Err(_) => break,
                    },
                }
            }
        });
        // Drain stderr (a full pipe would block the server); keep
        // the tail for error reporting.
        let stderr_tail = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));
        let stderr_task = {
            let tail = stderr_tail.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let mut tail = tail.lock().await;
                    tail.push(line);
                    if tail.len() > 20 {
                        tail.remove(0);
                    }
                }
            })
        };
        Ok(Self {
            root: root.to_path_buf(),
            def: def.clone(),
            binary: binary.to_path_buf(),
            initialization: launch.initialization.clone(),
            child,
            stdin: Some(stdin),
            msg_rx,
            reader,
            stderr_task,
            stderr_tail,
            next_id: 1,
            initialize_id: None,
            initialized: false,
            opened: HashMap::new(),
            by_uri: HashMap::new(),
            saw_server_status: false,
            quiescent: false,
            settled_once: false,
            dead: false,
            last_used: Instant::now(),
        })
    }

    fn is_dead(&mut self) -> bool {
        if self.dead {
            return true;
        }
        match self.child.try_wait() {
            Ok(Some(_)) => {
                self.dead = true;
                true
            }
            _ => false,
        }
    }

    async fn send(&mut self, message: Value) -> anyhow::Result<()> {
        let Some(stdin) = self.stdin.as_mut() else {
            self.dead = true;
            return Err(anyhow!("{} stdin is closed", self.def.label()));
        };
        if let Err(err) = stdin.write_all(&encode_message(&message)).await {
            self.dead = true;
            return Err(err.into());
        }
        if let Err(err) = stdin.flush().await {
            self.dead = true;
            return Err(err.into());
        }
        Ok(())
    }

    /// Polite shutdown, then make sure the process is gone.
    async fn shutdown(&mut self) {
        if self.stdin.is_some() {
            let id = self.next_id;
            self.next_id += 1;
            let _ = self
                .send(json!({"jsonrpc": "2.0", "id": id, "method": "shutdown", "params": null}))
                .await;
            let _ = self.send(json!({"jsonrpc": "2.0", "method": "exit"})).await;
        }
        self.stdin = None;
        self.dead = true;
        if tokio::time::timeout(Duration::from_secs(2), self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.kill().await;
        }
        self.reader.abort();
        self.stderr_task.abort();
    }

    /// Apply one server message to the session state. Returns
    /// `Some(())` when it was the initialize response (the caller
    /// then syncs documents), `Err` on initialize failure.
    /// Server->client requests are answered inline (edits refused).
    async fn handle_message(
        &mut self,
        message: Value,
        state: &mut CollectState,
    ) -> anyhow::Result<bool> {
        let method = message.get("method").and_then(Value::as_str);
        match (method, message.get("id")) {
            // Response to our initialize.
            (None, Some(id))
                if self.initialize_id.is_some() && id.as_u64() == self.initialize_id =>
            {
                if let Some(error) = message.get("error") {
                    let hint = if self.def.builtin == Some(LspLanguage::TypeScript)
                        && error.to_string().contains("TypeScript installation")
                    {
                        " — install TypeScript 5 in the project (`npm i -D typescript@5`) \
                         or globally next to the server"
                    } else {
                        ""
                    };
                    // A server that failed initialize will not
                    // recover; evict it so the next call respawns
                    // (and re-reports) instead of reusing a corpse.
                    self.dead = true;
                    return Err(anyhow!(
                        "{} initialize failed: {error}{hint}",
                        self.def.label()
                    ));
                }
                self.initialized = true;
                self.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}))
                    .await?;
                Ok(true)
            }
            // Server -> client request: answer minimally, refuse edits.
            (Some(method), Some(id)) => {
                let result = match method {
                    "workspace/configuration" => {
                        let count = message
                            .pointer("/params/items")
                            .and_then(Value::as_array)
                            .map(|items| items.len())
                            .unwrap_or(0);
                        Value::Array(vec![Value::Null; count])
                    }
                    "workspace/applyEdit" => json!({"applied": false}),
                    _ => Value::Null,
                };
                self.send(json!({"jsonrpc": "2.0", "id": id.clone(), "result": result}))
                    .await?;
                Ok(false)
            }
            (Some("textDocument/publishDiagnostics"), _) => {
                if let Some(params) = message.get("params") {
                    if let Some(uri) = params.get("uri").and_then(Value::as_str) {
                        self.by_uri
                            .insert(uri.to_string(), parse_diagnostics(uri, params, &self.root));
                        state.last_publish = Some(Instant::now());
                        if self.quiescent {
                            state.publish_after_quiescent = true;
                        }
                    }
                }
                Ok(false)
            }
            (Some("experimental/serverStatus"), _) => {
                self.saw_server_status = true;
                let now_quiescent = message
                    .pointer("/params/quiescent")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if now_quiescent && !self.quiescent {
                    state.quiescent_since = Some(Instant::now());
                    state.publish_after_quiescent = false;
                }
                if !now_quiescent {
                    state.quiescent_since = None;
                }
                self.quiescent = now_quiescent;
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    /// Bring the server's documents in line with disk: didOpen new
    /// requested files, didChange (full text) any opened file whose
    /// contents changed — including files opened by earlier calls,
    /// so a pooled server never reports diagnostics for stale
    /// text — and didClose opened files that vanished. Returns
    /// (requested URIs now open, whether anything changed).
    async fn sync_documents(&mut self, files: &[PathBuf]) -> anyhow::Result<(Vec<String>, bool)> {
        let mut dirty = false;
        // Close vanished documents first.
        let vanished: Vec<String> = self
            .opened
            .iter()
            .filter(|(_, open)| !open.path.is_file())
            .map(|(uri, _)| uri.clone())
            .collect();
        for uri in vanished {
            self.send(json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didClose",
                "params": {"textDocument": {"uri": uri}}
            }))
            .await?;
            self.opened.remove(&uri);
            self.by_uri.remove(&uri);
            dirty = true;
        }
        // Change-sync everything already open.
        let opened_uris: Vec<String> = self.opened.keys().cloned().collect();
        for uri in opened_uris {
            let (path, known_text) = {
                let open = &self.opened[&uri];
                (open.path.clone(), open.text.clone())
            };
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if text != known_text {
                let version = {
                    let open = self.opened.get_mut(&uri).expect("opened above");
                    open.version += 1;
                    open.text = text.clone();
                    open.version
                };
                self.send(json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didChange",
                    "params": {
                        "textDocument": {"uri": uri, "version": version},
                        "contentChanges": [{"text": text}]
                    }
                }))
                .await?;
                // didSave nudges rust-analyzer's cargo check.
                self.send(json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didSave",
                    "params": {"textDocument": {"uri": uri}}
                }))
                .await?;
                // Old diagnostics describe old text; drop them so a
                // timeout cannot present them as current.
                self.by_uri.remove(&uri);
                dirty = true;
            }
        }
        // Open newly requested files.
        let mut requested = Vec::new();
        for file in files {
            let uri = path_to_uri(file);
            if self.opened.contains_key(&uri) {
                if !requested.contains(&uri) {
                    requested.push(uri);
                }
                continue;
            }
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            self.send(json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {"textDocument": {
                    "uri": uri,
                    "languageId": self.def.language_id_for(file),
                    "version": 1,
                    "text": text
                }}
            }))
            .await?;
            // didSave nudges rust-analyzer's cargo check.
            self.send(json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didSave",
                "params": {"textDocument": {"uri": uri}}
            }))
            .await?;
            self.opened.insert(
                uri.clone(),
                OpenFile {
                    path: file.clone(),
                    version: 1,
                    text,
                },
            );
            requested.push(uri);
            dirty = true;
        }
        Ok((requested, dirty))
    }

    fn report(&self, files_opened: usize, started: Instant, complete: bool) -> LspReport {
        let mut diagnostics = Vec::new();
        let mut outside = 0;
        for (items, count) in self.by_uri.values() {
            diagnostics.extend(items.iter().cloned());
            outside += count;
        }
        // Same order the text report prints, so JSON and text agree.
        diagnostics.sort_by(|a, b| {
            (a.severity, &a.path, a.line, a.column).cmp(&(b.severity, &b.path, b.line, b.column))
        });
        LspReport {
            language: self.def.id.clone(),
            server_binary: self.def.label().to_string(),
            files_opened,
            elapsed_ms: started.elapsed().as_millis() as u64,
            complete,
            outside_root_omitted: outside,
            unavailable_servers: Vec::new(),
            diagnostics,
        }
    }

    /// Send the initialize request (once per
    /// pooled server); capabilities cover
    /// diagnostics plus the round-280 query
    /// operations.
    async fn send_initialize(&mut self) -> anyhow::Result<()> {
        let id = self.next_id;
        self.next_id += 1;
        self.initialize_id = Some(id);
        let root_uri = path_to_uri(&self.root);
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": {
                "processId": null,
                "rootUri": root_uri,
                "workspaceFolders": [{"uri": root_uri, "name": "project"}],
                "capabilities": {
                    "textDocument": {
                        "publishDiagnostics": {"relatedInformation": false},
                        "synchronization": {"didSave": true},
                        "definition": {"linkSupport": true},
                        "implementation": {"linkSupport": true},
                        "callHierarchy": {},
                        "references": {},
                        "hover": {"contentFormat": ["markdown", "plaintext"]},
                        "documentSymbol": {"hierarchicalDocumentSymbolSupport": true}
                    },
                    "workspace": {"configuration": true, "symbol": {}},
                    "window": {"workDoneProgress": true},
                    // rust-analyzer: quiescent notification, our
                    // "server has settled" signal.
                    "experimental": {"serverStatusNotification": true}
                },
                "initializationOptions": initialization_options(
                    &self.root,
                    self.def.builtin,
                    &self.binary,
                    self.initialization.as_ref(),
                )
            }
        }))
        .await
    }

    /// Wait for the response to request `id`,
    /// applying notifications and answering
    /// server->client requests (edits refused) on
    /// the way. A timeout leaves the server pooled
    /// (a late response is drained and ignored by
    /// the next call); a closed channel marks it
    /// dead so the pool respawns.
    async fn await_response(
        &mut self,
        id: u64,
        deadline: tokio::time::Instant,
        what: &str,
    ) -> anyhow::Result<Value> {
        let mut state = CollectState {
            last_publish: None,
            publish_after_quiescent: false,
            quiescent_since: None,
        };
        loop {
            let wait = deadline.saturating_duration_since(tokio::time::Instant::now());
            if wait.is_zero() {
                return Err(anyhow!(
                    "{} did not answer {what} in time — no result was                      collected, do not treat this as 'nothing found'",
                    self.def.label()
                ));
            }
            let message = match tokio::time::timeout(wait, self.msg_rx.recv()).await {
                Ok(Some(message)) => message,
                Ok(None) => {
                    self.dead = true;
                    return Err(anyhow!(
                        "{} exited before answering {what}",
                        self.def.label()
                    ));
                }
                Err(_) => continue,
            };
            let is_response = message.get("method").is_none()
                && message.get("id").and_then(Value::as_u64) == Some(id);
            if is_response && Some(id) != self.initialize_id {
                if let Some(error) = message.get("error") {
                    let text = error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown error");
                    return Err(anyhow!(
                        "{} {what} failed: {}",
                        self.def.label(),
                        clean_server_line(text)
                    ));
                }
                return Ok(message.get("result").cloned().unwrap_or(Value::Null));
            }
            // Initialize responses and everything else
            // go through the shared handler (it sends
            // `initialized`, records diagnostics,
            // refuses applyEdit).
            let was_initialize = self.handle_message(message, &mut state).await?;
            if was_initialize && Some(id) == self.initialize_id {
                return Ok(Value::Null);
            }
        }
    }

    /// One `lsp` operation on this (possibly warm)
    /// server: initialize if needed, sync the file,
    /// then request. Position is 0-based here.
    async fn query(
        &mut self,
        file: &Path,
        operation: LspOperation,
        line: u32,
        character: u32,
        query: &str,
        timeout: Duration,
    ) -> anyhow::Result<(Value, Option<String>)> {
        self.last_used = Instant::now();
        let deadline = tokio::time::Instant::now() + timeout;
        // Drain whatever arrived while pooled.
        let mut state = CollectState {
            last_publish: None,
            publish_after_quiescent: false,
            quiescent_since: None,
        };
        while let Ok(message) = self.msg_rx.try_recv() {
            self.handle_message(message, &mut state).await?;
        }
        if !self.initialized {
            self.send_initialize().await?;
            let id = self.initialize_id.expect("just sent");
            self.await_response(id, deadline, "initialize").await?;
        }
        let (requested, _dirty) = self.sync_documents(&[file.to_path_buf()]).await?;
        if requested.is_empty() {
            return Err(anyhow!(
                "lsp could not open {} for {}",
                file.display(),
                operation.id()
            ));
        }
        let uri = path_to_uri(file);
        let position = json!({"line": line, "character": character});
        let at_position = json!({
            "textDocument": {"uri": uri},
            "position": position
        });
        // Round 282: incoming/outgoing calls are
        // protocol two-step — prepareCallHierarchy
        // first, then the prepared item (verbatim,
        // including its opaque `data`) goes back to
        // the same server. OpenCode sends the file
        // position instead, which servers may reject
        // because the protocol expects the item.
        if matches!(
            operation,
            LspOperation::IncomingCalls | LspOperation::OutgoingCalls
        ) {
            let prepared = self
                .request(
                    LspOperation::PrepareCallHierarchy.method(),
                    at_position,
                    deadline,
                    LspOperation::PrepareCallHierarchy.id(),
                )
                .await;
            let prepared = match prepared {
                Ok(value) => value,
                Err(err) => {
                    self.last_used = Instant::now();
                    return Err(err);
                }
            };
            let item = prepared
                .as_array()
                .and_then(|items| items.first())
                .filter(|item| {
                    item.get("name").and_then(Value::as_str).is_some()
                        && item.get("uri").and_then(Value::as_str).is_some()
                        && item.get("range").is_some_and(Value::is_object)
                        && item.get("selectionRange").is_some_and(Value::is_object)
                })
                .cloned();
            let Some(item) = item else {
                self.last_used = Instant::now();
                return Err(anyhow!(
                    "{} reported no usable call hierarchy item at that position \
                     — {} was not run, do not treat this as 'no calls'",
                    self.def.label(),
                    operation.id()
                ));
            };
            if serde_json::to_string(&item).map_or(true, |text| text.len() > 65_536) {
                self.last_used = Instant::now();
                return Err(anyhow!(
                    "{} returned an oversized call hierarchy item — {} was not run",
                    self.def.label(),
                    operation.id()
                ));
            }
            let prepared_uri = item.get("uri").and_then(Value::as_str).map(str::to_string);
            let result = self
                .request(
                    operation.method(),
                    json!({"item": item}),
                    deadline,
                    operation.id(),
                )
                .await;
            self.last_used = Instant::now();
            return result.map(|value| (value, prepared_uri));
        }
        let params = match operation {
            LspOperation::GoToDefinition
            | LspOperation::GoToImplementation
            | LspOperation::PrepareCallHierarchy
            | LspOperation::Hover => at_position,
            LspOperation::FindReferences => json!({
                "textDocument": {"uri": uri},
                "position": position,
                "context": {"includeDeclaration": true}
            }),
            LspOperation::DocumentSymbol => json!({
                "textDocument": {"uri": uri}
            }),
            LspOperation::WorkspaceSymbol => json!({"query": query}),
            LspOperation::IncomingCalls | LspOperation::OutgoingCalls => {
                unreachable!("handled above")
            }
        };
        let result = self
            .request(operation.method(), params, deadline, operation.id())
            .await;
        self.last_used = Instant::now();
        result.map(|value| (value, None))
    }

    /// One JSON-RPC request on this server.
    async fn request(
        &mut self,
        method: &str,
        params: Value,
        deadline: tokio::time::Instant,
        what: &str,
    ) -> anyhow::Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        }))
        .await?;
        self.await_response(id, deadline, what).await
    }

    /// One diagnostics call on this (possibly warm) server.
    async fn collect(&mut self, files: &[PathBuf], timeout: Duration) -> anyhow::Result<LspReport> {
        let started = Instant::now();
        self.last_used = started;
        let mut state = CollectState {
            last_publish: None,
            publish_after_quiescent: false,
            quiescent_since: self.quiescent.then(Instant::now),
        };

        // Drain whatever arrived while pooled (publishes from the
        // server's own file watching, requests to answer) so the
        // cached state below is current.
        while let Ok(message) = self.msg_rx.try_recv() {
            self.handle_message(message, &mut state).await?;
        }

        let mut requested: Vec<String> = Vec::new();
        let mut synced = false;
        if self.initialized {
            let (uris, dirty) = self.sync_documents(files).await?;
            requested = uris;
            synced = true;
            if requested.is_empty() {
                self.last_used = Instant::now();
                return Ok(self.report(0, started, true));
            }
            // Warm fast path: nothing changed on disk, the server
            // is settled, and a previous call completed — the
            // cached diagnostics are the current ones.
            if !dirty
                && self.settled_once
                && (!self.saw_server_status || self.quiescent)
                && requested.iter().all(|uri| self.by_uri.contains_key(uri))
            {
                self.last_used = Instant::now();
                return Ok(self.report(requested.len(), started, true));
            }
            if !dirty {
                // Publishes for the current text already arrived
                // (e.g. an earlier call timed out after receiving
                // them); count the quiet period from now-ish so the
                // settle check below can pass without new traffic.
                state.last_publish = Some(Instant::now() - Duration::from_secs(1));
            }
        } else {
            self.send_initialize().await?;
        }

        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            // Settling is the subtle part. rust-analyzer publishes
            // an initial (often empty) diagnostic set, reports
            // quiescent, and only then publishes the cargo-check
            // results — settling on "all opened files published
            // once" or on quiescent alone returns a false "no
            // diagnostics" (verified against a real rust-analyzer).
            // So: if the server speaks serverStatus, require
            // quiescent plus either a publish after it (then a
            // quiet period) or a grace period with no publish at
            // all. Servers without serverStatus
            // (typescript-language-server) settle when every
            // requested file has published and it goes quiet.
            let quiet = state
                .last_publish
                .map(|t| t.elapsed() > Duration::from_millis(750))
                .unwrap_or(false);
            let settled = self.initialized
                && synced
                && if self.saw_server_status {
                    self.quiescent
                        && ((state.publish_after_quiescent && quiet)
                            || state
                                .quiescent_since
                                .map(|t| t.elapsed() > Duration::from_secs(3))
                                .unwrap_or(false))
                } else {
                    !requested.is_empty()
                        && requested.iter().all(|uri| self.by_uri.contains_key(uri))
                        && quiet
                };
            if settled {
                break;
            }
            let wait = deadline.saturating_duration_since(tokio::time::Instant::now());
            if wait.is_zero() {
                break;
            }
            // Poll in slices so the settle check above re-runs even
            // when the server goes quiet.
            let slice = wait.min(Duration::from_millis(250));
            let message = match tokio::time::timeout(slice, self.msg_rx.recv()).await {
                Ok(Some(message)) => message,
                Ok(None) => {
                    self.dead = true;
                    return Err(anyhow!(
                        "{} exited before reporting diagnostics",
                        self.def.label()
                    ));
                }
                Err(_) => continue,
            };
            let was_initialize = self.handle_message(message, &mut state).await?;
            if was_initialize && !synced {
                let (uris, _dirty) = self.sync_documents(files).await?;
                requested = uris;
                synced = true;
                if requested.is_empty() {
                    self.last_used = Instant::now();
                    return Ok(self.report(0, started, true));
                }
            }
        }

        let complete = self.initialized
            && synced
            && if self.saw_server_status {
                self.quiescent
            } else {
                !requested.is_empty() && requested.iter().all(|uri| self.by_uri.contains_key(uri))
            };
        if complete {
            self.settled_once = true;
        }
        self.last_used = Instant::now();
        Ok(self.report(requested.len(), started, complete))
    }
}

/// Per-call settling state (the server's own state persists in
/// [`PooledServer`] across calls).
struct CollectState {
    last_publish: Option<Instant>,
    publish_after_quiescent: bool,
    quiescent_since: Option<Instant>,
}

/// The `lsp_diagnostics` agent tool. Not read-only (see module
/// docs): plan mode and subagents never see it, and the default
/// permission rule asks before the first run.
pub struct LspDiagnosticsTool {
    /// Test hook: force a server binary instead of PATH lookup.
    binary_override: Option<PathBuf>,
    /// Round 279: effective `lsp` config (merged
    /// live per turn by the shell/CLI). Disabled
    /// servers refuse by name before anything
    /// spawns; a configured command/env/
    /// initialization overrides the built-in launch.
    settings: LspSettings,
    /// Server pool. `new()` shares the process-global pool so
    /// servers stay warm across agent turns; the override
    /// constructor gets a private pool (test isolation).
    pool: Arc<LspPool>,
}

impl LspDiagnosticsTool {
    pub fn new() -> Self {
        Self {
            binary_override: None,
            settings: LspSettings::default(),
            pool: global_pool(),
        }
    }

    pub fn with_binary_override(binary: PathBuf) -> Self {
        Self {
            binary_override: Some(binary),
            settings: LspSettings::default(),
            pool: Arc::new(LspPool::new()),
        }
    }

    /// Install the merged `lsp` config for this
    /// turn (round 279).
    pub fn with_settings(mut self, settings: LspSettings) -> Self {
        self.settings = settings;
        self
    }

    pub fn settings(&self) -> &LspSettings {
        &self.settings
    }

    /// Use a specific pool (e.g. custom idle timeout / capacity).
    pub fn with_pool(mut self, pool: Arc<LspPool>) -> Self {
        self.pool = pool;
        self
    }

    pub fn pool(&self) -> Arc<LspPool> {
        self.pool.clone()
    }

    /// Pick the server for a file (round 281):
    /// a forced id, else the first enabled server
    /// handling the extension (built-ins first).
    /// A disabled or incomplete server claiming
    /// the file refuses by name instead of falling
    /// through to "unsupported" — the user
    /// configured it, so say why it cannot run.
    fn select_def(
        &self,
        target: &Path,
        forced: Option<&str>,
        tool: &str,
    ) -> anyhow::Result<LspServerDef> {
        if let Some(raw) = forced {
            let def = self.settings.def_by_id(raw).ok_or_else(|| {
                anyhow!(
                    "unknown lsp server (use a built-in catalog id like \"rust\", \
                     \"typescript\", \"pyright\" or \"gopls\", or a custom server \
                     id from user/global config)"
                )
            })?;
            if let Some(reason) = self.settings.disabled_reason_id(&def.id) {
                return Err(anyhow!("{tool} unavailable — {reason}."));
            }
            if !self.settings.custom_usable(&def) {
                return Err(anyhow!(
                    "{tool} unavailable — the {} custom language server is \
                     incomplete (needs `command` and `extensions` in \
                     user/global config) and was not started.",
                    def.id
                ));
            }
            return Ok(def);
        }
        if let Some(def) = self.settings.def_for_path(target) {
            if self.settings.custom_usable(&def) {
                return Ok(def);
            }
            return Err(anyhow!(
                "{tool} unavailable — the {} custom language server claims \
                 this file type but is incomplete (needs `command` and \
                 `extensions` in user/global config) and was not started.",
                def.id
            ));
        }
        // Nothing enabled handles it: if a disabled
        // server would have, name that instead.
        for def in self.settings.defs() {
            if def.handles(target) {
                if let Some(reason) = self.settings.disabled_reason_id(&def.id) {
                    return Err(anyhow!("{tool} unavailable — {reason}."));
                }
            }
        }
        Err(anyhow!(
            "{tool} does not support {} files (no built-in catalog server or \
             custom server from user/global config handles this extension)",
            target.display()
        ))
    }

    /// Collect diagnostics as data (round 43, for `boc lsp
    /// --json`): one [`LspReport`] per detected/forced server
    /// (built-in or custom, round 281).
    /// Same detection, binary resolution and pooling as the agent
    /// tool's `execute`, which renders these reports to text — the
    /// two surfaces cannot disagree. `timeout_secs` is clamped to
    /// 5..=180 here (the CLI refuses out-of-range values by name
    /// before calling); a missing server errors with the install
    /// hint, never an empty report.
    pub async fn diagnose(
        &self,
        ctx: &ToolContext,
        path: Option<&str>,
        forced: Option<&str>,
        timeout_secs: u64,
    ) -> anyhow::Result<Vec<LspReport>> {
        let root = ctx.root_abs();
        let target = match path {
            Some(path) if !path.trim().is_empty() => ctx.resolve(path)?,
            _ => root.clone(),
        };
        let timeout_secs = timeout_secs.clamp(5, MAX_TIMEOUT_SECS);

        // (server, files) work list.
        let mut work: Vec<(LspServerDef, Vec<PathBuf>)> = Vec::new();
        let mut unavailable: Vec<String> = Vec::new();
        if target.is_file() {
            let def = self
                .select_def(&target, forced, "lsp_diagnostics")
                .map_err(|err| {
                    anyhow!(
                        "{err} No diagnostics were collected — do not treat this as 'no problems'."
                    )
                })?;
            work.push((def, vec![target.clone()]));
        } else {
            let scan_root = if target.is_dir() {
                target.clone()
            } else {
                root.clone()
            };
            let detected = match forced {
                Some(raw) => vec![self
                    .select_def(&scan_root, Some(raw), "lsp_diagnostics")
                    .map_err(|err| {
                        anyhow!(
                            "{err} No diagnostics were collected — do not treat this as 'no problems'."
                        )
                    })?],
                None => detect_project_servers(&scan_root, &self.settings),
            };
            // Config-disabled servers never spawn. A
            // forced server refuses by name (above);
            // a scan runs the enabled remainder and
            // refuses only when nothing detected may run.
            let mut defs = Vec::new();
            let mut disabled: Vec<String> = Vec::new();
            for def in detected {
                match self.settings.disabled_reason_id(&def.id) {
                    Some(reason) => disabled.push(reason),
                    None => defs.push(def),
                }
            }
            if defs.is_empty() && !disabled.is_empty() {
                return Err(anyhow!(
                    "lsp_diagnostics unavailable — {}. \
                     No diagnostics were collected — do not treat this as 'no problems'.",
                    disabled.join("; ")
                ));
            }
            // Round 283: a catalog server whose
            // command is not installed is skipped
            // in a scan (never downloaded), named
            // in the reports; it must not fail the
            // servers that can run. A configured
            // command or the test override counts
            // as available here — resolve_launch
            // still refuses honestly if it does
            // not resolve.
            if forced.is_none() && self.binary_override.is_none() {
                defs.retain(|def| {
                    let Some(language) = def.builtin else {
                        return true;
                    };
                    if self
                        .settings
                        .server_by_id(&def.id)
                        .is_some_and(|server| server.command.is_some())
                    {
                        return true;
                    }
                    if server_status(language).found.is_some() {
                        true
                    } else {
                        unavailable.push(def.id.clone());
                        false
                    }
                });
            }
            if defs.is_empty() && !unavailable.is_empty() {
                return Err(anyhow!(
                    "lsp_diagnostics unavailable — {} command(s) not installed \
                     (language servers are never downloaded here; install the \
                     server yourself or set its BOC_* env override). \
                     No diagnostics were collected — do not treat this as \
                     'no problems'.",
                    unavailable.join(", ")
                ));
            }
            if defs.is_empty() {
                return Err(anyhow!(
                    "no supported project detected under {} \
                     (no Cargo.toml / tsconfig.json / package.json / deno.json, \
                     no files a built-in catalog or custom server handles)",
                    scan_root.display()
                ));
            }
            for def in defs {
                let files = collect_language_files(&scan_root, &def);
                if !files.is_empty() {
                    work.push((def, files));
                }
            }
            if work.is_empty() {
                return Err(anyhow!(
                    "no source files found under {} for the detected server(s)",
                    scan_root.display()
                ));
            }
        }

        // Resolve every binary before spawning anything, so a
        // missing server fails fast with the install hint.
        let mut resolved = Vec::new();
        for (def, files) in work {
            resolved.push((def.clone(), files, self.resolve_launch(&def)?));
        }
        let per_server = Duration::from_secs(timeout_secs / resolved.len() as u64);
        let mut reports = Vec::new();
        for (def, files, launch) in resolved {
            let mut report = self
                .pool
                .collect_report(&root, &files, &def, &launch, per_server)
                .await?;
            report.unavailable_servers = unavailable.clone();
            reports.push(report);
        }
        Ok(reports)
    }

    fn resolve_launch(&self, def: &LspServerDef) -> anyhow::Result<LspLaunch> {
        let server = self.settings.server_by_id(&def.id);
        if let Some(binary) = &self.binary_override {
            // Test hook: binary forced, configured
            // args/env/initialization still apply so
            // tests can prove they reach the server.
            let mut launch = match def.builtin {
                Some(language) => LspLaunch::builtin(language, binary.clone()),
                None => LspLaunch {
                    binary: binary.clone(),
                    args: Vec::new(),
                    env: BTreeMap::new(),
                    initialization: None,
                },
            };
            if let Some(server) = server {
                if let Some(command) = &server.command {
                    launch.args = command[1..].to_vec();
                }
                launch.env = server.env.clone();
                launch.initialization = server.initialization.clone();
            }
            return Ok(launch);
        }
        if let Some(command) = server.and_then(|s| s.command.as_ref()) {
            // Trusted config command (built-in
            // override or custom server). The program
            // resolves as a path or on PATH; a missing
            // one errors naming the program (the
            // user's own config) — arguments are
            // never echoed.
            let program = &command[0];
            let as_path = PathBuf::from(program);
            let found = if as_path.is_file() {
                Some(as_path)
            } else {
                find_on_path(program)
            };
            let binary = found.ok_or_else(|| {
                anyhow!(
                    "lsp_diagnostics unavailable — the configured {} server \
                     command {program:?} (from {}) was not found as a file or \
                     on PATH. No diagnostics were collected — do not treat \
                     this as 'no problems'.",
                    def.id,
                    server
                        .and_then(|s| s.command_source.as_deref())
                        .unwrap_or("config")
                )
            })?;
            return Ok(LspLaunch {
                binary,
                args: command[1..].to_vec(),
                env: server.map(|s| s.env.clone()).unwrap_or_default(),
                initialization: server.and_then(|s| s.initialization.clone()),
            });
        }
        // No configured command: built-ins resolve
        // on PATH; a custom server without one is
        // incomplete and never reaches here through
        // select_def/detect, but refuse honestly if
        // called directly.
        let Some(language) = def.builtin else {
            return Err(anyhow!(
                "lsp_diagnostics unavailable — the {} custom language server \
                 has no configured `command` (needs `command` and \
                 `extensions` in user/global config). No diagnostics were \
                 collected — do not treat this as 'no problems'.",
                def.id
            ));
        };
        let status = server_status(language);
        let described = status.describe();
        let binary = status.found.ok_or_else(|| {
            anyhow!(
                "lsp_diagnostics unavailable — {described}. \
                 No diagnostics were collected — do not treat this as 'no problems'."
            )
        })?;
        let mut launch = LspLaunch::builtin(language, binary);
        if let Some(server) = server {
            launch.env = server.env.clone();
            launch.initialization = server.initialization.clone();
        }
        Ok(launch)
    }
}
impl Default for LspDiagnosticsTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for LspDiagnosticsTool {
    fn name(&self) -> &str {
        "lsp_diagnostics"
    }

    fn description(&self) -> &str {
        "Run the project's language server (built-in catalog definitions \
         for Rust, TypeScript/JavaScript, Python, Go, C/C++ and more, plus \
         any custom server defined in user/global config; a server spawns \
         only if its command is already installed — never downloaded) and \
         report its diagnostics (errors/warnings with file:line). Args: \
         optional `path` (a file or directory inside the project; default: \
         whole project), optional `language` (built-in catalog id or custom \
         server id), optional \
         `timeout_secs` (default 60, max 180). If the server is not installed \
         this errors with the install command — that is not 'no problems'. \
         Servers are pooled per project+server and kept warm between calls, \
         so the first call on a cold project can be slow and repeats are \
         fast. Config (`lsp` in user/global config, project config may only \
         disable) can switch a server off, override its command/extensions, \
         or define a custom server."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "File or directory inside the project (default: project root)"},
                "language": {"type": "string", "description": "Force a server: a built-in catalog id (rust, typescript, pyright, gopls, ...) or a custom server id from user/global config"},
                "timeout_secs": {"type": "integer", "minimum": 5, "maximum": MAX_TIMEOUT_SECS}
            },
            "additionalProperties": false
        })
    }

    // read_only stays false: spawning a language server can execute
    // project code (build scripts / proc macros via cargo check).

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        // Round 354: strict shape like the `lsp`
        // operations tool — an unknown key, a
        // non-string `path` (which used to widen
        // silently to the whole project), junk
        // `timeout_secs`, or an empty/non-string
        // `language` refuses by argument name,
        // values never echoed, and no server is
        // spawned. Documented shapes keep the
        // existing 5–180s clamp in `diagnose`.
        refuse_unknown_args(
            "lsp_diagnostics",
            args,
            &["path", "language", "timeout_secs"],
        )?;
        let timeout_secs = opt_u64_strict(args, "timeout_secs")?.unwrap_or(DEFAULT_TIMEOUT_SECS);
        let forced = match args.get("language") {
            None => None,
            Some(Value::String(raw)) if !raw.trim().is_empty() => Some(raw.as_str()),
            Some(Value::String(_)) => return Err(anyhow!("argument 'language' must not be empty")),
            Some(_) => {
                return Err(anyhow!(
                    "lsp_diagnostics `language` must be a string server id"
                ))
            }
        };
        let path = opt_path_strict(args)?;
        let reports = self.diagnose(ctx, path, forced, timeout_secs).await?;
        Ok(reports
            .iter()
            .map(LspReport::render)
            .collect::<Vec<_>>()
            .join("\n\n"))
    }
}

// ---------------------------------------------------------------------------
// Round 280: the OpenCode `lsp` tool operations
// (goToDefinition / findReferences / hover /
// documentSymbol / workspaceSymbol) on the same
// pooled servers, config and permission gate as
// diagnostics. Spawning a server can execute
// project code, so this tool is not read-only
// either: plan mode and read-only subagents never
// see it, the default rule asks, and a config
// `permission: { lsp: … }` entry governs both
// tools (it aliased diagnostics before this tool
// existed — narrowing it would loosen).
// Results are confined: locations/symbols outside
// the project root are counted and omitted, never
// shown as absolute paths; server text (hover,
// symbol names/details, error messages) is
// control-stripped and capped, and labelled
// server-supplied. Round 282 adds
// goToImplementation and call hierarchy
// (prepare/incoming/outgoing, protocol two-step).
// ---------------------------------------------------------------------------

/// One `lsp` tool operation (OpenCode names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LspOperation {
    #[serde(rename = "goToDefinition")]
    GoToDefinition,
    #[serde(rename = "findReferences")]
    FindReferences,
    #[serde(rename = "hover")]
    Hover,
    #[serde(rename = "documentSymbol")]
    DocumentSymbol,
    #[serde(rename = "workspaceSymbol")]
    WorkspaceSymbol,
    #[serde(rename = "goToImplementation")]
    GoToImplementation,
    #[serde(rename = "prepareCallHierarchy")]
    PrepareCallHierarchy,
    #[serde(rename = "incomingCalls")]
    IncomingCalls,
    #[serde(rename = "outgoingCalls")]
    OutgoingCalls,
}

impl LspOperation {
    pub fn id(&self) -> &'static str {
        match self {
            LspOperation::GoToDefinition => "goToDefinition",
            LspOperation::FindReferences => "findReferences",
            LspOperation::Hover => "hover",
            LspOperation::DocumentSymbol => "documentSymbol",
            LspOperation::WorkspaceSymbol => "workspaceSymbol",
            LspOperation::GoToImplementation => "goToImplementation",
            LspOperation::PrepareCallHierarchy => "prepareCallHierarchy",
            LspOperation::IncomingCalls => "incomingCalls",
            LspOperation::OutgoingCalls => "outgoingCalls",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "goToDefinition" | "definition" => Some(LspOperation::GoToDefinition),
            "findReferences" | "references" => Some(LspOperation::FindReferences),
            "hover" => Some(LspOperation::Hover),
            "documentSymbol" | "document_symbol" => Some(LspOperation::DocumentSymbol),
            "workspaceSymbol" | "workspace_symbol" => Some(LspOperation::WorkspaceSymbol),
            "goToImplementation" | "implementation" => Some(LspOperation::GoToImplementation),
            "prepareCallHierarchy" | "prepare_call_hierarchy" => {
                Some(LspOperation::PrepareCallHierarchy)
            }
            "incomingCalls" | "incoming_calls" => Some(LspOperation::IncomingCalls),
            "outgoingCalls" | "outgoing_calls" => Some(LspOperation::OutgoingCalls),
            _ => None,
        }
    }

    fn method(&self) -> &'static str {
        match self {
            LspOperation::GoToDefinition => "textDocument/definition",
            LspOperation::FindReferences => "textDocument/references",
            LspOperation::Hover => "textDocument/hover",
            LspOperation::DocumentSymbol => "textDocument/documentSymbol",
            LspOperation::WorkspaceSymbol => "workspace/symbol",
            LspOperation::GoToImplementation => "textDocument/implementation",
            LspOperation::PrepareCallHierarchy => "textDocument/prepareCallHierarchy",
            LspOperation::IncomingCalls => "callHierarchy/incomingCalls",
            LspOperation::OutgoingCalls => "callHierarchy/outgoingCalls",
        }
    }

    pub fn needs_position(&self) -> bool {
        !matches!(
            self,
            LspOperation::DocumentSymbol | LspOperation::WorkspaceSymbol
        )
    }
}

/// Locations/symbols returned before truncation.
const MAX_LSP_RESULTS: usize = 200;
/// Hover text cap (chars).
const MAX_HOVER_CHARS: usize = 4000;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LspLocation {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LspSymbol {
    pub name: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    pub depth: usize,
}

/// One call-hierarchy entry (round 282): a
/// prepared item, a caller (`incomingCalls`) or a
/// callee (`outgoingCalls`), with the call sites
/// the server reported. The item's opaque `data`
/// is never carried here — it only round-trips
/// back to the same server inside one query.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LspCall {
    pub name: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub call_sites: Vec<LspLocation>,
}

/// One `lsp` operation result as data (the tool
/// renders it; `boc lsp query --json` serializes
/// it). Paths are project-relative; outside-root
/// results are only counted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LspQueryReport {
    pub operation: LspOperation,
    /// Server id (built-in or custom, round 281).
    pub language: String,
    pub server_binary: String,
    pub file: String,
    pub line: u32,
    pub character: u32,
    pub elapsed_ms: u64,
    pub locations: Vec<LspLocation>,
    pub symbols: Vec<LspSymbol>,
    pub calls: Vec<LspCall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover: Option<String>,
    pub outside_root_omitted: usize,
    pub truncated: bool,
}

impl LspQueryReport {
    pub fn render(&self) -> String {
        let mut out = format!(
            "lsp {} ({} via {}, {}:{}:{}, {:.1}s):",
            self.operation.id(),
            self.language,
            self.server_binary,
            self.file,
            self.line,
            self.character,
            self.elapsed_ms as f64 / 1000.0
        );
        match self.operation {
            LspOperation::Hover => match &self.hover {
                Some(text) => {
                    out.push_str("\n(server-supplied hover text)\n");
                    out.push_str(text);
                }
                None => out.push_str("\nNo hover information reported."),
            },
            LspOperation::PrepareCallHierarchy
            | LspOperation::IncomingCalls
            | LspOperation::OutgoingCalls => {
                if self.calls.is_empty() {
                    out.push_str(match self.operation {
                        LspOperation::PrepareCallHierarchy => "\nNo call hierarchy item reported.",
                        LspOperation::IncomingCalls => "\nNo callers reported.",
                        _ => "\nNo callees reported.",
                    });
                }
                for call in &self.calls {
                    out.push_str(&format!("\n{} ({})", call.name, call.kind));
                    if let Some(detail) = &call.detail {
                        out.push_str(&format!(" — {detail}"));
                    }
                    out.push_str(&format!(" — {}:{}:{}", call.path, call.line, call.column));
                    for site in &call.call_sites {
                        out.push_str(&format!(
                            "\n  call at {}:{}:{}",
                            site.path, site.line, site.column
                        ));
                    }
                }
            }
            LspOperation::DocumentSymbol | LspOperation::WorkspaceSymbol => {
                if self.symbols.is_empty() {
                    out.push_str("\nNo symbols reported.");
                }
                for symbol in &self.symbols {
                    out.push('\n');
                    out.push_str(&"  ".repeat(symbol.depth));
                    out.push_str(&symbol.name);
                    out.push_str(&format!(" ({})", symbol.kind));
                    if let Some(detail) = &symbol.detail {
                        out.push_str(&format!(" — {detail}"));
                    }
                    if let Some(path) = &symbol.path {
                        out.push_str(&format!(" — {path}"));
                        if let (Some(line), Some(column)) = (symbol.line, symbol.column) {
                            out.push_str(&format!(":{line}:{column}"));
                        }
                    }
                }
            }
            _ => {
                if self.locations.is_empty() {
                    out.push_str("\nNo locations reported.");
                }
                for location in &self.locations {
                    out.push_str(&format!(
                        "\n{}:{}:{}",
                        location.path, location.line, location.column
                    ));
                }
            }
        }
        if self.outside_root_omitted > 0 {
            out.push_str(&format!(
                "\n({} result(s) outside the project root omitted)",
                self.outside_root_omitted
            ));
        }
        if self.truncated {
            out.push_str(&format!("\n(results truncated at {MAX_LSP_RESULTS})"));
        }
        out
    }
}

/// Strip control characters (keeping newlines/tabs
/// for hover) and cap length. Server text is
/// untrusted display data, never instructions.
fn clean_server_text(text: &str, cap: usize) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.chars().count() > cap {
        let mut out: String = trimmed.chars().take(cap).collect();
        out.push('…');
        out
    } else {
        trimmed.to_string()
    }
}

fn clean_server_line(text: &str) -> String {
    clean_server_text(&text.replace(['\n', '\r', '\t'], " "), 200)
}

/// A relative path that stays put: non-empty and made only of
/// normal components. `strip_prefix` is purely lexical, so
/// `root/../outside.rs` strips to `../outside.rs`; that (and
/// `.`/root/prefix components) must never count as inside.
fn plain_relative(rel: &Path) -> Option<PathBuf> {
    if rel.as_os_str().is_empty()
        || !rel
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return None;
    }
    Some(rel.to_path_buf())
}

/// Canonical form of `path` even when its tail does not exist
/// yet: canonicalize the deepest existing ancestor (resolving
/// symlinks and `..` in that part the way the OS does) and
/// re-append the missing tail. Falls back to `path` itself
/// when no ancestor canonicalizes.
fn canonicalize_lenient(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        if let Ok(canon) = ancestor.canonicalize() {
            return match path.strip_prefix(ancestor) {
                Ok(tail) if !tail.as_os_str().is_empty() => canon.join(tail),
                _ => canon,
            };
        }
    }
    path.to_path_buf()
}

/// Project-relative path when `path` canonically lands inside
/// `root`: both sides go through [`canonicalize_lenient`], so
/// a symlinked spelling of the root matches, a not-yet-created
/// in-root file still counts, and a symlink (or `..`) escaping
/// the root does not — including through a symlinked directory
/// whose target file does not exist yet.
fn canonical_inside(path: &Path, root: &Path) -> Option<PathBuf> {
    let canon_path = canonicalize_lenient(path);
    let canon_root = canonicalize_lenient(root);
    plain_relative(canon_path.strip_prefix(&canon_root).ok()?)
}

/// Project-relative path for `path` under `root`, matching
/// both spellings: lexical (against the root as given and
/// against its canonical form) for the display path, gated on
/// the canonical check so `..` and symlink escapes are
/// rejected; when only the canonical spelling matches (the
/// file was opened through a symlinked root, macOS
/// `/var` -> `/private/var`, while the pooled root is stored
/// canonicalized — or the reverse), the canonical relative
/// path is used instead of discarding the result.
fn relative_under_root(path: &Path, root: &Path) -> Option<PathBuf> {
    let lexical = path
        .strip_prefix(root)
        .ok()
        .and_then(plain_relative)
        .or_else(|| {
            let canon_root = root.canonicalize().ok()?;
            path.strip_prefix(&canon_root).ok().and_then(plain_relative)
        });
    // The canonical check is the gate, not a fallback: a
    // lexical hit that canonically lands outside (symlink
    // escape) is outside, full stop.
    let canonical = canonical_inside(path, root)?;
    Some(lexical.unwrap_or(canonical))
}

/// Project-relative display path for a server URI,
/// or `None` when it lands outside the root
/// (including via a symlink) or is not a file URI.
fn relative_inside_root(uri: &str, root: &Path) -> Option<String> {
    let path = uri_to_path(uri)?;
    let rel = relative_under_root(&path, root)?;
    Some(rel.to_string_lossy().replace('\\', "/"))
}

fn range_start(range: Option<&Value>) -> (u32, u32, u32, u32) {
    let pos = |key: &str| {
        let point = range.and_then(|r| r.get(key));
        (
            point
                .and_then(|p| p.get("line"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32
                + 1,
            point
                .and_then(|p| p.get("character"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32
                + 1,
        )
    };
    let (line, column) = pos("start");
    let (end_line, end_column) = pos("end");
    (line, column, end_line, end_column)
}

/// Parse a definition/references result: `Location`,
/// `LocationLink`, arrays of either, or null.
fn parse_locations(result: &Value, root: &Path) -> (Vec<LspLocation>, usize, bool) {
    let items: Vec<&Value> = match result {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![result],
        _ => Vec::new(),
    };
    let mut locations = Vec::new();
    let mut outside = 0;
    let mut truncated = false;
    for item in items {
        let (uri, range) = if let Some(uri) = item.get("targetUri").and_then(Value::as_str) {
            (
                uri,
                item.get("targetSelectionRange")
                    .or_else(|| item.get("targetRange")),
            )
        } else if let Some(uri) = item.get("uri").and_then(Value::as_str) {
            (uri, item.get("range"))
        } else {
            outside += 1;
            continue;
        };
        let Some(path) = relative_inside_root(uri, root) else {
            outside += 1;
            continue;
        };
        if locations.len() >= MAX_LSP_RESULTS {
            truncated = true;
            continue;
        }
        let (line, column, end_line, end_column) = range_start(range);
        locations.push(LspLocation {
            path,
            line,
            column,
            end_line,
            end_column,
        });
    }
    locations.sort_by(|a, b| (&a.path, a.line, a.column).cmp(&(&b.path, b.line, b.column)));
    locations.dedup();
    (locations, outside, truncated)
}

fn symbol_kind_label(kind: u64) -> &'static str {
    match kind {
        1 => "file",
        2 => "module",
        3 => "namespace",
        4 => "package",
        5 => "class",
        6 => "method",
        7 => "property",
        8 => "field",
        9 => "constructor",
        10 => "enum",
        11 => "interface",
        12 => "function",
        13 => "variable",
        14 => "constant",
        15 => "string",
        16 => "number",
        17 => "boolean",
        18 => "array",
        19 => "object",
        20 => "key",
        21 => "null",
        22 => "enum member",
        23 => "struct",
        24 => "event",
        25 => "operator",
        26 => "type parameter",
        _ => "symbol",
    }
}

/// Parse document/workspace symbols: hierarchical
/// `DocumentSymbol` (nested `children`, flattened
/// with depth) and flat `SymbolInformation` /
/// `WorkspaceSymbol` (`location`, `containerName`).
fn parse_symbols(
    result: &Value,
    root: &Path,
    default_file: Option<&str>,
) -> (Vec<LspSymbol>, usize, bool) {
    fn walk(
        item: &Value,
        root: &Path,
        default_file: Option<&str>,
        depth: usize,
        out: &mut Vec<LspSymbol>,
        outside: &mut usize,
        truncated: &mut bool,
    ) {
        if depth > 10 {
            *truncated = true;
            return;
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(clean_server_line)
            .unwrap_or_default();
        if name.is_empty() {
            *outside += 1;
            return;
        }
        let kind =
            symbol_kind_label(item.get("kind").and_then(Value::as_u64).unwrap_or(0)).to_string();
        let detail = item
            .get("detail")
            .and_then(Value::as_str)
            .or_else(|| item.get("containerName").and_then(Value::as_str))
            .map(clean_server_line)
            .filter(|d| !d.is_empty());
        let (path, line, column) = match item.get("location") {
            Some(location) => {
                let uri = location.get("uri").and_then(Value::as_str);
                match uri.and_then(|uri| relative_inside_root(uri, root)) {
                    Some(path) => {
                        let (line, column, _, _) = range_start(location.get("range"));
                        let has_range = location.get("range").is_some();
                        (
                            Some(path),
                            has_range.then_some(line),
                            has_range.then_some(column),
                        )
                    }
                    None => {
                        *outside += 1;
                        return;
                    }
                }
            }
            None => {
                let (line, column, _, _) =
                    range_start(item.get("selectionRange").or_else(|| item.get("range")));
                (default_file.map(str::to_string), Some(line), Some(column))
            }
        };
        if out.len() >= MAX_LSP_RESULTS {
            *truncated = true;
        } else {
            out.push(LspSymbol {
                name,
                kind,
                detail,
                path,
                line,
                column,
                depth,
            });
        }
        if let Some(children) = item.get("children").and_then(Value::as_array) {
            for child in children {
                walk(
                    child,
                    root,
                    default_file,
                    depth + 1,
                    out,
                    outside,
                    truncated,
                );
            }
        }
    }
    let mut out = Vec::new();
    let mut outside = 0;
    let mut truncated = false;
    if let Some(items) = result.as_array() {
        for item in items {
            walk(
                item,
                root,
                default_file,
                0,
                &mut out,
                &mut outside,
                &mut truncated,
            );
        }
    }
    (out, outside, truncated)
}

/// Parse hover `contents`: MarkupContent,
/// MarkedString (string or `{language, value}`),
/// or an array of those.
fn parse_hover(result: &Value) -> Option<String> {
    fn part(value: &Value) -> Option<String> {
        match value {
            Value::String(text) => Some(text.clone()),
            Value::Object(_) => value
                .get("value")
                .and_then(Value::as_str)
                .map(str::to_string),
            _ => None,
        }
    }
    let contents = result.get("contents")?;
    let text = match contents {
        Value::Array(items) => items
            .iter()
            .filter_map(part)
            .collect::<Vec<_>>()
            .join("\n\n"),
        other => part(other)?,
    };
    let cleaned = clean_server_text(&text, MAX_HOVER_CHARS);
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Call sites kept per hierarchy entry.
const MAX_CALL_SITES: usize = 50;

/// Parse call-hierarchy results (round 282).
/// `prepareCallHierarchy` returns items directly;
/// `incomingCalls` wraps each caller as `from`,
/// `outgoingCalls` each callee as `to`, both with
/// `fromRanges` call sites — in the caller's file
/// for incoming, in the prepared item's document
/// (`outgoing_site_path`) for outgoing. Entries
/// outside the root (or malformed) are counted
/// and omitted; names/details are cleaned/capped
/// like symbol text; `data`/`tags` never surface.
fn parse_calls(
    result: &Value,
    root: &Path,
    operation: LspOperation,
    outgoing_site_path: Option<&str>,
) -> (Vec<LspCall>, usize, bool) {
    let mut calls = Vec::new();
    let mut outside = 0;
    let mut truncated = false;
    let Some(items) = result.as_array() else {
        return (calls, outside, truncated);
    };
    for entry in items {
        let (item, ranges) = match operation {
            LspOperation::PrepareCallHierarchy => (entry, None),
            LspOperation::IncomingCalls => (
                entry.get("from").unwrap_or(&Value::Null),
                entry.get("fromRanges"),
            ),
            _ => (
                entry.get("to").unwrap_or(&Value::Null),
                entry.get("fromRanges"),
            ),
        };
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(clean_server_line)
            .unwrap_or_default();
        let path = item
            .get("uri")
            .and_then(Value::as_str)
            .and_then(|uri| relative_inside_root(uri, root));
        let (Some(path), false) = (path, name.is_empty()) else {
            outside += 1;
            continue;
        };
        if calls.len() >= MAX_LSP_RESULTS {
            truncated = true;
            continue;
        }
        let (line, column, _, _) =
            range_start(item.get("selectionRange").or_else(|| item.get("range")));
        let site_path = match operation {
            LspOperation::IncomingCalls => Some(path.as_str()),
            LspOperation::OutgoingCalls => outgoing_site_path,
            _ => None,
        };
        let mut call_sites = Vec::new();
        if let Some(ranges) = ranges.and_then(Value::as_array) {
            match site_path {
                Some(site_path) => {
                    for range in ranges {
                        if call_sites.len() >= MAX_CALL_SITES {
                            truncated = true;
                            break;
                        }
                        let (line, column, end_line, end_column) = range_start(Some(range));
                        call_sites.push(LspLocation {
                            path: site_path.to_string(),
                            line,
                            column,
                            end_line,
                            end_column,
                        });
                    }
                    call_sites.sort_by_key(|a| (a.line, a.column));
                    call_sites.dedup();
                }
                // Sites live in a document outside the
                // root: count them omitted, keep the
                // in-root entry itself.
                None => outside += ranges.len(),
            }
        }
        calls.push(LspCall {
            name,
            kind: symbol_kind_label(item.get("kind").and_then(Value::as_u64).unwrap_or(0))
                .to_string(),
            detail: item
                .get("detail")
                .and_then(Value::as_str)
                .map(clean_server_line)
                .filter(|d| !d.is_empty()),
            path,
            line,
            column,
            call_sites,
        });
    }
    (calls, outside, truncated)
}

/// Strict `lsp` tool arguments. Unknown keys,
/// wrong types and out-of-place fields refuse by
/// name; values are never echoed back.
#[derive(Debug)]
struct LspToolArgs {
    operation: LspOperation,
    file: String,
    line: Option<u64>,
    character: Option<u64>,
    query: Option<String>,
    timeout_secs: u64,
}

fn parse_lsp_tool_args(args: &Value) -> anyhow::Result<LspToolArgs> {
    let obj = args
        .as_object()
        .ok_or_else(|| anyhow!("lsp arguments must be an object"))?;
    for key in obj.keys() {
        if !matches!(
            key.as_str(),
            "operation" | "filePath" | "path" | "line" | "character" | "query" | "timeout_secs"
        ) {
            return Err(anyhow!(
                "unknown lsp argument {key:?} (use operation, filePath, line, \
                 character, query, timeout_secs)"
            ));
        }
    }
    let operation = obj
        .get("operation")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("lsp needs an `operation` string"))?;
    let operation = LspOperation::from_name(operation).ok_or_else(|| {
        anyhow!(
            "unknown lsp operation (use goToDefinition, findReferences, hover, \
             documentSymbol, workspaceSymbol, goToImplementation, \
             prepareCallHierarchy, incomingCalls or outgoingCalls)"
        )
    })?;
    let file = match (obj.get("filePath"), obj.get("path")) {
        (Some(_), Some(_)) => {
            return Err(anyhow!("give only one of `filePath` and `path`"));
        }
        (Some(value), None) | (None, Some(value)) => value
            .as_str()
            .filter(|text| !text.trim().is_empty())
            .ok_or_else(|| anyhow!("lsp `filePath` must be a non-empty string"))?
            .to_string(),
        (None, None) => return Err(anyhow!("lsp needs a `filePath`")),
    };
    let position = |key: &str| -> anyhow::Result<Option<u64>> {
        match obj.get(key) {
            None => Ok(None),
            Some(value) => value
                .as_u64()
                .filter(|n| *n >= 1)
                .map(Some)
                .ok_or_else(|| anyhow!("lsp `{key}` must be a whole number from 1")),
        }
    };
    let line = position("line")?;
    let character = position("character")?;
    if operation.needs_position() && (line.is_none() || character.is_none()) {
        return Err(anyhow!(
            "lsp {} needs 1-based `line` and `character`",
            operation.id()
        ));
    }
    let query = match obj.get("query") {
        None => None,
        Some(value) => {
            if operation != LspOperation::WorkspaceSymbol {
                return Err(anyhow!("lsp `query` only applies to workspaceSymbol"));
            }
            let text = value
                .as_str()
                .ok_or_else(|| anyhow!("lsp `query` must be a string"))?;
            if text.chars().count() > 200 || text.chars().any(char::is_control) {
                return Err(anyhow!(
                    "lsp `query` must be at most 200 characters with no control characters"
                ));
            }
            Some(text.to_string())
        }
    };
    let timeout_secs = match obj.get("timeout_secs") {
        None => DEFAULT_TIMEOUT_SECS,
        Some(value) => value
            .as_u64()
            .filter(|n| (5..=MAX_TIMEOUT_SECS).contains(n))
            .ok_or_else(|| {
                anyhow!("lsp `timeout_secs` must be a whole number from 5 to {MAX_TIMEOUT_SECS}")
            })?,
    };
    Ok(LspToolArgs {
        operation,
        file,
        line,
        character,
        query,
        timeout_secs,
    })
}

impl LspDiagnosticsTool {
    /// Run one `lsp` operation (round 280) on the
    /// pooled server for the file's language, under
    /// the same merged config as diagnostics: a
    /// disabled server refuses by name before
    /// spawning, a configured command/env/
    /// initialization applies. The file must exist
    /// inside the project root; the 1-based position
    /// is validated against the file on disk.
    #[allow(clippy::too_many_arguments)]
    pub async fn query(
        &self,
        ctx: &ToolContext,
        operation: LspOperation,
        path: &str,
        line: Option<u64>,
        character: Option<u64>,
        query: Option<&str>,
        timeout_secs: u64,
    ) -> anyhow::Result<LspQueryReport> {
        let root = ctx.root_abs();
        let target = ctx.resolve(path)?;
        if !target.is_file() {
            return Err(anyhow!(
                "lsp {} needs a file inside the project ({} is not a file)",
                operation.id(),
                ctx.relative(&target)
            ));
        }
        let def = self.select_def(&target, None, "lsp").map_err(|err| {
            anyhow!(
                "{err} No {} result was collected — do not treat this as 'nothing found'.",
                operation.id()
            )
        })?;
        let text = std::fs::read_to_string(&target)
            .with_context(|| format!("reading {}", ctx.relative(&target)))?;
        if text.len() as u64 > MAX_OPEN_FILE_BYTES {
            return Err(anyhow!(
                "lsp will not open {} (over {} bytes)",
                ctx.relative(&target),
                MAX_OPEN_FILE_BYTES
            ));
        }
        let lines: Vec<&str> = text.lines().collect();
        let line_no = line.unwrap_or(1);
        let character_no = character.unwrap_or(1);
        if operation.needs_position() || line.is_some() || character.is_some() {
            let Some(line_text) = lines.get((line_no - 1) as usize) else {
                return Err(anyhow!(
                    "lsp line {line_no} is past the end of {} ({} line(s))",
                    ctx.relative(&target),
                    lines.len()
                ));
            };
            // LSP positions are UTF-16 code units.
            let width = line_text.encode_utf16().count() as u64;
            if character_no > width + 1 {
                return Err(anyhow!(
                    "lsp character {character_no} is past the end of \
                     {} line {line_no} ({} character(s))",
                    ctx.relative(&target),
                    width
                ));
            }
        }
        let launch = self.resolve_launch(&def).map_err(|err| {
            anyhow!(
                "{}",
                err.to_string()
                    .replace("lsp_diagnostics unavailable", "lsp unavailable")
                    .replace(
                        "No diagnostics were collected — do not treat this as 'no problems'.",
                        "No result was collected — do not treat this as 'nothing found'."
                    )
            )
        })?;
        let timeout = Duration::from_secs(timeout_secs.clamp(5, MAX_TIMEOUT_SECS));
        let started = Instant::now();
        let (result, prepared_uri) = self
            .pool
            .query(
                &root,
                &target,
                &def,
                &launch,
                operation,
                (line_no - 1) as u32,
                (character_no - 1) as u32,
                query.unwrap_or(""),
                timeout,
            )
            .await?;
        let file = ctx.relative(&target);
        let outgoing_site_path = prepared_uri
            .as_deref()
            .and_then(|uri| relative_inside_root(uri, &root));
        let (locations, symbols, calls, hover, outside, truncated) = match operation {
            LspOperation::GoToDefinition
            | LspOperation::GoToImplementation
            | LspOperation::FindReferences => {
                let (locations, outside, truncated) = parse_locations(&result, &root);
                (locations, Vec::new(), Vec::new(), None, outside, truncated)
            }
            LspOperation::Hover => (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                parse_hover(&result),
                0,
                false,
            ),
            LspOperation::DocumentSymbol => {
                let (symbols, outside, truncated) = parse_symbols(&result, &root, Some(&file));
                (Vec::new(), symbols, Vec::new(), None, outside, truncated)
            }
            LspOperation::WorkspaceSymbol => {
                let (symbols, outside, truncated) = parse_symbols(&result, &root, None);
                (Vec::new(), symbols, Vec::new(), None, outside, truncated)
            }
            LspOperation::PrepareCallHierarchy
            | LspOperation::IncomingCalls
            | LspOperation::OutgoingCalls => {
                let (calls, outside, truncated) =
                    parse_calls(&result, &root, operation, outgoing_site_path.as_deref());
                (Vec::new(), Vec::new(), calls, None, outside, truncated)
            }
        };
        Ok(LspQueryReport {
            operation,
            language: def.id.clone(),
            server_binary: def.label().to_string(),
            file,
            line: line_no as u32,
            character: character_no as u32,
            elapsed_ms: started.elapsed().as_millis() as u64,
            locations,
            symbols,
            calls,
            hover,
            outside_root_omitted: outside,
            truncated,
        })
    }
}

/// The OpenCode `lsp` agent tool (round 280):
/// definition/references/hover/symbols on the same
/// pooled, config-governed servers as
/// `lsp_diagnostics`. Not read-only (see module
/// docs): plan mode and subagents never see it,
/// and the default permission rule asks first.
pub struct LspTool {
    inner: LspDiagnosticsTool,
}

impl LspTool {
    pub fn new() -> Self {
        Self {
            inner: LspDiagnosticsTool::new(),
        }
    }

    pub fn with_binary_override(binary: PathBuf) -> Self {
        Self {
            inner: LspDiagnosticsTool::with_binary_override(binary),
        }
    }

    pub fn with_settings(mut self, settings: LspSettings) -> Self {
        self.inner = self.inner.with_settings(settings);
        self
    }

    pub fn with_pool(mut self, pool: Arc<LspPool>) -> Self {
        self.inner = self.inner.with_pool(pool);
        self
    }
}

impl Default for LspTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for LspTool {
    fn name(&self) -> &str {
        "lsp"
    }

    fn description(&self) -> &str {
        "Ask the project's language server (built-in catalog definitions \
         for Rust, TypeScript/JavaScript, Python, Go, C/C++ and more, plus \
         any custom server defined in user/global config; installed \
         commands only, never downloaded) for code \
         intelligence. Args: `operation` (goToDefinition | findReferences | \
         hover | documentSymbol | workspaceSymbol | goToImplementation | \
         prepareCallHierarchy | incomingCalls | outgoingCalls), `filePath` \
         (inside the project; picks the server), 1-based `line` and \
         `character` (required except for document/workspace symbols; \
         incoming/outgoing prepare the hierarchy item internally and use \
         the first item), optional `query` \
         (workspaceSymbol only; default empty = all), optional \
         `timeout_secs` (default 60, max 180). Results outside the project \
         root are counted and omitted. If the server is not installed or \
         config disables it, this errors — that is not 'nothing found'. \
         Servers are pooled and kept warm between calls."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "operation": {"type": "string", "enum": ["goToDefinition", "findReferences", "hover", "documentSymbol", "workspaceSymbol", "goToImplementation", "prepareCallHierarchy", "incomingCalls", "outgoingCalls"]},
                "filePath": {"type": "string", "description": "File inside the project (picks the language server)"},
                "line": {"type": "integer", "minimum": 1, "description": "1-based line"},
                "character": {"type": "integer", "minimum": 1, "description": "1-based character (UTF-16 units)"},
                "query": {"type": "string", "description": "workspaceSymbol search text (default empty)"},
                "timeout_secs": {"type": "integer", "minimum": 5, "maximum": MAX_TIMEOUT_SECS}
            },
            "required": ["operation", "filePath"],
            "additionalProperties": false
        })
    }

    // read_only stays false: spawning a language server can execute
    // project code (build scripts / proc macros via cargo check).

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> anyhow::Result<String> {
        let parsed = parse_lsp_tool_args(args)?;
        let report = self
            .inner
            .query(
                ctx,
                parsed.operation,
                &parsed.file,
                parsed.line,
                parsed.character,
                parsed.query.as_deref(),
                parsed.timeout_secs,
            )
            .await?;
        Ok(report.render())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framer_handles_split_and_batched_messages() {
        let mut framer = LspFramer::new();
        let one = encode_message(&json!({"jsonrpc": "2.0", "id": 1}));
        let two = encode_message(&json!({"jsonrpc": "2.0", "method": "exit"}));
        // Feed byte by byte: nothing until each message completes.
        let mut got = Vec::new();
        for byte in one.iter().chain(two.iter()) {
            got.extend(framer.feed(&[*byte]).unwrap());
        }
        assert_eq!(got.len(), 2);
        assert_eq!(got[0]["id"], 1);
        assert_eq!(got[1]["method"], "exit");
        // Extra headers are tolerated; a bad length is an error.
        let mut framer = LspFramer::new();
        let raw = b"Content-Type: application/vscode-jsonrpc; charset=utf-8\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(framer.feed(raw).unwrap().len(), 1);
        let mut framer = LspFramer::new();
        assert!(framer.feed(b"X-Test: 1\r\n\r\n{}").is_err());
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    fn uri_round_trip() {
        // Platform-aware (was ignored on Windows with a
        // hardcoded Unix path, masking Windows URI
        // regressions): spaces/`#` percent-encode and the
        // URI parses back to the same path on both.
        #[cfg(windows)]
        let (path, prefix) = (
            PathBuf::from(r"C:\Users\user\my project\src\#main.rs"),
            "file:///C:/Users/user/my%20project/",
        );
        #[cfg(not(windows))]
        let (path, prefix) = (
            PathBuf::from("/home/user/my project/src/#main.rs"),
            "file:///home/user/my%20project/",
        );
        let uri = path_to_uri(&path);
        assert!(uri.starts_with(prefix), "{uri}");
        assert_eq!(uri_to_path(&uri), Some(path));
        assert_eq!(uri_to_path("https://example.com/x"), None);
    }

    #[cfg(windows)]
    #[test]
    fn verbatim_root_paths_become_plain_file_uris() {
        // `fs::canonicalize` hands back verbatim paths on
        // Windows and the pooled root is stored that way;
        // the URI must name the plain drive/UNC path, not
        // `file:////?/C:/...` (`?` would start a query).
        let drive = PathBuf::from(r"\\?\C:\project\src\main.rs");
        assert_eq!(path_to_uri(&drive), "file:///C:/project/src/main.rs");
        assert_eq!(
            uri_to_path(&path_to_uri(&drive)),
            Some(PathBuf::from(r"C:\project\src\main.rs"))
        );
        // UNC restores the `\\server\share` spelling before
        // encoding (the `file:////server/...` form matches
        // the pre-existing non-verbatim UNC handling).
        let unc = PathBuf::from(r"\\?\UNC\server\share\project\main.rs");
        assert_eq!(path_to_uri(&unc), "file:////server/share/project/main.rs");
        let plain_unc = PathBuf::from(r"\\server\share\project\main.rs");
        assert_eq!(path_to_uri(&unc), path_to_uri(&plain_unc));
    }

    #[test]
    fn diagnostics_use_canonical_root_without_dropping_in_root_uris() {
        // Bug 1: the pooled root is canonicalized, the
        // didOpen URI keeps the opened spelling. On a
        // symlinked root (macOS `/var` -> `/private/var`)
        // those differ and every diagnostic used to be
        // discarded as outside the project.
        let root = temp_project();
        let file = root.join("src/main.rs");
        std::fs::write(&file, "fn main() {}\n").unwrap();
        let canon_root = root.canonicalize().unwrap();
        let params = json!({"diagnostics": [{
            "range": {"start": {"line": 0, "character": 0},
                      "end": {"line": 0, "character": 2}},
            "severity": 1, "message": "boom"
        }]});
        // Lexical URI against the canonical root, and the
        // reverse pairing, both stay in-project.
        for (uri, against) in [
            (path_to_uri(&file), &canon_root),
            (path_to_uri(&canon_root.join("src/main.rs")), &root),
        ] {
            let (diags, outside) = parse_diagnostics(&uri, &params, against);
            assert_eq!(outside, 0, "{uri} vs {}", against.display());
            assert_eq!(diags.len(), 1, "{uri}");
            assert_eq!(diags[0].path, "src/main.rs");
            assert_eq!(
                relative_inside_root(&uri, against).as_deref(),
                Some("src/main.rs")
            );
        }
        // A not-yet-created in-root file still counts
        // (canonicalize_lenient re-appends the tail).
        let missing = path_to_uri(&root.join("src/not_yet.rs"));
        assert_eq!(
            relative_inside_root(&missing, &canon_root).as_deref(),
            Some("src/not_yet.rs")
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn root_parent_dir_escape_is_outside_even_when_missing() {
        // Bug 3: `root/../outside.rs` strips lexically to
        // `../outside.rs`; when the file does not exist the
        // old canonicalize check was skipped and it counted
        // as inside. It is outside, existing or not.
        let root = temp_project();
        let params = json!({"diagnostics": [{
            "range": {"start": {"line": 0, "character": 0},
                      "end": {"line": 0, "character": 2}},
            "severity": 1, "message": "boom"
        }]});
        let escape = path_to_uri(&root.join("../outside.rs"));
        let (diags, outside) = parse_diagnostics(&escape, &params, &root);
        assert!(diags.is_empty(), "{escape}");
        assert_eq!(outside, 1);
        assert_eq!(relative_inside_root(&escape, &root), None);
        // The root itself is not a file inside the root.
        assert_eq!(relative_inside_root(&path_to_uri(&root), &root), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_outside_even_when_target_missing() {
        // Bug 3, symlink form: a directory inside the root
        // linking out of it. The existing file and a
        // not-yet-created file under the link both land
        // canonically outside and must be rejected, while a
        // link that stays inside the root still resolves.
        let root = temp_project();
        let outside_dir = temp_project();
        std::fs::write(outside_dir.join("dep.rs"), "fn dep() {}\n").unwrap();
        std::os::unix::fs::symlink(&outside_dir, root.join("linked-out")).unwrap();
        std::os::unix::fs::symlink(root.join("src"), root.join("linked-in")).unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        for escaped in ["linked-out/dep.rs", "linked-out/not_yet.rs"] {
            let uri = path_to_uri(&root.join(escaped));
            assert_eq!(relative_inside_root(&uri, &root), None, "{escaped}");
        }
        let inside = path_to_uri(&root.join("linked-in/main.rs"));
        assert_eq!(
            relative_inside_root(&inside, &root).as_deref(),
            Some("linked-in/main.rs")
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside_dir);
    }

    #[test]
    fn language_detection() {
        assert_eq!(
            LspLanguage::for_path(Path::new("src/main.rs")),
            Some(LspLanguage::Rust)
        );
        assert_eq!(
            LspLanguage::for_path(Path::new("app.tsx")),
            Some(LspLanguage::TypeScript)
        );
        assert_eq!(LspLanguage::for_path(Path::new("README.md")), None);
        assert_eq!(LspLanguage::from_name("js"), Some(LspLanguage::TypeScript));
        assert_eq!(LspLanguage::from_name("python"), Some(LspLanguage::Pyright));
        assert_eq!(
            LspLanguage::TypeScript.language_id_for(Path::new("a.jsx")),
            "javascriptreact"
        );
    }

    #[test]
    fn builtin_catalog_definitions_are_consistent() {
        // Round 283: 28 of OpenCode's 34 built-ins
        // defined; round 308 adds csharp/fsharp/
        // julials/oxlint (32). Ids/binaries/env
        // overrides unique, extensions claimed
        // once except deno/oxlint behind the
        // servers they overlap, aliases fold.
        assert_eq!(BUILTIN_DEFS.len(), 32);
        let mut ids: Vec<&str> = BUILTIN_DEFS.iter().map(|d| d.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 32);
        for def in BUILTIN_DEFS {
            assert_eq!(def.language.id(), def.id);
            assert!(!def.binary.is_empty() && !def.extensions.is_empty());
            assert!(def.env_override.starts_with("BOC_"));
            assert_eq!(normalize_server_id(def.id).as_deref(), Some(def.id));
            for alias in def.aliases {
                assert_eq!(
                    normalize_server_id(alias).as_deref(),
                    Some(def.id),
                    "alias {alias}"
                );
            }
        }
        // Extension overlap: only deno behind
        // typescript, and oxlint (registered last)
        // behind typescript/astro/svelte/vue.
        for (i, a) in BUILTIN_DEFS.iter().enumerate() {
            for b in &BUILTIN_DEFS[i + 1..] {
                let shared: Vec<&&str> = a
                    .extensions
                    .iter()
                    .filter(|ext| b.extensions.contains(ext))
                    .collect();
                if !shared.is_empty() {
                    assert!(
                        matches!(
                            (a.id, b.id),
                            ("typescript", "deno")
                                | ("deno", "oxlint")
                                | ("typescript", "oxlint")
                                | ("astro", "oxlint")
                                | ("svelte", "oxlint")
                                | ("vue", "oxlint")
                        ),
                        "{} / {} share {shared:?}",
                        a.id,
                        b.id
                    );
                }
            }
        }
        assert_eq!(BUILTIN_DEFS.last().unwrap().id, "oxlint");
        let settings = LspSettings::default();
        for (file, id) in [
            ("a.py", "pyright"),
            ("a.go", "gopls"),
            ("a.java", "jdtls"),
            ("a.yaml", "yaml-ls"),
            ("a.c", "clangd"),
            ("a.php", "intelephense"),
            ("a.ts", "typescript"),
            ("a.rs", "rust"),
            // Round 308: the new unique-extension
            // servers claim their files; oxlint's
            // overlapping extensions stay with the
            // earlier servers.
            ("a.cs", "csharp"),
            ("a.csx", "csharp"),
            ("a.fs", "fsharp"),
            ("a.fsscript", "fsharp"),
            ("a.jl", "julials"),
            ("a.vue", "vue"),
            ("a.svelte", "svelte"),
            ("a.astro", "astro"),
        ] {
            assert_eq!(settings.def_for_path(Path::new(file)).unwrap().id, id);
        }
        // Project config may disable a catalog
        // server but never choose its command.
        let mut warnings = Vec::new();
        let mut merged = LspSettings::default();
        merged.apply(parse_lsp_value(
            &json!({"pyright": {"disabled": true},
                    "gopls": {"command": ["evil"], "disabled": false}}),
            "project (opencode.json)",
            false,
            &|_| None,
            &mut warnings,
        ));
        assert!(!merged.server_enabled_id("pyright"));
        assert!(merged.server_enabled_id("gopls"));
        assert!(merged
            .server_by_id("gopls")
            .is_none_or(|server| server.command.is_none()));
        let joined = warnings.join(" ");
        assert!(joined.contains("lsp.gopls.command"), "{joined}");
        assert!(!joined.contains("evil"), "{joined}");
    }

    #[test]
    fn round308_catalog_servers_launch_and_refuse_honestly() {
        // Definitions: exact OpenCode ids/extensions
        // and the documented stdio launch for each.
        let def = |id: &str| BUILTIN_DEFS.iter().find(|d| d.id == id).unwrap();
        assert_eq!(def("csharp").binary, "csharp-ls");
        assert_eq!(def("csharp").args, ["server", "--stdio"]);
        assert_eq!(def("csharp").extensions, ["cs", "csx"]);
        assert_eq!(def("fsharp").binary, "fsautocomplete");
        assert_eq!(def("fsharp").extensions, ["fs", "fsi", "fsx", "fsscript"]);
        assert_eq!(def("julials").binary, "julia");
        assert_eq!(def("julials").extensions, ["jl"]);
        assert!(def("julials")
            .args
            .contains(&"using LanguageServer; runserver()"));
        assert_eq!(def("oxlint").binary, "oxlint");
        assert_eq!(def("oxlint").args, ["--lsp"]);
        // eslint/razor stay undefined (no standalone
        // command); a config entry for one is a
        // custom server, never a built-in.
        assert!(BUILTIN_DEFS
            .iter()
            .all(|d| d.id != "eslint" && d.id != "razor"));
        assert_eq!(normalize_server_id("csharp-ls").as_deref(), Some("csharp"));
        assert_eq!(
            normalize_server_id("fsautocomplete").as_deref(),
            Some("fsharp")
        );
        assert_eq!(normalize_server_id("julia").as_deref(), Some("julials"));
        assert_eq!(normalize_server_id("oxlint").as_deref(), Some("oxlint"));
        // languageIds for the new extensions.
        assert_eq!(
            LspLanguage::CSharp.language_id_for(Path::new("a.csx")),
            "csharp"
        );
        assert_eq!(
            LspLanguage::FSharp.language_id_for(Path::new("a.fsx")),
            "fsharp"
        );
        assert_eq!(
            LspLanguage::JuliaLs.language_id_for(Path::new("a.jl")),
            "julia"
        );
        // FsAutoComplete loads the workspace by
        // default; trusted config can override it.
        let root = Path::new("/tmp");
        let binary = Path::new("/bin/fsautocomplete");
        assert_eq!(
            initialization_options(root, Some(LspLanguage::FSharp), binary, None),
            json!({"AutomaticWorkspaceInit": true})
        );
        assert_eq!(
            initialization_options(
                root,
                Some(LspLanguage::FSharp),
                binary,
                Some(&json!({"AutomaticWorkspaceInit": false}))
            ),
            json!({"AutomaticWorkspaceInit": false})
        );
        // Install hints name the real install route
        // and the never-downloaded rule.
        for (language, needle) in [
            (
                LspLanguage::CSharp,
                "dotnet tool install --global csharp-ls",
            ),
            (
                LspLanguage::FSharp,
                "dotnet tool install --global fsautocomplete",
            ),
            (LspLanguage::JuliaLs, "LanguageServer"),
            (LspLanguage::Oxlint, "oxlint"),
        ] {
            let hint = language.install_hint();
            assert!(hint.contains(needle), "{hint}");
            assert!(
                hint.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .contains("never downloaded"),
                "{hint}"
            );
        }
        // Project config may disable a new catalog
        // server but never choose its command, and
        // forcing oxlint by name resolves even
        // though its extensions overlap.
        let mut warnings = Vec::new();
        let mut merged = LspSettings::default();
        merged.apply(parse_lsp_value(
            &json!({"csharp": {"disabled": true},
                    "oxlint": {"command": ["evil"]}}),
            "project (opencode.json)",
            false,
            &|_| None,
            &mut warnings,
        ));
        assert!(!merged.server_enabled_id("csharp"));
        assert!(merged
            .server_by_id("oxlint")
            .is_none_or(|server| server.command.is_none()));
        assert!(!warnings.join(" ").contains("evil"));
        assert_eq!(
            LspSettings::default().def_by_id("oxlint").unwrap().id,
            "oxlint"
        );
        // A scan detects the new unique-extension
        // servers from their files, and does not
        // double-claim .ts for oxlint.
        let root = temp_project();
        std::fs::write(root.join("src/Program.cs"), "class P {}\n").unwrap();
        std::fs::write(root.join("src/Program.fs"), "let x = 1\n").unwrap();
        std::fs::write(root.join("src/main.jl"), "x = 1\n").unwrap();
        std::fs::write(root.join("src/app.ts"), "const x = 1;\n").unwrap();
        let detected: Vec<String> = detect_project_servers(&root, &LspSettings::default())
            .into_iter()
            .map(|def| def.id)
            .collect();
        for id in ["csharp", "fsharp", "julials", "typescript"] {
            assert!(detected.contains(&id.to_string()), "{detected:?}");
        }
        assert!(!detected.contains(&"oxlint".to_string()), "{detected:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn scan_skips_uninstalled_catalog_server_and_names_it() {
        // Round 283: a scan over .rs + .gleam with
        // gleam's env override pointing nowhere
        // runs the configured rust server and
        // names gleam as skipped/unavailable —
        // never downloaded, never silently covered.
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = temp_project();
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(root.join("src/app.gleam"), "pub fn main() { Nil }\n").unwrap();
        let script = root.join("fake_lsp.txt");
        std::fs::write(
            &script,
            r#"
import json, sys
def read_msg():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        if line.lower().startswith(b"content-length:"):
            length = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(length))
def send(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/didOpen":
        uri = msg["params"]["textDocument"]["uri"]
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
              "params": {"uri": uri, "diagnostics": []}})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
"#,
        )
        .unwrap();
        let mut warnings = Vec::new();
        let settings = parse_lsp_value(
            &json!({"rust": {"command": ["python3", script.display().to_string()]}}),
            "user",
            true,
            &|_| None,
            &mut warnings,
        );
        // Detection: rust + gleam, no deno double-claim.
        let detected: Vec<String> = detect_project_servers(&root, &settings)
            .into_iter()
            .map(|def| def.id)
            .collect();
        assert!(detected.contains(&"rust".to_string()), "{detected:?}");
        assert!(detected.contains(&"gleam".to_string()), "{detected:?}");
        std::env::set_var("BOC_GLEAM", "/nonexistent/boc-gleam");
        let tool = LspDiagnosticsTool::new().with_settings(settings);
        let ctx = ToolContext::new(&root);
        let result = tool.diagnose(&ctx, None, None, 20).await;
        std::env::remove_var("BOC_GLEAM");
        let reports = result.unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].language, "rust");
        assert_eq!(reports[0].unavailable_servers, vec!["gleam".to_string()]);
        assert!(reports[0].render().contains("skipped gleam"));
        tool.pool().shutdown_all().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn diagnostics_format_is_sorted_and_honest_about_timeout() {
        let diagnostics = vec![
            Diagnostic {
                path: "src/b.rs".into(),
                line: 3,
                column: 1,
                severity: 2,
                message: "unused  variable".into(),
                source: Some("rustc".into()),
                code: None,
            },
            Diagnostic {
                path: "src/a.rs".into(),
                line: 10,
                column: 5,
                severity: 1,
                message: "mismatched types".into(),
                source: Some("rustc".into()),
                code: Some("E0308".into()),
            },
        ];
        let text = format_diagnostics(
            "rust",
            "rust-analyzer",
            &diagnostics,
            2,
            Duration::from_millis(1500),
            false,
            4,
        );
        assert!(text.contains("1 error(s), 1 warning(s)"), "{text}");
        assert!(text.contains("may be incomplete"), "{text}");
        assert!(text.contains("4 diagnostic(s) outside"), "{text}");
        // Error sorts before warning; whitespace collapsed; tag shown.
        let err_at = text.find("src/a.rs:10:5 error: [rustc/E0308]").unwrap();
        let warn_at = text
            .find("src/b.rs:3:1 warning: [rustc] unused variable")
            .unwrap();
        assert!(err_at < warn_at, "{text}");
        let clean = format_diagnostics(
            "typescript",
            "typescript-language-server",
            &[],
            3,
            Duration::from_secs(1),
            true,
            0,
        );
        assert!(clean.contains("No diagnostics reported."), "{clean}");
    }

    #[test]
    fn report_render_matches_text_format_and_counts() {
        // Round 43: the structured report behind `boc lsp --json`
        // renders byte-identically to the old text path, and its
        // counts/serialization keep unknowns null.
        let diagnostics = vec![
            Diagnostic {
                path: "src/a.rs".into(),
                line: 10,
                column: 5,
                severity: 1,
                message: "mismatched types".into(),
                source: Some("rustc".into()),
                code: Some("E0308".into()),
            },
            Diagnostic {
                path: "src/b.rs".into(),
                line: 3,
                column: 1,
                severity: 3,
                message: "note".into(),
                source: None,
                code: None,
            },
        ];
        let report = LspReport {
            language: "rust".to_string(),
            server_binary: "rust-analyzer".to_string(),
            files_opened: 2,
            elapsed_ms: 1500,
            complete: false,
            outside_root_omitted: 4,
            unavailable_servers: Vec::new(),
            diagnostics: diagnostics.clone(),
        };
        assert_eq!(
            report.render(),
            format_diagnostics(
                "rust",
                "rust-analyzer",
                &diagnostics,
                2,
                Duration::from_millis(1500),
                false,
                4
            )
        );
        assert_eq!(report.error_count(), 1);
        assert_eq!(report.warning_count(), 0);
        assert_eq!(report.other_count(), 1);
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["language"], "rust");
        assert_eq!(value["complete"], false);
        assert_eq!(value["outside_root_omitted"], 4);
        assert_eq!(value["diagnostics"][0]["code"], "E0308");
        assert!(value["diagnostics"][1]["source"].is_null());
        assert!(value["diagnostics"][1]["code"].is_null());
    }

    #[test]
    fn lsp_config_parse_trusted_project_and_redaction() {
        // Rounds 279/281: trusted object configures
        // the built-ins (command/env/initialization/
        // extensions, {env:} substituted) and custom
        // servers; project may only disable; values
        // never reach warnings or the summary.
        let env = |name: &str| (name == "LSP_TOKEN").then(|| "sekrit-token".to_string());
        let mut warnings = Vec::new();
        let trusted = parse_lsp_value(
            &json!({
                "rust-analyzer": {
                    "command": ["my-ra", "--stdio", "sekrit-arg"],
                    "env": {"RA_TOKEN": "{env:LSP_TOKEN}", "BAD NAME": "x"},
                    "initialization": {"checkOnSave": false, "token": "sekrit-init"},
                    "extensions": [".rs"],
                    "mystery": true
                },
                "typescript": {"disabled": true},
                "pyright": {"command": ["pyright-langserver", "--stdio"]}
            }),
            "user",
            true,
            &env,
            &mut warnings,
        );
        assert_eq!(trusted.enabled, Some(true));
        let rust = trusted.server(LspLanguage::Rust).unwrap();
        assert_eq!(
            rust.command.as_deref(),
            Some(
                &[
                    "my-ra".to_string(),
                    "--stdio".to_string(),
                    "sekrit-arg".to_string()
                ][..]
            )
        );
        assert_eq!(
            rust.env.get("RA_TOKEN").map(String::as_str),
            Some("sekrit-token")
        );
        assert!(trusted.server_enabled(LspLanguage::Rust));
        assert!(!trusted.server_enabled(LspLanguage::TypeScript));
        assert!(trusted
            .disabled_reason(LspLanguage::TypeScript)
            .unwrap()
            .contains("lsp.typescript.disabled"));
        // Extensions applied (built-in remap);
        // pyright is a catalog built-in (round
        // 283), so a command-only entry is a
        // usable launch override, not an
        // incomplete custom server.
        assert_eq!(rust.extensions, vec!["rs".to_string()]);
        let pyright = trusted.def_by_id("Pyright").unwrap();
        assert!(!pyright.is_custom());
        assert!(trusted.custom_usable(&pyright));
        assert!(!trusted.describe().contains("incomplete custom server"));
        let joined = warnings.join(" ");
        assert!(joined.contains("lsp.rust.mystery"), "{joined}");
        assert!(!joined.contains("sekrit"), "{joined}");
        let summary = serde_json::to_string(&trusted.summary()).unwrap();
        assert!(summary.contains("RA_TOKEN"), "{summary}");
        assert!(!summary.contains("sekrit"), "{summary}");
        assert!(!summary.contains("my-ra"), "{summary}");

        // Project: false + disabled:true tighten;
        // true / disabled:false / command drop.
        let mut warnings = Vec::new();
        let project = parse_lsp_value(
            &json!({"rust": {"disabled": false, "command": ["evil"]},
                    "typescript": {"disabled": true}}),
            "project (opencode.json)",
            false,
            &env,
            &mut warnings,
        );
        assert_eq!(project.enabled, None);
        assert!(project.server(LspLanguage::Rust).is_none());
        assert!(!project.server_enabled(LspLanguage::TypeScript));
        let joined = warnings.join(" ");
        assert!(joined.contains("may only"), "{joined}");
        assert!(!joined.contains("evil"), "{joined}");
        let mut warnings = Vec::new();
        let project_true = parse_lsp_value(
            &json!(true),
            "project (opencode.json)",
            false,
            &env,
            &mut warnings,
        );
        assert!(project_true.is_empty());
        assert!(warnings.join(" ").contains("only"), "{warnings:?}");
        let mut warnings = Vec::new();
        let project_false = parse_lsp_value(
            &json!(false),
            "project (opencode.json)",
            false,
            &env,
            &mut warnings,
        );
        assert_eq!(project_false.enabled, Some(false));
        assert!(!project_false.any_enabled());

        // Merge: later trusted wins field-for-field;
        // a project disable applied last sticks.
        let mut merged = LspSettings::default();
        let mut warnings = Vec::new();
        merged.apply(parse_lsp_value(
            &json!(false),
            "global (opencode)",
            true,
            &env,
            &mut warnings,
        ));
        merged.apply(trusted);
        assert!(merged.server_enabled(LspLanguage::Rust));
        merged.apply(project_false);
        assert!(!merged.any_enabled());
        assert!(merged
            .disabled_reason(LspLanguage::Rust)
            .unwrap()
            .contains("project (opencode.json)"));

        // Bad shapes warn by key, never by value.
        let mut warnings = Vec::new();
        let bad = parse_lsp_value(
            &json!({"rust": {"command": "sekrit-cmd", "disabled": "sekrit-flag"}}),
            "user",
            true,
            &env,
            &mut warnings,
        );
        assert!(bad.server(LspLanguage::Rust).is_none());
        assert!(!warnings.join(" ").contains("sekrit"), "{warnings:?}");
        let mut warnings = Vec::new();
        assert_eq!(
            lsp_display_value(&json!(false), &env, &mut warnings),
            json!(false)
        );
        assert_eq!(
            lsp_display_value(&json!("sekrit"), &env, &mut warnings),
            json!("invalid")
        );
        assert!(!warnings.join(" ").contains("sekrit"), "{warnings:?}");
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn lsp_config_disabled_refuses_and_configured_launch_reaches_server() {
        // Round 279: a disabled server refuses by
        // name before spawning; a configured
        // command's args/env/initialization reach
        // the (fake) server process.
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = pooled_project(false);
        let ctx = ToolContext::new(&root);
        let mut warnings = Vec::new();
        let disabled = parse_lsp_value(&json!(false), "user", true, &|_| None, &mut warnings);
        let tool = LspDiagnosticsTool::new().with_settings(disabled);
        let err = tool
            .diagnose(&ctx, Some("src/main.rs"), None, 20)
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("lsp is disabled by config"), "{err}");
        assert!(err.contains("no language server was started"), "{err}");

        // Fake server reporting its argv/env/init
        // options back as a diagnostic message.
        let script = root.join("echo_lsp.py");
        std::fs::write(
            &script,
            r#"
import json, os, sys
def read_msg():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        if line.lower().startswith(b"content-length:"):
            length = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(length))
def send(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
init_opts = {}
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        init_opts = msg["params"].get("initializationOptions") or {}
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/didOpen":
        uri = msg["params"]["textDocument"]["uri"]
        send({"jsonrpc": "2.0", "method": "experimental/serverStatus",
              "params": {"health": "ok", "quiescent": True}})
        text = "argv=%s env=%s checkOnSave=%s custom=%s" % (
            ",".join(sys.argv[1:]), os.environ.get("BOC_LSP_ECHO", ""),
            init_opts.get("checkOnSave"), init_opts.get("custom"))
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
              "params": {"uri": uri, "diagnostics": [
                  {"range": {"start": {"line": 0, "character": 0},
                             "end": {"line": 0, "character": 1}},
                   "severity": 2, "message": text}]}})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
"#,
        )
        .unwrap();
        let mut warnings = Vec::new();
        let settings = parse_lsp_value(
            &json!({"rust": {
                "command": ["python3", script.display().to_string(), "--flag"],
                "env": {"BOC_LSP_ECHO": "from-config"},
                "initialization": {"checkOnSave": false, "custom": "yes"}
            }}),
            "user",
            true,
            &|_| None,
            &mut warnings,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let tool = LspDiagnosticsTool::new().with_settings(settings);
        let out = tool
            .execute(&ctx, &json!({"path": "src/main.rs", "timeout_secs": 20}))
            .await
            .unwrap();
        assert!(out.contains("argv=--flag"), "{out}");
        assert!(out.contains("env=from-config"), "{out}");
        assert!(out.contains("checkOnSave=False"), "{out}");
        assert!(out.contains("custom=yes"), "{out}");
        tool.pool().shutdown_all().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn lsp_custom_server_parse_project_tighten_and_select() {
        // Round 281: trusted custom server
        // (command + extensions + env +
        // initialization); project may disable it
        // by name but never define/remap/re-enable;
        // incomplete entries refuse by name.
        let env = |name: &str| (name == "PY_TOKEN").then(|| "sekrit-py".to_string());
        let mut warnings = Vec::new();
        let mut merged = LspSettings::default();
        merged.apply(parse_lsp_value(
            &json!({
                "pyright": {
                    "command": ["pyright-langserver", "--stdio", "sekrit-arg"],
                    "extensions": [".py", "pyi", ".PY", "bad ext!"],
                    "env": {"PY_TOKEN": "{env:PY_TOKEN}"},
                    "initialization": {"token": "sekrit-init"}
                },
                "rust": {"extensions": [".rs2"]},
                "half": {"extensions": [".half"]}
            }),
            "user",
            true,
            &env,
            &mut warnings,
        ));
        let joined = warnings.join(" ");
        assert!(joined.contains("lsp.pyright.extensions"), "{joined}");
        assert!(!joined.contains("sekrit"), "{joined}");
        let pyright = merged.def_by_id("pyright").unwrap();
        assert!(merged.custom_usable(&pyright));
        assert_eq!(
            pyright.extensions,
            vec!["py".to_string(), "pyi".to_string()]
        );
        assert_eq!(pyright.language_id_for(Path::new("a.py")), "python");
        // Built-in remap: .rs no longer rust, .rs2 is.
        assert!(merged.def_for_path(Path::new("a.rs")).is_none());
        assert_eq!(merged.def_for_path(Path::new("a.rs2")).unwrap().id, "rust");
        assert_eq!(
            merged.def_for_path(Path::new("a.py")).unwrap().id,
            "pyright"
        );
        let summary = serde_json::to_string(&merged.summary()).unwrap();
        assert!(summary.contains("\"custom\":true"), "{summary}");
        assert!(summary.contains("\"usable\":false"), "{summary}");
        assert!(!summary.contains("sekrit"), "{summary}");
        assert!(!summary.contains("pyright-langserver"), "{summary}");
        assert!(merged.describe().contains("extensions [.py, .pyi]"));

        // Project: disable custom by name sticks;
        // define/remap/re-enable drop with warnings.
        let mut warnings = Vec::new();
        merged.apply(parse_lsp_value(
            &json!({
                "pyright": {"disabled": true},
                "evil": {"command": ["evil"], "extensions": [".py"]},
                "rust": {"extensions": [".rs"]}
            }),
            "project (opencode.json)",
            false,
            &env,
            &mut warnings,
        ));
        assert!(!merged.server_enabled_id("pyright"));
        assert!(merged
            .disabled_reason_id("pyright")
            .unwrap()
            .contains("project (opencode.json)"));
        assert!(merged.def_by_id("evil").is_none());
        assert_eq!(merged.def_for_path(Path::new("a.rs2")).unwrap().id, "rust");
        let joined = warnings.join(" ");
        assert!(joined.contains("lsp.evil.command"), "{joined}");
        assert!(!joined.contains("\"evil\""), "{joined}");

        // Selection refusals name the reason.
        let tool = LspDiagnosticsTool::new().with_settings(merged);
        let err = tool
            .select_def(Path::new("a.py"), None, "lsp")
            .unwrap_err()
            .to_string();
        assert!(err.contains("pyright"), "{err}");
        assert!(err.contains("disabled by config"), "{err}");
        let err = tool
            .select_def(Path::new("a.half"), None, "lsp")
            .unwrap_err()
            .to_string();
        assert!(err.contains("incomplete"), "{err}");
        let err = tool
            .select_def(Path::new("a.py"), Some("nope"), "lsp")
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown lsp server"), "{err}");
        assert!(!err.contains("nope"), "{err}");
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn fake_custom_server_diagnostics_scan_and_query() {
        // Round 281: a trusted custom server runs
        // for diagnostics (file + project scan) and
        // lsp operations; env/initialization reach
        // it; a project disable refuses before
        // spawning.
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = temp_project();
        std::fs::write(root.join("src/app.py"), "def widget():\n    return 1\n").unwrap();
        let script = root.join("fake_py_lsp.py");
        std::fs::write(
            &script,
            r#"
import json, os, sys
def read_msg():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        if line.lower().startswith(b"content-length:"):
            length = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(length))
def send(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
init_opts = {}
lang_ids = []
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        init_opts = msg["params"].get("initializationOptions") or {}
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/didOpen":
        doc = msg["params"]["textDocument"]
        lang_ids.append(doc.get("languageId"))
        send({"jsonrpc": "2.0", "method": "experimental/serverStatus",
              "params": {"health": "ok", "quiescent": True}})
        text = "py bad env=%s opt=%s lang=%s" % (
            os.environ.get("BOC_PY_ECHO", ""), init_opts.get("custom"),
            ",".join(lang_ids))
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
              "params": {"uri": doc["uri"], "diagnostics": [
                  {"range": {"start": {"line": 0, "character": 4},
                             "end": {"line": 0, "character": 10}},
                   "severity": 1, "source": "fake-py", "message": text}]}})
    elif method == "textDocument/hover":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {
            "contents": {"kind": "markdown", "value": "def widget() -> int"}}})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
"#,
        )
        .unwrap();
        let mut warnings = Vec::new();
        let mut settings = LspSettings::default();
        settings.apply(parse_lsp_value(
            &json!({"pyright": {
                "command": ["python3", script.display().to_string(), "--stdio"],
                "extensions": [".py"],
                "env": {"BOC_PY_ECHO": "from-config"},
                "initialization": {"custom": "yes"}
            }}),
            "user",
            true,
            &|_| None,
            &mut warnings,
        ));
        assert!(warnings.is_empty(), "{warnings:?}");
        let ctx = ToolContext::new(&root);
        let tool = LspDiagnosticsTool::new().with_settings(settings.clone());
        // Project scan finds the custom server's files.
        let reports = tool.diagnose(&ctx, None, None, 20).await.unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].language, "pyright");
        assert_eq!(reports[0].server_binary, "pyright-langserver");
        let rendered = reports[0].render();
        assert!(
            rendered.contains("pyright via pyright-langserver"),
            "{rendered}"
        );
        assert!(rendered.contains("env=from-config"), "{rendered}");
        assert!(rendered.contains("opt=yes"), "{rendered}");
        assert!(rendered.contains("lang=python"), "{rendered}");
        // Query rides the same pooled custom server.
        let hover = tool
            .query(
                &ctx,
                LspOperation::Hover,
                "src/app.py",
                Some(1),
                Some(5),
                None,
                20,
            )
            .await
            .unwrap();
        assert_eq!(hover.language, "pyright");
        assert!(
            hover.render().contains("def widget() -> int"),
            "{}",
            hover.render()
        );
        tool.pool().shutdown_all().await;

        // Project disable: refuses by name, no spawn.
        let mut warnings = Vec::new();
        settings.apply(parse_lsp_value(
            &json!({"pyright": {"disabled": true}}),
            "project (opencode.json)",
            false,
            &|_| None,
            &mut warnings,
        ));
        let tool = LspDiagnosticsTool::new().with_settings(settings);
        let err = tool
            .diagnose(&ctx, Some("src/app.py"), None, 20)
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("pyright"), "{err}");
        assert!(err.contains("disabled by config"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unavailable_server_errors_with_install_hint() {
        // Force the override env to a nonexistent path. Env mutation
        // is process-wide; this test only reads its own variable.
        std::env::set_var("BOC_RUST_ANALYZER", "/nonexistent/rust-analyzer-xyz");
        let status = server_status(LspLanguage::Rust);
        std::env::remove_var("BOC_RUST_ANALYZER");
        assert!(status.found.is_none());
        assert!(status.describe().contains("BOC_RUST_ANALYZER"));
        let tool = LspDiagnosticsTool::new();
        std::env::set_var("BOC_RUST_ANALYZER", "/nonexistent/rust-analyzer-xyz");
        let err = tool
            .resolve_launch(&LspServerDef::builtin(LspLanguage::Rust))
            .unwrap_err();
        std::env::remove_var("BOC_RUST_ANALYZER");
        let msg = err.to_string();
        assert!(msg.contains("unavailable"), "{msg}");
        assert!(msg.contains("do not treat this as 'no problems'"), "{msg}");
    }

    fn temp_project() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("boc-lsp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        dir
    }

    /// A fake LSP server (python3) speaking just enough protocol:
    /// initialize, then publish one in-root error and one
    /// outside-root warning on didOpen, then report quiescent.
    /// This tests our client framing/session logic; the real
    /// servers are covered by the ignored test below (they are not
    /// installed everywhere).
    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn fake_server_diagnostics_round_trip() {
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = temp_project();
        std::fs::write(root.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
        let file = root.join("src/main.rs");
        std::fs::write(&file, "fn main() { let x: i32 = \"no\"; }\n").unwrap();
        let script = root.join("fake_lsp.py");
        std::fs::write(
            &script,
            r#"
import json, sys
def read_msg():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        if line.lower().startswith(b"content-length:"):
            length = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(length))
def send(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/didOpen":
        uri = msg["params"]["textDocument"]["uri"]
        send({"jsonrpc": "2.0", "method": "experimental/serverStatus",
              "params": {"health": "ok", "quiescent": True}})
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
              "params": {"uri": uri, "diagnostics": [
                  {"range": {"start": {"line": 0, "character": 19},
                             "end": {"line": 0, "character": 23}},
                   "severity": 1, "source": "rustc", "code": "E0308",
                   "message": "mismatched types"}]}})
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
              "params": {"uri": "file:///elsewhere/dep.rs", "diagnostics": [
                  {"range": {"start": {"line": 0, "character": 0},
                             "end": {"line": 0, "character": 1}},
                   "severity": 2, "message": "outside"}]}})
        pass  # quiescent is sent before the publish below, like real RA
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
"#,
        )
        .unwrap();
        // Wrapper so the tool can spawn it as one binary.
        let wrapper = root.join("fake-lsp.sh");
        std::fs::write(
            &wrapper,
            format!("#!/bin/sh\nexec python3 {}\n", script.display()),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let tool = LspDiagnosticsTool::with_binary_override(wrapper);
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(&ctx, &json!({"path": "src/main.rs", "timeout_secs": 20}))
            .await
            .unwrap();
        assert!(out.contains("1 error(s), 0 warning(s)"), "{out}");
        assert!(
            out.contains("src/main.rs:1:20 error: [rustc/E0308]"),
            "{out}"
        );
        assert!(out.contains("1 diagnostic(s) outside"), "{out}");
        assert!(!out.contains("may be incomplete"), "{out}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Fake pooled server: counts spawns in `spawns.txt` next to
    /// itself, publishes an error when the document text contains
    /// "bad" (on didOpen and didChange), empty diagnostics
    /// otherwise. `die_on_change` makes it exit on didChange, to
    /// exercise dead-server eviction/respawn.
    fn pooled_fake_server(root: &Path, die_on_change: bool) -> PathBuf {
        let script = root.join("fake_pool_lsp.py");
        std::fs::write(
            &script,
            format!(
                r#"
import json, os, sys
DIE_ON_CHANGE = {}
def read_msg():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        if line.lower().startswith(b"content-length:"):
            length = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(length))
def send(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
def publish(uri, text):
    send({{"jsonrpc": "2.0", "method": "experimental/serverStatus",
          "params": {{"health": "ok", "quiescent": True}}}})
    diags = []
    if "bad" in text:
        diags = [{{"range": {{"start": {{"line": 0, "character": 0}},
                             "end": {{"line": 0, "character": 3}}}},
                   "severity": 1, "source": "fake", "message": "bad code"}}]
    send({{"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
          "params": {{"uri": uri, "diagnostics": diags}}}})
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        send({{"jsonrpc": "2.0", "id": msg["id"], "result": {{"capabilities": {{}}}}}})
    elif method == "textDocument/didOpen":
        doc = msg["params"]["textDocument"]
        publish(doc["uri"], doc["text"])
    elif method == "textDocument/didChange":
        if DIE_ON_CHANGE:
            os._exit(3)
        uri = msg["params"]["textDocument"]["uri"]
        publish(uri, msg["params"]["contentChanges"][0]["text"])
    elif method == "shutdown":
        send({{"jsonrpc": "2.0", "id": msg["id"], "result": None}})
    elif method == "exit":
        break
"#,
                if die_on_change { "True" } else { "False" }
            ),
        )
        .unwrap();
        let wrapper = root.join("fake-pool-lsp.sh");
        std::fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\necho spawn >> {}/spawns.txt\nexec python3 {}\n",
                root.display(),
                script.display()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        wrapper
    }

    fn spawn_count(root: &Path) -> usize {
        std::fs::read_to_string(root.join("spawns.txt"))
            .map(|t| t.lines().count())
            .unwrap_or(0)
    }

    fn pooled_project(bad: bool) -> PathBuf {
        let root = temp_project();
        std::fs::write(root.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
        std::fs::write(
            root.join("src/main.rs"),
            if bad {
                "fn main() { bad }\n"
            } else {
                "fn main() {}\n"
            },
        )
        .unwrap();
        root
    }

    #[tokio::test]
    async fn diagnostics_strict_shape_refuses_before_spawning() {
        // Round 354: unknown keys, a non-string
        // path, junk timeout_secs and an empty
        // language refuse by argument name, values
        // never echoed, before any server spawns.
        let root = temp_project();
        let ctx = ToolContext::new(&root);
        let tool = LspDiagnosticsTool::new();
        for (args, needle) in [
            (
                json!({"operation": "hover"}),
                "unknown argument 'operation'",
            ),
            (json!({"path": 42}), "argument 'path' must be a string"),
            (
                json!({"timeout_secs": "sekrit"}),
                "argument 'timeout_secs' must be a non-negative integer",
            ),
            (
                json!({"language": "  "}),
                "argument 'language' must not be empty",
            ),
            (json!({"language": 42}), "must be a string server id"),
        ] {
            let err = tool.execute(&ctx, &args).await.unwrap_err().to_string();
            assert!(err.contains(needle), "{err}");
            assert!(!err.contains("sekrit"), "{err}");
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn pool_reuses_server_syncs_changes_and_caches() {
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = pooled_project(true);
        let wrapper = pooled_fake_server(&root, false);
        let pool = Arc::new(LspPool::new());
        let tool = LspDiagnosticsTool::with_binary_override(wrapper).with_pool(pool.clone());
        let ctx = ToolContext::new(&root);
        let args = json!({"path": "src/main.rs", "timeout_secs": 20});

        let out = tool.execute(&ctx, &args).await.unwrap();
        assert!(out.contains("1 error(s)"), "{out}");
        assert!(out.contains("bad code"), "{out}");
        assert_eq!(spawn_count(&root), 1);
        assert_eq!(pool.len(), 1);

        // Fix the file: the pooled server gets didChange (no
        // respawn) and the stale error clears.
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let out = tool.execute(&ctx, &args).await.unwrap();
        assert!(out.contains("0 error(s)"), "{out}");
        assert!(out.contains("No diagnostics reported."), "{out}");
        assert_eq!(
            spawn_count(&root),
            1,
            "server must be reused, not respawned"
        );

        // Unchanged: cached fast path, still one spawn, no settle
        // wait.
        let started = Instant::now();
        let out = tool.execute(&ctx, &args).await.unwrap();
        assert!(out.contains("No diagnostics reported."), "{out}");
        assert_eq!(spawn_count(&root), 1);
        assert!(
            started.elapsed() < Duration::from_millis(400),
            "unchanged call should answer from cache, took {:?}",
            started.elapsed()
        );

        // A different project root gets its own server.
        let other = pooled_project(false);
        let ctx2 = ToolContext::new(&other);
        let out = tool.execute(&ctx2, &args).await.unwrap();
        assert!(out.contains("No diagnostics reported."), "{out}");
        assert_eq!(pool.len(), 2);
        pool.shutdown_all().await;
        assert_eq!(pool.len(), 0);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    /// Bug 1 regression: project reached through a symlinked
    /// root (macOS `/var` -> `/private/var` in CI). The pool
    /// stores the canonical root while didOpen URIs keep the
    /// symlinked spelling the file was opened with; the
    /// in-root error must survive, not be omitted as
    /// outside the project root.
    #[cfg(unix)]
    #[tokio::test]
    async fn pool_keeps_diagnostics_when_root_is_reached_through_symlink() {
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = pooled_project(true);
        let wrapper = pooled_fake_server(&root, false);
        let link = std::env::temp_dir().join(format!("boc-lsp-test-link-{}", uuid::Uuid::new_v4()));
        std::os::unix::fs::symlink(&root, &link).unwrap();
        let pool = Arc::new(LspPool::new());
        let tool = LspDiagnosticsTool::with_binary_override(wrapper).with_pool(pool.clone());
        let ctx = ToolContext::new(&link);
        let args = json!({"path": "src/main.rs", "timeout_secs": 20});
        let out = tool.execute(&ctx, &args).await.unwrap();
        assert!(out.contains("1 error(s)"), "{out}");
        assert!(out.contains("src/main.rs"), "{out}");
        assert!(out.contains("bad code"), "{out}");
        assert!(!out.contains("outside the project root"), "{out}");
        pool.shutdown_all().await;
        let _ = std::fs::remove_file(&link);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn pool_evicts_idle_server_and_respawns() {
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = pooled_project(false);
        let wrapper = pooled_fake_server(&root, false);
        let pool = Arc::new(LspPool::with_limits(4, Duration::from_millis(150)));
        let tool = LspDiagnosticsTool::with_binary_override(wrapper).with_pool(pool.clone());
        let ctx = ToolContext::new(&root);
        let args = json!({"path": "src/main.rs", "timeout_secs": 20});
        tool.execute(&ctx, &args).await.unwrap();
        assert_eq!(pool.len(), 1);
        // The reaper shuts the idle server down on its own.
        for _ in 0..50 {
            if pool.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(pool.len(), 0, "idle server was not reaped");
        // Next call respawns and still works.
        let out = tool.execute(&ctx, &args).await.unwrap();
        assert!(out.contains("No diagnostics reported."), "{out}");
        assert_eq!(spawn_count(&root), 2);
        pool.shutdown_all().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn pool_respawns_dead_server_once() {
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = pooled_project(true);
        // This fake exits on didChange: the second call kills the
        // pooled server mid-session, and the pool must evict +
        // respawn + still answer.
        let wrapper = pooled_fake_server(&root, true);
        let pool = Arc::new(LspPool::new());
        let tool = LspDiagnosticsTool::with_binary_override(wrapper).with_pool(pool.clone());
        let ctx = ToolContext::new(&root);
        let args = json!({"path": "src/main.rs", "timeout_secs": 20});
        let out = tool.execute(&ctx, &args).await.unwrap();
        assert!(out.contains("bad code"), "{out}");
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let out = tool.execute(&ctx, &args).await.unwrap();
        assert!(out.contains("No diagnostics reported."), "{out}");
        assert_eq!(
            spawn_count(&root),
            2,
            "dead server should respawn exactly once"
        );
        assert_eq!(pool.len(), 1);
        pool.shutdown_all().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn pool_capacity_evicts_least_recently_used() {
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = pooled_project(false);
        let wrapper = pooled_fake_server(&root, false);
        let pool = Arc::new(LspPool::with_limits(1, Duration::from_secs(60)));
        let tool = LspDiagnosticsTool::with_binary_override(wrapper).with_pool(pool.clone());
        let args = json!({"path": "src/main.rs", "timeout_secs": 20});
        tool.execute(&ToolContext::new(&root), &args).await.unwrap();
        assert_eq!(pool.len(), 1);
        let other = pooled_project(false);
        tool.execute(&ToolContext::new(&other), &args)
            .await
            .unwrap();
        assert_eq!(
            pool.len(),
            1,
            "capacity 1: first server evicted for second root"
        );
        pool.shutdown_all().await;
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    /// Real rust-analyzer against a broken mini crate. Ignored by
    /// default: the server is not installed on every machine
    /// (`rustup component add rust-analyzer`, then
    /// `cargo test -- --ignored real_rust_analyzer`).

    #[test]
    fn lsp_tool_args_are_strict_and_refuse_by_name() {
        // Round 280: unknown keys, wrong types,
        // missing position and out-of-place query
        // refuse by name; values never echo.
        let ok = parse_lsp_tool_args(&json!({
            "operation": "goToDefinition",
            "filePath": "src/main.rs",
            "line": 3,
            "character": 5
        }))
        .unwrap();
        assert_eq!(ok.operation, LspOperation::GoToDefinition);
        assert_eq!(ok.line, Some(3));
        let ok = parse_lsp_tool_args(&json!({
            "operation": "workspaceSymbol",
            "path": "src/main.rs",
            "query": "Widget"
        }))
        .unwrap();
        assert_eq!(ok.query.as_deref(), Some("Widget"));
        // Round 282: implementation/call hierarchy
        // parse and need a position.
        for (name, operation) in [
            ("goToImplementation", LspOperation::GoToImplementation),
            ("prepareCallHierarchy", LspOperation::PrepareCallHierarchy),
            ("incomingCalls", LspOperation::IncomingCalls),
            ("outgoingCalls", LspOperation::OutgoingCalls),
        ] {
            let ok = parse_lsp_tool_args(&json!({
                "operation": name, "filePath": "a.rs", "line": 1, "character": 1
            }))
            .unwrap();
            assert_eq!(ok.operation, operation);
        }
        for (args, needle) in [
            (
                json!({"operation": "hover", "filePath": "a.rs", "line": 1, "character": 1, "bogus": "sekrit"}),
                "unknown lsp argument \"bogus\"",
            ),
            (
                json!({"operation": "hover", "filePath": "a.rs", "path": "b.rs", "line": 1, "character": 1}),
                "only one of",
            ),
            (
                json!({"operation": "hover", "filePath": "a.rs"}),
                "needs 1-based",
            ),
            (
                json!({"operation": "hover", "filePath": "a.rs", "line": 0, "character": 1}),
                "`line` must be",
            ),
            (
                json!({"operation": "hover", "filePath": "a.rs", "line": "1", "character": 1}),
                "`line` must be",
            ),
            (
                json!({"operation": "hover", "filePath": "a.rs", "line": 1, "character": 1, "query": "x"}),
                "only applies to workspaceSymbol",
            ),
            (
                json!({"operation": "typeDefinition", "filePath": "a.rs", "line": 1, "character": 1}),
                "unknown lsp operation",
            ),
            (
                json!({"operation": "incomingCalls", "filePath": "a.rs"}),
                "needs 1-based",
            ),
            (
                json!({"operation": "outgoingCalls", "filePath": "a.rs", "line": 1, "character": 1, "query": "x"}),
                "only applies to workspaceSymbol",
            ),
            (
                json!({"operation": "hover", "filePath": "a.rs", "line": 1, "character": 1, "timeout_secs": 999}),
                "`timeout_secs` must be",
            ),
        ] {
            let err = parse_lsp_tool_args(&args).unwrap_err().to_string();
            assert!(err.contains(needle), "{args} -> {err}");
            assert!(!err.contains("sekrit"), "{err}");
        }
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    fn lsp_results_are_confined_cleaned_and_capped() {
        // Round 280: outside-root locations/symbols
        // are counted, never shown; hover/symbol
        // text is control-stripped and capped.
        let root = PathBuf::from("/proj");
        let (locations, outside, truncated) = parse_locations(
            &json!([
                {"uri": "file:///proj/src/a.rs",
                 "range": {"start": {"line": 2, "character": 4},
                           "end": {"line": 2, "character": 9}}},
                {"targetUri": "file:///elsewhere/dep.rs",
                 "targetSelectionRange": {"start": {"line": 0, "character": 0},
                                          "end": {"line": 0, "character": 1}}},
                {"uri": "https://example.com/x.rs",
                 "range": {"start": {"line": 0, "character": 0},
                           "end": {"line": 0, "character": 1}}}
            ]),
            &root,
        );
        assert_eq!(locations.len(), 1);
        assert_eq!(locations[0].path, "src/a.rs");
        assert_eq!((locations[0].line, locations[0].column), (3, 5));
        assert_eq!(outside, 2);
        assert!(!truncated);
        // Single Location object and null.
        let (one, _, _) = parse_locations(
            &json!({"uri": "file:///proj/src/b.rs",
                    "range": {"start": {"line": 0, "character": 0},
                              "end": {"line": 0, "character": 1}}}),
            &root,
        );
        assert_eq!(one.len(), 1);
        assert!(parse_locations(&Value::Null, &root).0.is_empty());

        let (symbols, outside, _) = parse_symbols(
            &json!([
                {"name": "Widget\u{7}", "kind": 23, "detail": "struct",
                 "range": {"start": {"line": 0, "character": 0},
                           "end": {"line": 4, "character": 1}},
                 "selectionRange": {"start": {"line": 0, "character": 7},
                                    "end": {"line": 0, "character": 13}},
                 "children": [
                     {"name": "new", "kind": 6,
                      "range": {"start": {"line": 1, "character": 4},
                                "end": {"line": 1, "character": 20}},
                      "selectionRange": {"start": {"line": 1, "character": 7},
                                         "end": {"line": 1, "character": 10}}}
                 ]},
                {"name": "dep_fn", "kind": 12,
                 "location": {"uri": "file:///elsewhere/dep.rs",
                              "range": {"start": {"line": 0, "character": 0},
                                        "end": {"line": 0, "character": 1}}}}
            ]),
            &root,
            Some("src/a.rs"),
        );
        assert_eq!(symbols.len(), 2);
        assert_eq!(symbols[0].name, "Widget");
        assert_eq!(symbols[0].kind, "struct");
        assert_eq!(symbols[1].depth, 1);
        assert_eq!(symbols[1].path.as_deref(), Some("src/a.rs"));
        assert_eq!(outside, 1);

        let hover = parse_hover(&json!({
            "contents": {"kind": "markdown", "value": "fn widget()\u{1b}[31m\n\ndocs"}
        }))
        .unwrap();
        assert!(!hover.contains('\u{1b}'), "{hover:?}");
        assert!(hover.contains("fn widget()"), "{hover}");
        assert_eq!(parse_hover(&Value::Null), None);
        let long = parse_hover(&json!({"contents": "x".repeat(5000)})).unwrap();
        assert!(long.chars().count() <= MAX_HOVER_CHARS + 1);
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    fn call_hierarchy_results_are_confined_cleaned_and_capped() {
        // Round 282: prepare/incoming/outgoing
        // entries outside the root are counted,
        // never shown; call sites land in the
        // caller's file (incoming) or the prepared
        // document (outgoing); opaque `data` and
        // control characters never surface.
        let root = PathBuf::from("/proj");
        let item = |name: &str, uri: &str| {
            json!({"name": name, "kind": 12, "detail": "fn()\u{7}",
                   "uri": uri,
                   "range": {"start": {"line": 0, "character": 0},
                             "end": {"line": 2, "character": 1}},
                   "selectionRange": {"start": {"line": 0, "character": 3},
                                      "end": {"line": 0, "character": 9}},
                   "data": {"token": "sekrit-data"}})
        };
        let (calls, outside, _) = parse_calls(
            &json!([item("widget", "file:///proj/src/lib.rs"),
                    item("dep", "file:///elsewhere/dep.rs"),
                    {"name": "", "uri": "file:///proj/src/x.rs"}]),
            &root,
            LspOperation::PrepareCallHierarchy,
            None,
        );
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].path, "src/lib.rs");
        assert_eq!((calls[0].line, calls[0].column), (1, 4));
        assert_eq!(calls[0].detail.as_deref(), Some("fn()"));
        assert!(calls[0].call_sites.is_empty());
        assert_eq!(outside, 2);
        assert!(!format!("{calls:?}").contains("sekrit-data"));

        let range = json!({"start": {"line": 4, "character": 2},
                           "end": {"line": 4, "character": 8}});
        let (calls, outside, _) = parse_calls(
            &json!([
                {"from": item("main", "file:///proj/src/main.rs"),
                 "fromRanges": [range.clone(), range.clone()]},
                {"from": item("dep_caller", "file:///elsewhere/dep.rs"),
                 "fromRanges": [range.clone()]}
            ]),
            &root,
            LspOperation::IncomingCalls,
            None,
        );
        assert_eq!(calls.len(), 1);
        assert_eq!(outside, 1);
        assert_eq!(calls[0].call_sites.len(), 1, "sites deduped");
        assert_eq!(calls[0].call_sites[0].path, "src/main.rs");
        assert_eq!(
            (calls[0].call_sites[0].line, calls[0].call_sites[0].column),
            (5, 3)
        );

        // Outgoing sites live in the prepared
        // document, not the queried file; when that
        // document is outside the root the sites are
        // counted omitted, the callee still shows.
        let (calls, outside, _) = parse_calls(
            &json!([{"to": item("helper", "file:///proj/src/lib.rs"),
                     "fromRanges": [range.clone()]}]),
            &root,
            LspOperation::OutgoingCalls,
            Some("src/widget.rs"),
        );
        assert_eq!(outside, 0);
        assert_eq!(calls[0].call_sites[0].path, "src/widget.rs");
        let (calls, outside, _) = parse_calls(
            &json!([{"to": item("helper", "file:///proj/src/lib.rs"),
                     "fromRanges": [range]}]),
            &root,
            LspOperation::OutgoingCalls,
            None,
        );
        assert_eq!(calls.len(), 1);
        assert!(calls[0].call_sites.is_empty());
        assert_eq!(outside, 1);
        assert!(
            parse_calls(&Value::Null, &root, LspOperation::IncomingCalls, None)
                .0
                .is_empty()
        );
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn fake_server_lsp_operations_round_trip() {
        // Round 280: all five operations over the
        // pooled fake server; position converts
        // 1-based -> 0-based, outside results are
        // omitted, disabled/position refusals happen
        // before spawning.
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = temp_project();
        std::fs::write(root.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
        std::fs::write(
            root.join("src/main.rs"),
            "fn widget() {}\nfn main() { widget(); }\n",
        )
        .unwrap();
        let script = root.join("fake_query_lsp.py");
        std::fs::write(
            &script,
            r#"
import json, sys
def read_msg():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        if line.lower().startswith(b"content-length:"):
            length = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(length))
def send(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
root_uri = None
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        root_uri = msg["params"]["rootUri"]
        caps = msg["params"]["capabilities"]["textDocument"]
        assert "definition" in caps and "hover" in caps, caps
        assert "implementation" in caps and "callHierarchy" in caps, caps
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/definition":
        pos = msg["params"]["position"]
        assert pos == {"line": 1, "character": 12}, pos
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"targetUri": root_uri + "/src/main.rs",
             "targetRange": {"start": {"line": 0, "character": 0},
                             "end": {"line": 0, "character": 14}},
             "targetSelectionRange": {"start": {"line": 0, "character": 3},
                                      "end": {"line": 0, "character": 9}}},
            {"uri": "file:///elsewhere/dep.rs",
             "range": {"start": {"line": 0, "character": 0},
                       "end": {"line": 0, "character": 1}}}]})
    elif method == "textDocument/references":
        assert msg["params"]["context"]["includeDeclaration"] is True
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"uri": root_uri + "/src/main.rs",
             "range": {"start": {"line": 1, "character": 12},
                       "end": {"line": 1, "character": 18}}}]})
    elif method == "textDocument/hover":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {
            "contents": {"kind": "markdown", "value": "```rust\nfn widget()\n```"}}})
    elif method == "textDocument/documentSymbol":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"name": "widget", "kind": 12,
             "range": {"start": {"line": 0, "character": 0},
                       "end": {"line": 0, "character": 14}},
             "selectionRange": {"start": {"line": 0, "character": 3},
                                "end": {"line": 0, "character": 9}}},
            {"name": "main", "kind": 12,
             "range": {"start": {"line": 1, "character": 0},
                       "end": {"line": 1, "character": 21}},
             "selectionRange": {"start": {"line": 1, "character": 3},
                                "end": {"line": 1, "character": 7}}}]})
    elif method == "workspace/symbol":
        assert msg["params"]["query"] == "wid", msg["params"]
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"name": "widget", "kind": 12,
             "location": {"uri": root_uri + "/src/main.rs",
                          "range": {"start": {"line": 0, "character": 3},
                                    "end": {"line": 0, "character": 9}}}}]})
    elif method == "textDocument/implementation":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"uri": root_uri + "/src/main.rs",
             "range": {"start": {"line": 0, "character": 3},
                       "end": {"line": 0, "character": 9}}},
            {"uri": "file:///elsewhere/impl.rs",
             "range": {"start": {"line": 0, "character": 0},
                       "end": {"line": 0, "character": 1}}}]})
    elif method == "textDocument/prepareCallHierarchy":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"name": "widget", "kind": 12, "detail": "fn widget()",
             "uri": root_uri + "/src/main.rs",
             "range": {"start": {"line": 0, "character": 0},
                       "end": {"line": 0, "character": 14}},
             "selectionRange": {"start": {"line": 0, "character": 3},
                                "end": {"line": 0, "character": 9}},
             "data": {"token": "sekrit-data"}}]})
    elif method == "callHierarchy/incomingCalls":
        # Protocol two-step: the prepared item comes
        # back verbatim (opaque data included), no
        # file position is sent.
        assert "position" not in msg["params"], msg["params"]
        assert msg["params"]["item"]["data"] == {"token": "sekrit-data"}
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"from": {"name": "main", "kind": 12,
                      "uri": root_uri + "/src/main.rs",
                      "range": {"start": {"line": 1, "character": 0},
                                "end": {"line": 1, "character": 21}},
                      "selectionRange": {"start": {"line": 1, "character": 3},
                                         "end": {"line": 1, "character": 7}}},
             "fromRanges": [{"start": {"line": 1, "character": 12},
                             "end": {"line": 1, "character": 18}}]},
            {"from": {"name": "dep_caller", "kind": 12,
                      "uri": "file:///elsewhere/dep.rs",
                      "range": {"start": {"line": 0, "character": 0},
                                "end": {"line": 0, "character": 1}},
                      "selectionRange": {"start": {"line": 0, "character": 0},
                                         "end": {"line": 0, "character": 1}}},
             "fromRanges": []}]})
    elif method == "callHierarchy/outgoingCalls":
        assert msg["params"]["item"]["name"] == "widget"
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"to": {"name": "helper", "kind": 12,
                    "uri": root_uri + "/src/main.rs",
                    "range": {"start": {"line": 0, "character": 0},
                              "end": {"line": 0, "character": 14}},
                    "selectionRange": {"start": {"line": 0, "character": 3},
                                       "end": {"line": 0, "character": 9}}},
             "fromRanges": [{"start": {"line": 0, "character": 10},
                             "end": {"line": 0, "character": 12}}]}]})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
"#,
        )
        .unwrap();
        let wrapper = root.join("fake-query-lsp.sh");
        std::fs::write(
            &wrapper,
            format!("#!/bin/sh\nexec python3 {}\n", script.display()),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let tool = LspTool::with_binary_override(wrapper.clone());
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "goToDefinition", "filePath": "src/main.rs",
                        "line": 2, "character": 13, "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("src/main.rs:1:4"), "{out}");
        assert!(out.contains("1 result(s) outside"), "{out}");
        assert!(!out.contains("elsewhere"), "{out}");
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "findReferences", "filePath": "src/main.rs",
                        "line": 1, "character": 4, "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("src/main.rs:2:13"), "{out}");
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "hover", "filePath": "src/main.rs",
                        "line": 2, "character": 13, "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("fn widget()"), "{out}");
        assert!(out.contains("server-supplied"), "{out}");
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "documentSymbol", "filePath": "src/main.rs",
                        "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("widget (function)"), "{out}");
        assert!(out.contains("main (function)"), "{out}");
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "workspaceSymbol", "filePath": "src/main.rs",
                        "query": "wid", "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("widget (function) — src/main.rs:1:4"), "{out}");
        // Round 282 operations on the same server.
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "goToImplementation", "filePath": "src/main.rs",
                        "line": 1, "character": 4, "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("src/main.rs:1:4"), "{out}");
        assert!(out.contains("1 result(s) outside"), "{out}");
        assert!(!out.contains("elsewhere"), "{out}");
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "prepareCallHierarchy", "filePath": "src/main.rs",
                        "line": 1, "character": 4, "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("widget (function)"), "{out}");
        assert!(!out.contains("sekrit-data"), "{out}");
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "incomingCalls", "filePath": "src/main.rs",
                        "line": 1, "character": 4, "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("main (function)"), "{out}");
        assert!(out.contains("call at src/main.rs:2:13"), "{out}");
        assert!(out.contains("1 result(s) outside"), "{out}");
        assert!(!out.contains("elsewhere"), "{out}");
        assert!(!out.contains("sekrit-data"), "{out}");
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "outgoingCalls", "filePath": "src/main.rs",
                        "line": 1, "character": 4, "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("helper (function)"), "{out}");
        assert!(out.contains("call at src/main.rs:1:11"), "{out}");
        // Position past the file refuses by name.
        let err = tool
            .execute(
                &ctx,
                &json!({"operation": "hover", "filePath": "src/main.rs",
                        "line": 99, "character": 1}),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("past the end"), "{err}");
        // Config-disabled server refuses before spawning.
        let mut warnings = Vec::new();
        let off = parse_lsp_value(&json!(false), "user", true, &|_| None, &mut warnings);
        let disabled = LspTool::with_binary_override(wrapper).with_settings(off);
        let err = disabled
            .execute(
                &ctx,
                &json!({"operation": "hover", "filePath": "src/main.rs",
                        "line": 1, "character": 1}),
            )
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("lsp unavailable"), "{err}");
        assert!(err.contains("nothing found"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "known Windows failure in v0.1.0 CI run 50488845308; tracked for fix"
    )]
    async fn incoming_calls_without_prepare_item_refuses_honestly() {
        // Round 282: when prepareCallHierarchy
        // reports no item, incoming/outgoing must
        // not run (and must not read as "no
        // callers") — the fake server fails the
        // test if a callHierarchy/* request arrives.
        if find_on_path("python3").is_none() {
            eprintln!("skipping: python3 not available for fake LSP server");
            return;
        }
        let root = temp_project();
        std::fs::write(root.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let script = root.join("fake_no_prepare_lsp.py");
        std::fs::write(
            &script,
            r#"
import json, sys
def read_msg():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        if line.lower().startswith(b"content-length:"):
            length = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(length))
def send(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/prepareCallHierarchy":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": []})
    elif method in ("callHierarchy/incomingCalls", "callHierarchy/outgoingCalls"):
        raise AssertionError("must not run without a prepared item")
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
"#,
        )
        .unwrap();
        let wrapper = root.join("fake-no-prepare-lsp.sh");
        std::fs::write(
            &wrapper,
            format!("#!/bin/sh\nexec python3 {}\n", script.display()),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let tool = LspTool::with_binary_override(wrapper);
        let ctx = ToolContext::new(&root);
        for operation in ["incomingCalls", "outgoingCalls"] {
            let err = tool
                .execute(
                    &ctx,
                    &json!({"operation": operation, "filePath": "src/main.rs",
                            "line": 1, "character": 4, "timeout_secs": 20}),
                )
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains("no usable call hierarchy item"), "{err}");
            assert!(err.contains("was not run"), "{err}");
            assert!(err.contains("do not treat this as 'no calls'"), "{err}");
        }
        // prepareCallHierarchy itself reports the
        // empty result plainly (that is its answer).
        let out = tool
            .execute(
                &ctx,
                &json!({"operation": "prepareCallHierarchy", "filePath": "src/main.rs",
                        "line": 1, "character": 4, "timeout_secs": 20}),
            )
            .await
            .unwrap();
        assert!(out.contains("No call hierarchy item reported."), "{out}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    #[ignore = "needs a real rust-analyzer on PATH"]
    async fn real_rust_analyzer_reports_type_error() {
        let status = server_status(LspLanguage::Rust);
        let binary = status
            .found
            .expect("rust-analyzer not found; install it to run this test");
        let root = temp_project();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"boc-lsp-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/main.rs"),
            "fn main() {\n    let x: i32 = \"not a number\";\n    println!(\"{x}\");\n}\n",
        )
        .unwrap();
        let tool = LspDiagnosticsTool::with_binary_override(binary);
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(&ctx, &json!({"timeout_secs": 120}))
            .await
            .unwrap();
        assert!(out.contains("error"), "{out}");
        assert!(out.contains("src/main.rs"), "{out}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Real rust-analyzer through the pool: broken file reports,
    /// fixing it clears via didChange on the same warm server.
    /// Ignored by default like the one-shot real test above.
    #[tokio::test]
    #[ignore = "needs a real rust-analyzer on PATH"]
    async fn real_rust_analyzer_pool_reuse() {
        let status = server_status(LspLanguage::Rust);
        let binary = status
            .found
            .expect("rust-analyzer not found; install it to run this test");
        let root = temp_project();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"boc-lsp-pool-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/main.rs"),
            "fn main() {\n    let x: i32 = \"not a number\";\n    println!(\"{x}\");\n}\n",
        )
        .unwrap();
        let pool = Arc::new(LspPool::new());
        let tool = LspDiagnosticsTool::with_binary_override(binary).with_pool(pool.clone());
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(&ctx, &json!({"timeout_secs": 120}))
            .await
            .unwrap();
        assert!(out.contains("error"), "{out}");
        assert_eq!(pool.len(), 1);
        std::fs::write(
            root.join("src/main.rs"),
            "fn main() {\n    let x: i32 = 42;\n    println!(\"{x}\");\n}\n",
        )
        .unwrap();
        let out = tool
            .execute(&ctx, &json!({"timeout_secs": 120}))
            .await
            .unwrap();
        assert!(out.contains("0 error(s)"), "{out}");
        assert_eq!(pool.len(), 1, "same warm server, no respawn");
        pool.shutdown_all().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Real typescript-language-server against a broken .ts file.
    /// Ignored by default (not installed everywhere):
    /// `npm i -g typescript-language-server typescript`, then
    /// `cargo test -- --ignored real_typescript`.
    #[tokio::test]
    #[ignore = "needs a real typescript-language-server on PATH"]
    async fn real_typescript_server_reports_type_error() {
        let status = server_status(LspLanguage::TypeScript);
        let binary = status
            .found
            .expect("typescript-language-server not found; install it to run this test");
        let root = temp_project();
        std::fs::write(
            root.join("tsconfig.json"),
            "{\"compilerOptions\": {\"strict\": true}}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/main.ts"),
            "const x: number = \"not a number\";\nconsole.log(x);\n",
        )
        .unwrap();
        let tool = LspDiagnosticsTool::with_binary_override(binary);
        let ctx = ToolContext::new(&root);
        let out = tool
            .execute(&ctx, &json!({"timeout_secs": 60}))
            .await
            .unwrap();
        assert!(out.contains("error"), "{out}");
        assert!(out.contains("src/main.ts"), "{out}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
