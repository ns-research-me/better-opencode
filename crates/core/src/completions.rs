//! Shell completion scripts for the `boc` CLI (round 47).
//!
//! The CLI grew to 20 commands with subcommands and strict flags,
//! but there was no completion for any shell — every flag had to
//! be remembered or looked up in `boc --help`. This module is the
//! single data-driven spec of that surface (command, subcommand
//! and flag names, which flags take a value) plus pure generators
//! for bash, zsh, fish and PowerShell. `boc completions <shell>`
//! prints the script; nothing is written to disk by us, and the
//! user installs it where their shell expects it (the script
//! header says how).
//!
//! Honest limits: the scripts are **static**. They complete
//! command/subcommand/flag names and fall back to filename
//! completion elsewhere; they do not complete session ids,
//! provider/model names or MCP catalog ids, because that would
//! mean shelling out to `boc` (and reading the sessions database)
//! on every Tab press. They also cannot know that e.g. `boc chat`
//! flags only count before the prompt — flag names are offered
//! wherever the command word is present. Regenerate after
//! upgrading so new commands appear.
//!
//! The CLI pins this spec to its real dispatch table in a unit
//! test (`KNOWN_COMMANDS` vs [`COMMANDS`]), so a command added
//! to one and not the other fails the suite instead of silently
//! missing from completion.

/// One `--flag`. `takes_value` flags complete filenames (or
/// nothing specific) for the following word instead of offering
/// more flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompletionFlag {
    pub name: &'static str,
    pub takes_value: bool,
}

const fn flag(name: &'static str) -> CompletionFlag {
    CompletionFlag {
        name,
        takes_value: false,
    }
}
const fn vflag(name: &'static str) -> CompletionFlag {
    CompletionFlag {
        name,
        takes_value: true,
    }
}

/// One subcommand word (e.g. `pin` in `boc sessions pin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompletionSubcommand {
    pub name: &'static str,
    pub about: &'static str,
    pub flags: &'static [CompletionFlag],
}

const fn sub(
    name: &'static str,
    about: &'static str,
    flags: &'static [CompletionFlag],
) -> CompletionSubcommand {
    CompletionSubcommand { name, about, flags }
}

/// One top-level `boc` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompletionCommand {
    pub name: &'static str,
    pub about: &'static str,
    pub flags: &'static [CompletionFlag],
    pub subcommands: &'static [CompletionSubcommand],
}

const fn cmd(
    name: &'static str,
    about: &'static str,
    flags: &'static [CompletionFlag],
    subcommands: &'static [CompletionSubcommand],
) -> CompletionCommand {
    CompletionCommand {
        name,
        about,
        flags,
        subcommands,
    }
}

const JSON: &[CompletionFlag] = &[flag("--json")];
/// Round 357: shared by `agents` and its `agent`
/// alias so the two spellings cannot drift.
const AGENT_SUBS: &[CompletionSubcommand] = &[
    sub("list", "List agents", JSON),
    sub("show", "Print one agent with its prompt", JSON),
    sub(
        "create",
        "Create an agent Markdown file (non-interactive)",
        &[
            flag("--json"),
            flag("--dry-run"),
            vflag("--path"),
            vflag("--description"),
            vflag("--mode"),
            vflag("--permissions"),
            vflag("--tools"),
            vflag("--model"),
            vflag("--prompt"),
        ],
    ),
];
const NONE: &[CompletionFlag] = &[];
const NO_SUBS: &[CompletionSubcommand] = &[];

