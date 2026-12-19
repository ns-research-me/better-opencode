# Project instructions, memory, skills & hooks

Four ways a project (or you) can shape how the agent works,
re-read from disk on every turn — edit a file and the next turn
picks it up, no restart. Settings → **Project instructions,
memory, skills & hooks** lists exactly what loaded, what was
skipped and why, and what is disabled. The CLI equivalents are
`boc instructions`, `boc memory`, `boc skills`, `boc hooks`
(each also speaks `--json` for scripting — list JSON is an
index without bodies, load errors travel in the payload, and
unknown subcommands/flags are refused by name instead of
silently listing; `boc commands [list] [--json]` /
`expand [--json] </name args...>` likewise)
(and `boc chat --no-instructions|--no-memory|--no-skills|--no-hooks`
to opt out for one turn). Subagents share the same
instructions, memory, skills and tool hooks as the parent turn.

Trust model, up front: instruction files, memory files and
skill bodies are *prompts from the checkout*. They cannot grant
tool permissions, override Plan mode, or approve their own
tool calls — the permission gate still decides. Hooks are
*shell code*, so they get a stricter rule (below).

## AGENTS.md instructions

Loaded into the per-turn system prompt (never persisted into
the stored transcript), outermost first — on conflict a later,
nearer file wins, and your actual request wins over all of
them:

1. **User**: `AGENTS.md` in the app config dir (fallback
   `CLAUDE.md` there) — applies to every project.
2. **Repo ancestors**: from the outermost ancestor down to the
   project root. The walk up stops at the first directory
   containing `.git` (included). With no `.git` above, only the
   project root is checked — parent folders are never inherited
   by accident.
3. In each directory, `AGENTS.md` wins; `CLAUDE.md` loads only
   when that directory has no `AGENTS.md` (never both).

Nested `AGENTS.md` files *below* the project root are not
loaded — open that subdirectory as the project to get its file
(the ancestor walk then includes the parents). Caps: 32k chars
per file, 64k total; truncation is marked in the text the
model sees. Symlinked files are skipped and reported.

No `AGENTS.md` yet? `/init` in the composer (or
`boc init [--dry-run] [--force] [--json]`) drafts a starter
one from a local scan of manifests, lockfiles, Makefile/
justfile targets and layout — no model is contacted, no
command is run, the README is noted but never quoted, and
every suggested command names its source file. It refuses
to overwrite an existing `AGENTS.md` (or shadow a
`CLAUDE.md`) unless `--force` is given in a terminal, and
never follows a symlinked `AGENTS.md`. Edit the draft;
it is a starting point, not an analysis.

```md
# Project rules

- Run `cargo test` before saying a change is done.
- Keep the parser dependency-free.
- Never edit files under `generated/` by hand.
```

## Memory files (MEMORY.md)

Memory is *what was learned* — preferences, decisions, gotchas —
as opposed to `AGENTS.md`'s *how to work*. Plain Markdown you
can read, edit, delete, or commit, loaded into every turn's
system prompt (never persisted into the transcript), user first
then project (nearer wins on conflict):

1. **User**: `MEMORY.md` in the app config dir, then topic
   files in `<config>/memory/*.md` (alphabetical) — every project.
2. **Project**: `MEMORY.md` in the project root (hand-written /
   compat, read-only here), then `<root>/.boc/memory/*.md`
   (`MEMORY.md` first, then topics alphabetical).

Caps: 16k chars per file, 48k total, 32 files; truncation is
marked in the text the model sees, symlinked files are skipped
and reported, and the prompt tells the model memory can be
stale and must be verified against the project.

Nothing is extracted silently. A note is saved only when:

- the agent calls the **`remember`** tool — mutating, so the
  permission gate asks first (the prompt shows the note), Plan
  mode excludes it, and subagents never get it. It appends one
  dated bullet (`- [2026-12-17] …`, max 1000 chars, duplicates
  are a no-op) to `<root>/.boc/memory/MEMORY.md`, or with
  `scope: "user"` to `<config>/memory/MEMORY.md`. Writes refuse
  to traverse symlinks, so a checkout cannot redirect them.
- you add one yourself: Settings → Project context → add-note
  form, or `boc memory add [--user] [--json] <note...>` (`boc memory`,
  `boc memory show`, `boc memory search <query...>` list/print/
  search what loads; an unknown `--flag` is refused, never
  saved as note text — put `--` before a note starting with
  dashes).

The read-only **`memory_search`** tool finds lines in loaded
memory (useful when a file was truncated); Plan mode and
subagents may use it. **Never store secrets in memory** — it is
plain Markdown, and project memory may be committed; the tool
description says so, and keys belong in the OS keyring.

```md
# Memory (project)

- [2026-12-17] Parser rejects trailing commas; keep the strict check.
- [2026-12-17] Tests must run with --locked.
```

## Skills (Markdown)

A skill is an instruction pack the agent loads **on demand**.
Only its name + description go into the system prompt index;
when a task matches, the model calls the read-only
`load_skill` tool to pull in the full body. A dozen skills
cost a dozen index lines, not a dozen manuals.

Folder form (the Agent Skills format):

```
.boc/skills/review/
  SKILL.md
  references/checklist.md   <- resource, read via load_skill
```

