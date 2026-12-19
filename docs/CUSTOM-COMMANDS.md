# Custom & plugin commands (Markdown + JSON config)

A custom command is a prompt template you invoke as
`/name args` in the composer (or in `boc chat … "/name args"`),
defined as a Markdown file or (round 231, OpenCode parity) a
`"command"` / `"commands"` entry in JSON config.
Plugins are just folders of such files — no code execution, no
install step, no registry.

## Where files live

First definition of a name wins, in this order:

| Priority | Location | Source label |
| --- | --- | --- |
| 1 | `<project>/.boc/commands/*.md` | project |
| 2 | `<project>/.opencode/command/*.md`, `<project>/.opencode/commands/*.md` | project (.opencode) |
| 3 | `"command"`/`"commands"` in `<project>/.opencode/opencode.json(c)`, then `<project>/opencode.json(c)` | project (opencode.json) |
| 4 | `<app config dir>/commands/*.md`, then `"command"`/`"commands"` in `<app config dir>/config.json`, then an `OPENCODE_CONFIG` file | user / global (opencode) |
| 5 | `<global>/command/*.md`, `<global>/commands/*.md`, then `"command"`/`"commands"` in `<global>/opencode.json(c)` (`<global>` = `OPENCODE_CONFIG_DIR` or `~/.config/opencode`) | global (opencode) |
| 6 | `<project>/.boc/plugins/<plugin>/commands/*.md` | project plugin |
| 7 | `<app config dir>/plugins/<plugin>/commands/*.md` | user plugin |

- The file name is the command name: `review.md` → `/review`.
  Names are lowercase letters/digits, `-`, `_`.
- A subdirectory namespaces: `commands/git/log.md` → `/git:log`.
- Plugin commands are namespaced by folder:
  `plugins/git-tools/commands/commit-msg.md` →
  `/git-tools:commit-msg`.
- Settings → **Custom commands** lists everything that loaded
  (with source paths and warnings); the command palette
  (Ctrl+Shift+P) offers each `/name` and fills the composer.
  `boc commands` prints the same list headlessly.
- Broken files never block the rest — they are reported as
  skipped, with the reason. Files over 64 KiB, symlinked
  files/folders, and anything past 200 commands are skipped.
  JSON config files over 1 MiB, symlinked, or unparseable are
  skipped whole for commands (one reported error, never a
  silent partial). Markdown beats JSON for the same name;
  when both maps name one command, a valid native V2
  `"commands"` entry wins over `"command"` (round 296;
  an invalid V2 entry falls back with a warning).
- Working examples live in [`examples/`](../examples/README.md);
  they are not loaded until you copy them into place.

## File format

```markdown
---
description: Review a file for bugs (read-only)
argument-hint: "[path]"
mode: plan
model: inferway/qwen3-coder-uncensored
---
Review @$1 for correctness bugs. Extra context: $ARGUMENTS
```

Frontmatter is optional YAML-lite (`key: value` lines between
`---` fences). Recognized keys:

| Key | Effect |
| --- | --- |
| `description` | Shown in Settings and the palette. |
| `argument-hint` | Shown next to the name; a hint for you, not enforced. |
| `mode: plan\|build` (alias `agent:`) | Wins over the UI/CLI mode for that one turn, and loads that built-in's override agent when one exists. `plan` is enforced read-only in core. |
| `agent: <custom name>` | Round 242: a primary/all agent governs the turn (prompt, steps, sampling, `permission:`/`tools:`), replacing the picker/default selection; a subagent agent runs as a read-only child (below). An unknown/disabled agent refuses the turn by name before anything is stored. An explicit CLI `--agent` wins over it. |
| `subtask: true\|false` (alias `subagent:`) | Round 242: `true` runs the expanded prompt as a deterministic read-only child before the primary turn (any agent, or the generic `task` child when none is named; the report joins the primary prompt — not a background child session, and the child runs on the turn's model). `false` forces the current session, even for a subagent agent. Absent follows the agent's kind. `subagent` wins when both are given. |
| `model: preset/model` or `preset::model` | Wins over the command agent's `model:`, which wins over the selected model — applied **only** when the preset is one this build knows; otherwise the selected model is used and the result says so. (In the CLI both apply only with `--default`; an explicit preset/model wins there.) |
| `model: preset/model#variant` or `variant: <name>` | Round 297: the command variant applies to the turn (explicit flag / Reasoning picker > command variant > agent > config). V2 joins it to the model (`#variant` wins over a separate V1 `variant:`); a separate `variant:` with no `model:` applies to the turn model. A reasoning-level name (`low`/`high`/`max`/…) applies as reasoning effort; any other name resolves only against a variant declared for that exact model in trusted/user config, otherwise it is named not applied. A variant tied to a command model that does not apply is named not applied too — never retargeted at a different model. Sampling reports source `command`. |

Unknown keys, a bad `mode:` value and `name:` (the file name
wins) produce visible warnings, never silent drops.

## JSON config format (round 231)

```jsonc
{
  "command": {
    "test": {
      "template": "Run the full test suite. Focus: $ARGUMENTS",
      "description": "Run tests with coverage",
      "agent": "build",
      "model": "anthropic/claude-haiku-5-5"
    }
  }
}
```

`template` is required (the Markdown body equivalent);
`description`, `agent`, `model`, `variant`,
`subtask`/`subagent` behave as in frontmatter
(`subagent` wins when both are given; `model#variant`
wins over a separate `variant`).
Wrong-typed fields warn by name and are ignored — values are
never echoed. A whole-template `"{file:<path>}"` reads from
inside the config file's own directory tree (`..`/symlink
escapes refuse); `{env:...}` is never substituted, so a
secret cannot land in a prompt or listing. `boc import`
carries the maps raw, config inspection/`boc config get
command` show names only (never templates), and wholesale
`boc config set|unset command` refuses like other structured
keys.

## Template expansion

- `$ARGUMENTS` / `${ARGUMENTS}` — everything after `/name`, raw.
- `$1`…`$9` / `${1}`… — positional arguments; quotes group
  (`/review "src/a b.rs"` makes `$1` = `src/a b.rs`). A missing
  position expands to empty and warns.
- `$$` — a literal `$`.
- No placeholder + arguments given — the arguments are appended
  under an `Arguments:` heading, never silently lost.
- `@file` mentions in the expanded prompt attach project files
  exactly like typed mentions (see the example above: `@$1`).

## Semantics & safety

- The stored transcript keeps the invocation **exactly as
  typed** (`/review src/main.rs`); the expanded prompt is
  per-turn context, re-read from disk on edit/regenerate — the
  same contract as `@file` mentions. One inherited caveat: if a
  turn compacts context, the persisted transcript can contain
  the expanded prompt in place of the invocation (same as
  mention expansions).
- An unknown `/name` is an error before anything is stored or
  truncated, listing what is available. `//text` escapes the
  slash and sends `/text` literally (for messages that really
  start with a slash).
- **Shell-injection syntax (`` !`cmd` ``) is not executed.**
  Some tools run it; here it stays in the prompt as literal text
  and is reported as a warning.
- A command file is a prompt, and a prompt can ask the agent to
  do things. Tool calls still go through the permission gate,
  and `mode: plan` makes a command read-only — but only use
  command files (especially from a cloned repo's `.boc/`) from
  sources you trust, and read what you approve.