/// Every top-level command, in `boc --help` order. Keep in sync
/// with the CLI dispatch — a CLI unit test enforces the name set.
pub const COMMANDS: &[CompletionCommand] = &[
    cmd("doctor", "Read-only diagnostics", JSON, NO_SUBS),
    cmd(
        "debug",
        "Debug paths, resolved config and loaded agents (OpenCode debug)",
        &[flag("--json"), vflag("--format")],
        &[
            sub(
                "paths",
                "Print global paths, or one path alone",
                &[flag("--json"), vflag("--format")],
            ),
            sub(
                "config",
                "Print the resolved (merged) configuration, secrets redacted",
                &[flag("--json"), vflag("--format")],
            ),
            sub(
                "agent",
                "Show one loaded agent configuration",
                &[flag("--json"), vflag("--format")],
            ),
            sub(
                "agents",
                "List every loaded agent",
                &[flag("--json"), vflag("--format")],
            ),
        ],
    ),
    cmd(
        "config",
        "Inspect/edit config.json (redacted, unknown keys named)",
        JSON,
        &[
            sub("show", "Show effective config, redacted", JSON),
            sub("validate", "Fail on unknown keys or errors", JSON),
            sub("path", "Print config locations", JSON),
            sub("get", "Print the effective value of one config key", JSON),
            sub(
                "set",
                "Set one scalar config key",
                &[flag("--json"), flag("--dry-run")],
            ),
            sub(
                "unset",
                "Remove one top-level config key",
                &[flag("--json"), flag("--dry-run")],
            ),
        ],
    ),
    cmd(
        "permissions",
        "List and manage persisted permission rules",
        JSON,
        &[
            sub("list", "List permission rules", JSON),
            sub(
                "allow",
                "Always allow a tool",
                &[flag("--json"), vflag("--pattern")],
            ),
            sub(
                "deny",
                "Always deny a tool",
                &[flag("--json"), vflag("--pattern")],
            ),
            sub(
                "ask",
                "Always ask before a tool",
                &[flag("--json"), vflag("--pattern")],
            ),
            sub(
                "remove",
                "Revoke a permission rule",
                &[flag("--json"), vflag("--pattern")],
            ),
            sub("check", "Show what a call would do", JSON),
            sub(
                "reset",
                "Drop custom rules, restore defaults",
                &[flag("--json"), flag("--yes")],
            ),
        ],
    ),
    cmd(
        "models",
        "List built-in and configured providers and known models",
        &[
            flag("--json"),
            flag("--free"),
            flag("--verbose"),
            flag("--catalog"),
            vflag("--search"),
            vflag("--limit"),
        ],
        NO_SUBS,
    ),
    cmd(
        "auth",
        "List authenticated providers / log out (key source only, values never shown)",
        &[
            flag("--json"),
            vflag("--format"),
            flag("--all"),
            flag("--yes"),
            flag("--dry-run"),
        ],
        &[
            sub(
                "list",
                "List authenticated providers by key source",
                &[flag("--json"), vflag("--format"), flag("--all")],
            ),
            sub(
                "ls",
                "List authenticated providers by key source",
                &[flag("--json"), vflag("--format"), flag("--all")],
            ),
            sub(
                "logout",
                "Delete a provider key from the OS keyring (preview first)",
                &[
                    flag("--json"),
                    vflag("--format"),
                    flag("--yes"),
                    flag("--dry-run"),
                ],
            ),
        ],
    ),
    cmd(
        "mcp",
        "One-click MCP catalog",
        JSON,
        &[
            sub("list", "List the MCP catalog", JSON),
            sub("ls", "List the MCP catalog", JSON),
            sub("connect", "Install a catalog entry", JSON),
            sub(
                "add",
                "Add a custom MCP server (stdio command or --url)",
                &[
                    flag("--json"),
                    flag("--dry-run"),
                    flag("--disabled"),
                    flag("--oauth"),
                    vflag("--url"),
                    vflag("--env"),
                    vflag("--bearer-env"),
                ],
            ),
            sub("installed", "List installed MCP servers", JSON),
            sub(
                "check",
                "Probe installed MCP servers (initialize + tools/list)",
                &[flag("--json"), vflag("--timeout")],
            ),
            sub(
                "resources",
                "Explicitly list MCP resources and templates (connects only when asked)",
                &[flag("--json"), vflag("--timeout")],
            ),
            sub(
                "complete",
                "Ask a server for prompt/resource argument completions",
                &[
                    flag("--json"),
                    vflag("--timeout"),
                    vflag("--prompt"),
                    vflag("--resource"),
                    vflag("--arg"),
                    vflag("--value"),
                    vflag("--context"),
                ],
            ),
            sub(
                "subscribe",
                "Watch one MCP resource for update notifications",
                &[flag("--json"), vflag("--timeout"), vflag("--watch")],
            ),
            sub(
                "disable",
                "Stop an installed server auto-connecting in chat",
                &[flag("--json"), flag("--dry-run")],
            ),
            sub(
                "enable",
                "Let an installed server auto-connect in chat again",
                &[flag("--json"), flag("--dry-run")],
            ),
            sub(
                "auth",
                "List OAuth-capable servers and sign-in status (auth list|ls)",
                &[flag("--json"), flag("--all")],
            ),
            sub(
                "logout",
                "Clear a stored MCP sign-in from the OS keyring (preview first)",
                &[flag("--json"), flag("--dry-run"), flag("--yes")],
            ),
            sub(
                "debug",
                "Offline OAuth/connection diagnostics for one installed server",
                JSON,
            ),
            sub(
                "remove",
                "Uninstall an installed server (preview first)",
                &[
                    flag("--json"),
                    flag("--dry-run"),
                    flag("--yes"),
                    flag("--forget-sign-in"),
                ],
            ),
        ],
    ),
    cmd(
        "sessions",
        "List and manage saved sessions",
        &[
            flag("--json"),
            flag("--pinned"),
            flag("--archived"),
            vflag("--max-count"),
            vflag("-n"),
            vflag("--format"),
        ],
        &[
            sub(
                "list",
                "List saved sessions",
                &[
                    flag("--json"),
                    flag("--pinned"),
                    flag("--archived"),
                    vflag("--max-count"),
                    vflag("-n"),
                    vflag("--format"),
                ],
            ),
            sub("pin", "Keep a session at the top", JSON),
            sub("unpin", "Unpin a session", JSON),
            sub("archive", "Archive a session", JSON),
            sub("unarchive", "Unarchive a session", JSON),
            sub("show", "Inspect one session", JSON),
            sub("children", "List subagent child sessions", JSON),
            sub("rename", "Rename a session", JSON),
            sub(
                "delete",
                "Permanently delete one session (dry run first)",
                &[flag("--json"), flag("--yes")],
            ),
            sub("stats", "Read-only library overview", JSON),
            sub(
                "dedupe",
                "Find exact-duplicate sessions",
                &[
                    flag("--json"),
                    flag("--archive-copies"),
                    flag("--delete-archived-copies"),
                    flag("--yes"),
                ],
            ),
            sub(
                "archive-stale",
                "Archive long-inactive sessions (dry run first)",
                &[
                    flag("--json"),
                    vflag("--inactive-days"),
                    flag("--include-worktrees"),
                    flag("--yes"),
                ],
            ),
            sub(
                "prune",
                "Delete long-archived sessions (dry run first)",
                &[
                    flag("--json"),
                    vflag("--older-than"),
                    flag("--include-worktrees"),
                    flag("--yes"),
                ],
            ),
            sub(
                "compact",
                "Reclaim sessions database disk (dry run first)",
                &[flag("--json"), flag("--yes")],
            ),
            sub(
                "compact-history",
                "Summarize older history in one session (dry run first)",
                &[flag("--json"), vflag("--keep"), flag("--yes")],
            ),
            sub(
                "summarize",
                "Generate or show a session summary (explicit only)",
                &[flag("--json"), flag("--show")],
            ),
            sub(
                "search",
                "Full-text search titles and messages",
                &[flag("--json"), vflag("--limit")],
            ),
            sub(
                "fork",
                "Branch a session into a new one",
                &[flag("--json"), vflag("--upto"), vflag("--title")],
            ),
            sub(
                "export",
                "Export a transcript",
                &[
                    flag("--json"),
                    vflag("--format"),
                    vflag("--out"),
                    flag("--force"),
                    flag("--sanitize"),
                ],
            ),
            sub(
                "share",
                "Mint a local-first share link/bundle (redacted, no upload)",
                &[flag("--json"), vflag("--out"), flag("--force")],
            ),
            sub(
                "import",
                "Restore a JSON session export",
                &[
                    flag("--json"),
                    flag("--keep-project"),
                    vflag("--directory"),
                    flag("--skip-duplicates"),
                ],
            ),
            sub(
                "backup",
                "Back up every session",
                &[flag("--json"), vflag("--out"), flag("--force")],
            ),
            sub("verify", "Check a backup without importing", JSON),
            sub(
                "restore",
                "Restore a whole-library backup",
                &[
                    flag("--json"),
                    flag("--keep-project"),
                    flag("--skip-duplicates"),
                ],
            ),
        ],
    ),
    cmd(
        "share",
        "Local-first session sharing (self-contained link/bundle, no hosted upload)",
        JSON,
        &[
            sub(
                "create",
                "Mint a redacted share link or bundle for a session",
                &[flag("--json"), vflag("--out"), flag("--force")],
            ),
            sub(
                "open",
                "Read a share link/bundle as Markdown (stores nothing)",
                JSON,
            ),
            sub(
                "import",
                "Import a share link/bundle as a new session",
                &[
                    flag("--json"),
                    vflag("--directory"),
                    flag("--skip-duplicates"),
                ],
            ),
            sub("list", "List shares minted in this library", JSON),
            sub(
                "unshare",
                "Revoke a share in this library (copies cannot be recalled)",
                JSON,
            ),
        ],
    ),
    cmd(
        "memory",
        "MEMORY.md memory files",
        JSON,
        &[
            sub("list", "List memory files that load", JSON),
            sub("show", "Print the rendered memory section", JSON),
            sub(
                "search",
                "Find lines in loaded memory",
                &[flag("--json"), vflag("--limit")],
            ),
            sub(
                "add",
                "Append a durable fact",
                &[flag("--json"), flag("--user")],
            ),
        ],
    ),
    cmd(
        "usage",
        "Token usage and estimated cost",
        &[flag("--json"), vflag("--recent")],
        NO_SUBS,
    ),
    cmd(
        "stats",
        "Usage statistics by day/year window, project, model and tool",
        &[
            vflag("--days"),
            vflag("--year"),
            flag("--all"),
            flag("--models"),
            flag("--tools"),
            vflag("--limit"),
            flag("--cost"),
            vflag("--project"),
            flag("--json"),
        ],
        NO_SUBS,
    ),
    cmd(
        "commands",
        "Markdown custom/plugin slash commands",
        JSON,
        &[
            sub("list", "List slash commands", JSON),
            sub("expand", "Print an expanded prompt", JSON),
        ],
    ),
    cmd(
        "agents",
        "Built-in and custom agents (Markdown + JSON)",
        JSON,
        AGENT_SUBS,
    ),
    // Round 357: OpenCode's singular spelling;
    // same about/subcommands as `agents` (help
    // canonicalises the topic, the usage text
    // names the alias).
    cmd(
        "agent",
        "Built-in and custom agents (Markdown + JSON)",
        JSON,
        AGENT_SUBS,
    ),
    cmd(
        "formatters",
        "Effective formatter settings (opt-in, user/global config)",
        JSON,
        &[sub("list", "List formatter definitions", JSON)],
    ),
    cmd(
        "instructions",
        "AGENTS.md instruction files",
        JSON,
        &[
            sub("list", "List instruction files that load", JSON),
            sub("show", "Print the rendered instruction section", JSON),
        ],
    ),
    cmd(
        "init",
        "Draft a starter AGENTS.md from a local scan (no model)",
        &[flag("--json"), flag("--dry-run"), flag("--force")],
        NO_SUBS,
    ),
    cmd(
        "run",
        "Run a shell command locally (!shell runner), or --attach a turn to boc serve",
        &[
            flag("--json"),
            vflag("--cwd"),
            vflag("--timeout"),
            vflag("--attach"),
            vflag("--session"),
            flag("--continue"),
            flag("--fork"),
            vflag("--model"),
            vflag("--agent"),
            vflag("--variant"),
            vflag("--image"),
            vflag("--file"),
            vflag("-f"),
            flag("--plan"),
            vflag("--format"),
            flag("--auto"),
            flag("--yes"),
            flag("--deny-asks"),
            vflag("--token-file"),
            flag("--allow-remote"),
        ],
        NO_SUBS,
    ),
    cmd(
        "skills",
        "Markdown skills",
        JSON,
        &[
            sub("list", "List skills", JSON),
            sub("show", "Print a skill body or resource", JSON),
        ],
    ),
    cmd(
        "hooks",
        "Lifecycle hooks",
        JSON,
        &[sub("list", "List lifecycle hooks", JSON)],
    ),
    cmd(
        "tools",
        "Custom tools (code-defined, trust-gated)",
        &[flag("--json"), flag("--enable-project-tools")],
        &[
            sub(
                "list",
                "List custom tools (project tools disabled until opt-in)",
                &[flag("--json"), flag("--enable-project-tools")],
            ),
            sub(
                "show",
                "Show one custom tool definition",
                &[flag("--json"), flag("--enable-project-tools")],
            ),
            sub(
                "check",
                "Validate custom tools without executing anything",
                &[flag("--json"), flag("--enable-project-tools")],
            ),
        ],
    ),
    cmd(
        "worktrees",
        "Git worktree sessions",
        JSON,
        &[
            sub("list", "List git worktrees", JSON),
            sub(
                "create",
                "New branch and sibling worktree checkout",
                &[flag("--json"), vflag("--base")],
            ),
            sub(
                "remove",
                "Remove a linked worktree",
                &[flag("--json"), flag("--force"), flag("--delete-branch")],
            ),
            sub("prune", "Drop stale worktree registrations", JSON),
        ],
    ),
    cmd(
        "diff",
        "Diff hunks and per-hunk apply",
        JSON,
        &[sub(
            "apply",
            "Reconstruct keeping accepted hunks",
            &[
                flag("--json"),
                vflag("--accept"),
                vflag("--reject"),
                vflag("--out"),
            ],
        )],
    ),
    cmd(
        "update",
        "Check-only update stub",
        JSON,
        &[sub("check", "Check for an update", JSON)],
    ),
    cmd(
        "import",
        "Import existing OpenCode config",
        &[flag("--json"), flag("--ancestors")],
        NO_SUBS,
    ),
    cmd(
        "chat",
        "One agent turn (current folder, or --cwd)",
        &[
            flag("--json"),
            flag("--dry-run"),
            vflag("--max-steps"),
            vflag("--timeout"),
            vflag("--retries"),
            vflag("--temperature"),
            vflag("--top-p"),
            vflag("--top-k"),
            vflag("--min-p"),
            vflag("--frequency-penalty"),
            vflag("--presence-penalty"),
            vflag("--parallel-tool-calls"),
            vflag("--stop"),
            vflag("--response-format"),
            vflag("--tool-choice"),
            vflag("--max-output-tokens"),
            vflag("--seed"),
            vflag("--reasoning-effort"),
            vflag("--variant"),
            vflag("--agent"),
            vflag("--append-system-prompt"),
            vflag("--append-system-prompt-file"),
            vflag("--tools"),
            vflag("--exclude-tools"),
            flag("--no-tools"),
            flag("--no-save"),
            flag("--archived"),
            vflag("--cwd"),
            vflag("--title"),
            vflag("--prompt-file"),
            flag("--default"),
            vflag("--session"),
            flag("--continue"),
            vflag("--fork"),
            vflag("--upto"),
            flag("--yes"),
            flag("--deny-asks"),
            flag("--thinking"),
            flag("--plan"),
            flag("--no-instructions"),
            flag("--no-memory"),
            flag("--no-skills"),
            flag("--no-hooks"),
            flag("--no-mcp"),
            flag("--enable-project-hooks"),
            flag("--enable-project-tools"),
            flag("--no-custom-tools"),
            vflag("--worktree"),
            vflag("--base"),
            vflag("--image"),
            vflag("--file"),
            vflag("-f"),
        ],
        NO_SUBS,
    ),
    cmd(
        "tui",
        "Full terminal UI (sessions, streaming chat, pickers)",
        &[
            vflag("--session"),
            vflag("--model"),
            vflag("--agent"),
            flag("--plan"),
        ],
        NO_SUBS,
    ),
    cmd(
        "serve",
        "Local HTTP server + web UI (loopback, token required)",
        &[
            vflag("--host"),
            vflag("--port"),
            vflag("--cwd"),
            vflag("--token-file"),
            flag("--allow-non-loopback"),
        ],
        NO_SUBS,
    ),
    cmd(
        "webui",
        "Web UI server (same as serve; --open launches a browser)",
        &[
            vflag("--host"),
            vflag("--port"),
            vflag("--cwd"),
            vflag("--token-file"),
            flag("--allow-non-loopback"),
            flag("--open"),
        ],
        NO_SUBS,
    ),
    cmd(
        "attach",
        "Terminal client for a running boc serve",
        &[
            vflag("--url"),
            vflag("--session"),
            flag("--continue"),
            flag("--fork"),
            vflag("--model"),
            vflag("--agent"),
            vflag("--variant"),
            vflag("--image"),
            vflag("--file"),
            vflag("-f"),
            flag("--plan"),
            flag("--json"),
            flag("--yes"),
            flag("--deny-asks"),
            vflag("--token-file"),
            flag("--allow-remote"),
        ],
        NO_SUBS,
    ),
    cmd(
        "acp",
        "Agent Client Protocol over stdio JSON-RPC (IDE)",
        &[vflag("--cwd")],
        NO_SUBS,
    ),
    cmd(
        "lsp",
        "Language-server diagnostics and queries",
        &[flag("--json"), vflag("--language"), vflag("--timeout")],
        &[sub(
            "query",
            "One lsp operation (definition/references/hover/symbols)",
            &[flag("--json"), vflag("--query"), vflag("--timeout")],
        )],
    ),
    cmd(
        "web",
        "Gated web fetch and search",
        NONE,
        &[
            sub(
                "fetch",
                "Fetch a page as text",
                &[
                    flag("--json"),
                    vflag("--format"),
                    vflag("--timeout"),
                    flag("--allow-private"),
                ],
            ),
            sub(
                "search",
                "Web search",
                &[flag("--json"), vflag("--limit"), flag("--allow-private")],
            ),
        ],
    ),
    cmd(
        "completions",
        "Print a shell completion script",
        JSON,
        &[
            sub("bash", "Bash completion script", JSON),
            sub("zsh", "Zsh completion script", JSON),
            sub("fish", "Fish completion script", JSON),
            sub("powershell", "PowerShell completion script", JSON),
        ],
    ),
];