```md
---
name: review
description: Review code for bugs and missing tests. Use when asked to review a diff or file.
---

# Review

1. Read the diff (`git_diff`) and the touched files.
2. Check `references/checklist.md` for the house rules.
3. Report findings by severity, with file:line.
```

A flat `.boc/skills/review.md` also loads (frontmatter `name`
optional there). Discovery, first definition of a name wins:

1. project `.boc/skills/`
2. project compat `.opencode/skills/`, `.claude/skills/`,
   `.agents/skills/`
3. user `<config dir>/skills/`
4. user compat `~/.claude/skills/`, `~/.agents/skills/`
5. plugin folders: `.boc/plugins/<plugin>/skills/` (project),
   `<config dir>/plugins/<plugin>/skills/` (user)

Frontmatter: `name` (lowercase/digits/single hyphens; should
match the folder), `description` (what the index shows — write
it as "what + when to use"), optional `license`,
`compatibility`, `metadata`. `allowed-tools` is parsed but
**not enforced** — the permission gate is the authority, and
the skill listing warns about it rather than pretending
otherwise. Nothing in a skill is executed by the loader; a
skill that wants a script run must ask the agent, and `bash`
still asks permission. Resource files next to `SKILL.md` are
listed when the skill loads and read with
`load_skill(name, resource)` (text only, capped, no symlinks,
no escaping the skill folder). Caps: 64 KiB per skill, 100
skills.

`load_skill` is read-only, so Plan mode and subagents can load
skills — the instructions inside still cannot make a read-only
agent mutate anything.

## Hooks

Shell commands that run at fixed points in a turn: format
after an edit, guard generated files, inject branch context.

```json
{
  "hooks": {
    "PreToolUse": [
      { "matcher": "write_file|edit_file",
        "hooks": [{ "type": "command", "command": "./scripts/guard.sh", "timeout": 10 }] }
    ],
    "PostToolUse": [
      { "matcher": "edit_file", "command": "cargo fmt" }
    ],
    "UserPromptSubmit": [{ "command": "git status --short" }],
    "Stop": [{ "command": "echo turn done" }]
  }
}
```

Two files:

- **User** `<config dir>/hooks.json` — always enabled. You
  wrote it, outside any checkout.
- **Project** `<root>/.boc/hooks.json` — **disabled by
  default**. A cloned repository must not get code execution
  just because you opened it. Enable explicitly in Settings →
  Project instructions, memory, skills & hooks (persisted as
  `enable_project_hooks` in `config.json`), or
  `BOC_ENABLE_PROJECT_HOOKS=1`, or `boc chat
  --enable-project-hooks`. Disabled project hooks are still
  listed with their commands, so you can read what would run
  before enabling anything.

Events (our names and Claude-Code aliases both parse):
`turn_start` (`UserPromptSubmit`), `pre_tool_use`
(`PreToolUse`), `post_tool_use` (`PostToolUse`,
`PostToolUseFailure`), `turn_end` (`Stop`). There is no
`SessionStart` — the loop is per-turn, so it is reported as
unsupported instead of being silently mapped to every turn.
Only `"type": "command"` hooks exist; `prompt`/`agent`/`http`
types are reported, not faked.

`matcher` (tool events only): empty/`*` = every tool, `a|b` =
either, `*` inside a name is a glob (`mcp__github__*`). It is
deliberately not a regex.

Execution contract:

- Runs via `sh -c` (`cmd /C` on Windows), cwd = project root,
  timeout default 10s, max 120s. A JSON payload arrives on
  stdin: `hook_event_name`, `event`, `tool_name`,
  `tool_input`, `tool_output`/`is_error` (post), `cwd`,
  `session_id`, `mode`, `agent` (`parent`/`subagent`),
  `prompt` (turn start). Env: `BOC_HOOK_EVENT`,
  `BOC_PROJECT_ROOT`, `CLAUDE_PROJECT_DIR`, `BOC_TOOL_NAME`.
- **Block**: exit code 2, or stdout JSON
  `{"decision":"block","reason":"…"}` /
  `{"hookSpecificOutput":{"permissionDecision":"deny",…}}` /
  `{"continue":false,"stopReason":"…"}`. A blocked
  `pre_tool_use` means the tool does not run and the reason
  goes back to the model; a blocked `turn_start` stops the
  turn before any model call. `post_tool_use`/`turn_end`
  cannot undo anything — a block there is feedback appended to
  the tool result / reported.
- **Context**: plain stdout (or JSON `additionalContext`) on
  `turn_start` joins the system prompt for that turn; on tool
  events it is appended to the tool result, labelled as hook
  output. Output is capped at 8k chars.
- Any other non-zero exit, timeout, or spawn failure is a
  non-blocking error: shown in the transcript (and CLI
  stderr), the turn continues.
- Ordering is a safety property: Plan mode refuses mutating
  calls before hooks are consulted, and the permission gate
  decides **before** `pre_tool_use` hooks run — a hook can
  block an approved call, never approve a denied or unasked
  one. Matching hooks run sequentially (user file first, then
  project), stopping at the first block. Tool hooks also fire
  for subagent tool calls, so a guard cannot be bypassed by
  delegating; turn hooks fire only for the top-level turn.

Every hook execution is shown in the transcript as a small
note (`hook post_tool_use (edit_file) · project · cargo fmt —
ok`), so shell code run on your behalf is never invisible.