/// Words offered at the top level beside the commands.
pub const TOP_LEVEL_WORDS: &[&str] = &["--help", "-h", "help", "--version", "-V", "version"];

/// A shell we can generate completion for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionShell {
    Bash,
    Zsh,
    Fish,
    PowerShell,
}

impl CompletionShell {
    /// Parse a shell name. `pwsh` is accepted as an alias for
    /// PowerShell (it is the executable name); the canonical name
    /// is what reports should print.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "bash" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            "powershell" | "pwsh" => Some(Self::PowerShell),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
            Self::PowerShell => "powershell",
        }
    }

    /// Conventional file name for the generated script.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Bash => "boc",
            Self::Zsh => "_boc",
            Self::Fish => "boc.fish",
            Self::PowerShell => "boc.ps1",
        }
    }

    /// How a user installs the script. Printed in the script
    /// header and in the `--json` report; we never write it.
    pub fn install_hint(self) -> &'static str {
        match self {
            Self::Bash => "boc completions bash > ~/.local/share/bash-completion/completions/boc",
            Self::Zsh => "boc completions zsh > \"${fpath[1]}/_boc\" (then restart zsh)",
            Self::Fish => "boc completions fish > ~/.config/fish/completions/boc.fish",
            Self::PowerShell => {
                "boc completions powershell > boc.ps1, then dot-source it from $PROFILE"
            }
        }
    }

    /// Generate the completion script. Pure and deterministic:
    /// same spec in, byte-identical script out.
    pub fn script(self) -> String {
        match self {
            Self::Bash => bash_script(),
            Self::Zsh => zsh_script(),
            Self::Fish => fish_script(),
            Self::PowerShell => powershell_script(),
        }
    }
}

/// All shells, for usage text and tests.
pub const SHELLS: &[CompletionShell] = &[
    CompletionShell::Bash,
    CompletionShell::Zsh,
    CompletionShell::Fish,
    CompletionShell::PowerShell,
];

fn header(shell: CompletionShell, comment: &str) -> String {
    format!(
        "{comment} boc completion for {name} — generated by `boc completions {name}`.\n\
         {comment} Static: command/subcommand/flag names only (no session ids or\n\
         {comment} model names are looked up). Regenerate after upgrading boc.\n\
         {comment} Install: {hint}\n",
        name = shell.name(),
        hint = shell.install_hint(),
    )
}

fn flag_names(flags: &[CompletionFlag]) -> Vec<&'static str> {
    flags.iter().map(|f| f.name).collect()
}

/// Round 48: every command and subcommand accepts exact-
/// position help (`boc <command> [<subcommand>] --help`, also
/// `-h`/`help`), and `boc help <command> [<subcommand>]` is a
/// topic path. The generators offer those words everywhere
/// they are valid, from this one list.
const HELP_WORDS: &[&str] = &["help", "--help", "-h"];

fn with_help(mut words: Vec<&'static str>) -> Vec<&'static str> {
    words.extend(HELP_WORDS.iter().copied());
    words
}

fn all_value_flags() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for command in COMMANDS {
        for f in command
            .flags
            .iter()
            .chain(command.subcommands.iter().flat_map(|s| s.flags.iter()))
        {
            if f.takes_value && !out.contains(&f.name) {
                out.push(f.name);
            }
        }
    }
    out
}

fn bash_script() -> String {
    let mut s = header(CompletionShell::Bash, "#");
    s.push_str(
        "_boc() {\n\
         \x20   local cur prev cmd sub words\n\
         \x20   cur=\"${COMP_WORDS[COMP_CWORD]}\"\n\
         \x20   prev=\"${COMP_WORDS[COMP_CWORD-1]:-}\"\n\
         \x20   cmd=\"${COMP_WORDS[1]:-}\"\n\
         \x20   sub=\"${COMP_WORDS[2]:-}\"\n",
    );
    // A value-taking flag completes filenames for its value.
    s.push_str(&format!(
        "    case \"$prev\" in\n        {})\n            COMPREPLY=( $(compgen -f -- \"$cur\") )\n            return\n            ;;\n    esac\n",
        all_value_flags().join("|")
    ));
    let top: Vec<&str> = COMMANDS
        .iter()
        .map(|c| c.name)
        .chain(TOP_LEVEL_WORDS.iter().copied())
        .collect();
    s.push_str(&format!(
        "    if [[ $COMP_CWORD -eq 1 ]]; then\n        COMPREPLY=( $(compgen -W \"{}\" -- \"$cur\") )\n        return\n    fi\n    words=\"\"\n    case \"$cmd\" in\n",
        top.join(" ")
    ));
    for command in COMMANDS {
        let mut second: Vec<&str> = command.subcommands.iter().map(|x| x.name).collect();
        second.extend(flag_names(command.flags));
        s.push_str(&format!(
            "        {})\n            if [[ $COMP_CWORD -eq 2 ]]; then\n                words=\"{}\"\n            else\n                case \"$sub\" in\n",
            command.name,
            with_help(second).join(" ")
        ));
        for subcommand in command.subcommands {
            s.push_str(&format!(
                "                    {}) words=\"{}\" ;;\n",
                subcommand.name,
                with_help(flag_names(subcommand.flags)).join(" ")
            ));
        }
        s.push_str(&format!(
            "                    *) words=\"{}\" ;;\n                esac\n            fi\n            ;;\n",
            with_help(flag_names(command.flags)).join(" ")
        ));
    }
    // `boc help <command> [<subcommand>]`: topics, not files.
    let topics: Vec<&str> = COMMANDS.iter().map(|c| c.name).collect();
    s.push_str(&format!(
        "        help)\n            if [[ $COMP_CWORD -eq 2 ]]; then\n                words=\"{}\"\n            else\n                case \"$sub\" in\n",
        topics.join(" ")
    ));
    for command in COMMANDS {
        let subs: Vec<&str> = command.subcommands.iter().map(|x| x.name).collect();
        s.push_str(&format!(
            "                    {}) words=\"{}\" ;;\n",
            command.name,
            subs.join(" ")
        ));
    }
    s.push_str("                    *) words=\"\" ;;\n                esac\n            fi\n            ;;\n");
    s.push_str(
        "    esac\n\
         \x20   if [[ $COMP_CWORD -le 2 || \"$cur\" == -* || \"$cmd\" == help ]]; then\n\
         \x20       COMPREPLY=( $(compgen -W \"$words\" -- \"$cur\") )\n\
         \x20   else\n\
         \x20       COMPREPLY=( $(compgen -f -- \"$cur\") )\n\
         \x20   fi\n\
         }\n\
         complete -F _boc boc\n",
    );
    s
}

fn zsh_script() -> String {
    let mut s = String::from("#compdef boc\n");
    s.push_str(&header(CompletionShell::Zsh, "#"));
    s.push_str("_boc() {\n    local -a commands\n    commands=(\n");
    for command in COMMANDS {
        s.push_str(&format!("        '{}:{}'\n", command.name, command.about));
    }
    for word in TOP_LEVEL_WORDS {
        s.push_str(&format!("        '{word}:boc {word}'\n"));
    }
    s.push_str(
        "    )\n    if (( CURRENT == 2 )); then\n        _describe 'command' commands\n        return\n    fi\n    case \"${words[2]}\" in\n",
    );
    for command in COMMANDS {
        s.push_str(&format!("        {})\n", command.name));
        if command.subcommands.is_empty() {
            s.push_str(&format!(
                "            compadd -- {}\n            _files\n            ;;\n",
                with_help(flag_names(command.flags)).join(" ")
            ));
            continue;
        }
        s.push_str("            if (( CURRENT == 3 )); then\n                local -a subcommands\n                subcommands=(\n");
        for subcommand in command.subcommands {
            s.push_str(&format!(
                "                    '{}:{}'\n",
                subcommand.name, subcommand.about
            ));
        }
        for f in with_help(flag_names(command.flags)) {
            s.push_str(&format!("                    '{f}:flag'\n"));
        }
        s.push_str(
            "                )\n                _describe 'subcommand' subcommands\n            else\n                case \"${words[3]}\" in\n",
        );
        for subcommand in command.subcommands {
            s.push_str(&format!(
                "                    {}) compadd -- {} ;;\n",
                subcommand.name,
                with_help(flag_names(subcommand.flags)).join(" ")
            ));
        }
        s.push_str(&format!(
            "                    *) compadd -- {} ;;\n                esac\n                _files\n            fi\n            ;;\n",
            with_help(flag_names(command.flags)).join(" ")
        ));
    }
    // `boc help <command> [<subcommand>]`: topics, not files.
    s.push_str("        help)\n            if (( CURRENT == 3 )); then\n                local -a topics\n                topics=(\n");
    for command in COMMANDS {
        s.push_str(&format!(
            "                    '{}:{}'\n",
            command.name, command.about
        ));
    }
    s.push_str("                )\n                _describe 'help topic' topics\n            else\n                case \"${words[3]}\" in\n");
    for command in COMMANDS {
        let subs: Vec<&str> = command.subcommands.iter().map(|x| x.name).collect();
        s.push_str(&format!(
            "                    {}) compadd -- {} ;;\n",
            command.name,
            subs.join(" ")
        ));
    }
    s.push_str("                esac\n            fi\n            ;;\n");
    s.push_str("    esac\n}\n_boc \"$@\"\n");
    s
}

/// Short flag descriptions for fish (the only generator that
/// shows them). Unknown flags get a generic label.
fn flag_about(name: &str) -> &'static str {
    match name {
        "--json" => "Machine-readable JSON report",
        "--yes" => "Confirm (default is a dry run or refusal)",
        "--deny-asks" => "Deny permission asks without prompting",
        "--thinking" => "Show model reasoning on stderr",
        "--force" => "Overwrite / proceed despite the guard",
        "--free" => "Only known-free models",
        "--verbose" => "Per-model pricing/capability metadata (models list)",
        "--catalog" => "Browse the public Models.dev catalog (network, read-only)",
        "--search" => "Catalog search text (with --catalog)",
        "--limit" => "Most catalog models to list (with --catalog)",
        "--pinned" => "Only pinned sessions",
        "--archived" => "Only archived sessions",
        "--max-count" | "-n" => "Keep only the first N sessions in list order",
        "--format" => "Output format (table or json for sessions list)",
        "--plan" => "Read-only plan mode",
        "--file" | "-f" => "Attach a file to the message (repeatable)",
        "--days" => "Stats window: last N UTC calendar days",
        "--year" => "Stats window: whole UTC calendar year (YYYY)",
        "--allow-private" => "Allow private/local addresses",
        "--keep-project" => "Keep the project/worktree binding",
        "--directory" => "Bind the imported session to this folder",
        "--skip-duplicates" => "Skip exact copies already stored",
        "--out" => "Write to this file instead of stdout",
        "--include-worktrees" => "Include worktree-bound sessions",
        "--archive-copies" => "Archive redundant duplicate copies",
        "--delete-archived-copies" => "Delete archived duplicate copies",
        "--delete-branch" => "Also delete the boc branch",
        "--user" => "User scope (every project)",
        "--help" => "Show help for this command",
        _ => "Option",
    }
}

fn fish_script() -> String {
    let mut s = header(CompletionShell::Fish, "#");
    for command in COMMANDS {
        s.push_str(&format!(
            "complete -c boc -n __fish_use_subcommand -a {} -d '{}'\n",
            command.name, command.about
        ));
    }
    for word in ["help", "version"] {
        s.push_str(&format!(
            "complete -c boc -n __fish_use_subcommand -a {word} -d 'boc {word}'\n"
        ));
    }
    s.push_str("complete -c boc -n __fish_use_subcommand -s h -l help -d 'Show help'\n");
    s.push_str("complete -c boc -n __fish_use_subcommand -s V -l version -d 'Show version'\n");
    for command in COMMANDS {
        let subs: Vec<&str> = command.subcommands.iter().map(|x| x.name).collect();
        for subcommand in command.subcommands {
            s.push_str(&format!(
                "complete -c boc -n '__fish_seen_subcommand_from {}; and not __fish_seen_subcommand_from {}' -a {} -d '{}'\n",
                command.name,
                subs.join(" "),
                subcommand.name,
                subcommand.about
            ));
            for f in subcommand.flags {
                s.push_str(&fish_flag_line(
                    &format!(
                        "__fish_seen_subcommand_from {}; and __fish_seen_subcommand_from {}",
                        command.name, subcommand.name
                    ),
                    f,
                ));
            }
        }
        // Command-level flags: only before a subcommand word, so
        // e.g. `sessions --pinned` is offered but not after `pin`.
        let condition = if subs.is_empty() {
            format!("__fish_seen_subcommand_from {}", command.name)
        } else {
            format!(
                "__fish_seen_subcommand_from {}; and not __fish_seen_subcommand_from {}",
                command.name,
                subs.join(" ")
            )
        };
        for f in command.flags {
            s.push_str(&fish_flag_line(&condition, f));
        }
        // Exact-position help (round 48) at command level.
        s.push_str(&format!(
            "complete -c boc -n '{condition}' -a help -d 'Show help for this command'\n"
        ));
        s.push_str(&format!(
            "complete -c boc -n '{condition}' -s h -l help -d 'Show help for this command'\n"
        ));
    }
    // `boc help <command> [<subcommand>]`: topics, not files.
    let topics: Vec<&str> = COMMANDS.iter().map(|c| c.name).collect();
    for command in COMMANDS {
        s.push_str(&format!(
            "complete -c boc -n '__fish_seen_subcommand_from help; and not __fish_seen_subcommand_from {}' -a {} -d '{}'\n",
            topics.join(" "),
            command.name,
            command.about
        ));
        let subs: Vec<&str> = command.subcommands.iter().map(|x| x.name).collect();
        for subcommand in command.subcommands {
            s.push_str(&format!(
                "complete -c boc -n '__fish_seen_subcommand_from help; and __fish_seen_subcommand_from {}; and not __fish_seen_subcommand_from {}' -a {} -d '{}'\n",
                command.name,
                subs.join(" "),
                subcommand.name,
                subcommand.about
            ));
            // Exact-position help at subcommand level.
            let condition = format!(
                "__fish_seen_subcommand_from {}; and __fish_seen_subcommand_from {}",
                command.name, subcommand.name
            );
            s.push_str(&format!(
                "complete -c boc -n '{condition}' -a help -d 'Show help for this subcommand'\n"
            ));
            s.push_str(&format!(
                "complete -c boc -n '{condition}' -s h -l help -d 'Show help for this subcommand'\n"
            ));
        }
    }
    s
}

fn fish_flag_line(condition: &str, f: &CompletionFlag) -> String {
    let value = if f.takes_value { " -r" } else { "" };
    // Round 364: `-n` is the first short flag in the spec;
    // fish spells those `-s n`, not `-l n`.
    let spelling = match f.name.strip_prefix("--") {
        Some(long) => format!("-l {long}"),
        None => format!("-s {}", f.name.trim_start_matches('-')),
    };
    format!(
        "complete -c boc -n '{condition}' {spelling}{value} -d '{}'\n",
        flag_about(f.name)
    )
}

fn powershell_script() -> String {
    let mut s = header(CompletionShell::PowerShell, "#");
    s.push_str(
        "Register-ArgumentCompleter -CommandName boc -ScriptBlock {\n\
         \x20   param($wordToComplete, $commandAst, $cursorPosition)\n\
         \x20   $words = @($commandAst.CommandElements | ForEach-Object { $_.ToString() })\n\
         \x20   $candidates = @()\n",
    );
    let top: Vec<String> = COMMANDS
        .iter()
        .map(|c| format!("'{}'", c.name))
        .chain(TOP_LEVEL_WORDS.iter().map(|w| format!("'{w}'")))
        .collect();
    s.push_str(&format!(
        "    if ($words.Count -le 2) {{\n        $candidates = @({})\n    }} elseif ($words.Count -eq 3) {{\n        switch ($words[1]) {{\n",
        top.join(", ")
    ));
    for command in COMMANDS {
        let mut second: Vec<String> = command
            .subcommands
            .iter()
            .map(|x| format!("'{}'", x.name))
            .collect();
        second.extend(flag_names(command.flags).iter().map(|f| format!("'{f}'")));
        second.extend(HELP_WORDS.iter().map(|w| format!("'{w}'")));
        s.push_str(&format!(
            "            '{}' {{ $candidates = @({}) }}\n",
            command.name,
            second.join(", ")
        ));
    }
    // `boc help <command>`: topics, not files.
    let topics: Vec<String> = COMMANDS.iter().map(|c| format!("'{}'", c.name)).collect();
    s.push_str(&format!(
        "            'help' {{ $candidates = @({}) }}\n",
        topics.join(", ")
    ));
    s.push_str("        }\n    } else {\n        switch (\"$($words[1]) $($words[2])\") {\n");
    for command in COMMANDS {
        for subcommand in command.subcommands {
            let mut flags: Vec<String> = flag_names(subcommand.flags)
                .iter()
                .map(|f| format!("'{f}'"))
                .collect();
            flags.extend(HELP_WORDS.iter().map(|w| format!("'{w}'")));
            s.push_str(&format!(
                "            '{} {}' {{ $candidates = @({}) }}\n",
                command.name,
                subcommand.name,
                flags.join(", ")
            ));
        }
    }
    // `boc help <command> <subcommand>` topics.
    for command in COMMANDS {
        let subs: Vec<String> = command
            .subcommands
            .iter()
            .map(|x| format!("'{}'", x.name))
            .collect();
        s.push_str(&format!(
            "            'help {}' {{ $candidates = @({}) }}\n",
            command.name,
            subs.join(", ")
        ));
    }
    s.push_str("            default {\n                switch ($words[1]) {\n");
    for command in COMMANDS {
        let mut flags: Vec<String> = flag_names(command.flags)
            .iter()
            .map(|f| format!("'{f}'"))
            .collect();
        flags.extend(HELP_WORDS.iter().map(|w| format!("'{w}'")));
        s.push_str(&format!(
            "                    '{}' {{ $candidates = @({}) }}\n",
            command.name,
            flags.join(", ")
        ));
    }
    s.push_str(
        "                }\n            }\n        }\n    }\n\
         \x20   $candidates | Where-Object { $_ -like \"$wordToComplete*\" } | ForEach-Object {\n\
         \x20       [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)\n\
         \x20   }\n\
         }\n",
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn spec_is_well_formed() {
        // No duplicate commands, subcommands or flags; every
        // name is completion-safe (no spaces/quotes to escape).
        let mut names = HashSet::new();
        for command in COMMANDS {
            assert!(names.insert(command.name), "duplicate {}", command.name);
            assert!(!command.about.contains('\''), "{}", command.name);
            let mut subs = HashSet::new();
            for subcommand in command.subcommands {
                assert!(subs.insert(subcommand.name), "{}", subcommand.name);
                assert!(!subcommand.about.contains('\''), "{}", subcommand.name);
                let mut flags = HashSet::new();
                for f in subcommand.flags {
                    assert!(
                        f.name.starts_with("--") || (f.name.len() == 2 && f.name.starts_with('-')),
                        "{}",
                        f.name
                    );
                    assert!(flags.insert(f.name), "{}", f.name);
                }
            }
            let mut flags = HashSet::new();
            for f in command.flags {
                assert!(
                    f.name.starts_with("--") || (f.name.len() == 2 && f.name.starts_with('-')),
                    "{}",
                    f.name
                );
                assert!(flags.insert(f.name), "{}", f.name);
            }
        }
        // The sessions surface is the big one; pin its size so a
        // dropped verb is a visible change, not a silent one.
        let sessions = COMMANDS.iter().find(|c| c.name == "sessions").unwrap();
        assert_eq!(sessions.subcommands.len(), 24); // round 370: share
        assert!(sessions
            .subcommands
            .iter()
            .any(|s| s.name == "archive-stale"));
    }

    #[test]
    fn shell_parse_and_names() {
        assert_eq!(CompletionShell::parse("bash"), Some(CompletionShell::Bash));
        assert_eq!(CompletionShell::parse("zsh"), Some(CompletionShell::Zsh));
        assert_eq!(CompletionShell::parse("fish"), Some(CompletionShell::Fish));
        assert_eq!(
            CompletionShell::parse("powershell"),
            Some(CompletionShell::PowerShell)
        );
        // pwsh is the executable name; canonical name stays long.
        assert_eq!(
            CompletionShell::parse("pwsh"),
            Some(CompletionShell::PowerShell)
        );
        assert_eq!(CompletionShell::PowerShell.name(), "powershell");
        assert_eq!(CompletionShell::parse("tcsh"), None);
        assert_eq!(CompletionShell::parse("BASH"), None);
        assert_eq!(CompletionShell::parse(""), None);
        for shell in SHELLS {
            assert!(shell.install_hint().contains("boc completions"));
            assert!(!shell.file_name().is_empty());
        }
    }

    #[test]
    fn every_script_covers_the_whole_spec() {
        for shell in SHELLS {
            let script = shell.script();
            // Deterministic and self-describing.
            assert_eq!(script, shell.script(), "{}", shell.name());
            assert!(
                script.contains("generated by `boc completions"),
                "{}",
                shell.name()
            );
            assert!(script.contains("Static:"), "{}", shell.name());
            for command in COMMANDS {
                assert!(
                    script.contains(command.name),
                    "{} missing {}",
                    shell.name(),
                    command.name
                );
                for subcommand in command.subcommands {
                    assert!(
                        script.contains(subcommand.name),
                        "{} missing {} {}",
                        shell.name(),
                        command.name,
                        subcommand.name
                    );
                    for f in subcommand.flags {
                        // Fish spells long flags without the dashes.
                        let needle = if *shell == CompletionShell::Fish {
                            // Round 364: short flags are `-s n`.
                            match f.name.strip_prefix("--") {
                                Some(long) => format!("-l {long}"),
                                None => format!("-s {}", f.name.trim_start_matches('-')),
                            }
                        } else {
                            f.name.to_string()
                        };
                        assert!(
                            script.contains(&needle),
                            "{} missing {needle}",
                            shell.name()
                        );
                    }
                }
                for f in command.flags {
                    let needle = if *shell == CompletionShell::Fish {
                        match f.name.strip_prefix("--") {
                            Some(long) => format!("-l {long}"),
                            None => format!("-s {}", f.name.trim_start_matches('-')),
                        }
                    } else {
                        f.name.to_string()
                    };
                    assert!(
                        script.contains(&needle),
                        "{} missing {needle}",
                        shell.name()
                    );
                }
            }
        }
        // Shell-specific registration lines.
        assert!(CompletionShell::Bash
            .script()
            .contains("complete -F _boc boc"));
        assert!(CompletionShell::Zsh.script().starts_with("#compdef boc\n"));
        assert!(CompletionShell::Fish
            .script()
            .contains("complete -c boc -n __fish_use_subcommand -a sessions"));
        assert!(CompletionShell::PowerShell
            .script()
            .contains("Register-ArgumentCompleter -CommandName boc"));
        // Round 48: help words and help topics complete too.
        for shell in SHELLS {
            let script = shell.script();
            // Fish spells long flags without the dashes.
            let needle = if *shell == CompletionShell::Fish {
                "-l help"
            } else {
                "--help"
            };
            assert!(script.contains(needle), "{} missing {needle}", shell.name());
            assert!(script.contains("help"), "{} missing help", shell.name());
        }
        let bash = CompletionShell::Bash.script();
        assert!(bash.contains("help)"), "{bash}");
        assert!(bash.contains("sessions) words=\"list pin unpin"), "{bash}");
        assert!(CompletionShell::Zsh.script().contains("help topic"));
        assert!(CompletionShell::Fish
            .script()
            .contains("__fish_seen_subcommand_from help"));
        assert!(CompletionShell::PowerShell
            .script()
            .contains("'help sessions'"));
        // Value-taking flags are known to bash (filename fallback).
        assert!(all_value_flags().contains(&"--inactive-days"));
        assert!(all_value_flags().contains(&"--image"));
        assert!(!all_value_flags().contains(&"--json"));
    }
}
