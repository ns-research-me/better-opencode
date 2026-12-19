# Examples

Sample Markdown custom/plugin commands. These are **not** loaded
automatically — copy what you want into place:

- `commands/*.md` → `<project>/.boc/commands/` (project) or
  `<app config dir>/commands/` (user, every project)
- `plugins/git-tools/` → `<project>/.boc/plugins/git-tools/` or
  `<app config dir>/plugins/git-tools/`
  (invoked as `/git-tools:commit-msg`)

Then run `/review src/main.rs` in the composer, or check what
loaded with `boc commands` / Settings → Custom commands.
Format reference: `docs/CUSTOM-COMMANDS.md`.

Also here, same copy-into-place rule:

- `AGENTS.md` → your project root (or the app config dir for
  every project): instructions loaded into each turn's system
  prompt.
- `memory/MEMORY.md` → `<project>/.boc/memory/MEMORY.md` (or
  `<app config dir>/memory/MEMORY.md` for user memory): durable
  facts loaded every turn. The agent appends via the gated
  `remember` tool; `boc memory add` / Settings add directly.
  Never store secrets in memory.
- `skills/review/` → `<project>/.boc/skills/review/` (or
  `<app config dir>/skills/review/`): a Markdown skill the
  agent loads on demand with `load_skill` when a task matches
  its description.
- `hooks.json` → `<app config dir>/hooks.json` (user hooks,
  always on) or `<project>/.boc/hooks.json` (project hooks,
  **disabled until you enable them** in Settings — they are
  shell code from the checkout). The example `PreToolUse` hook
  reads the JSON payload on stdin; adapt the grep to your
  shell.

Reference for all of these: `docs/PROJECT-CONTEXT.md`.

- `tools/add.json` + `tools/add.py` → `<project>/.opencode/tools/`
  (project custom tool, **disabled until you enable project
  tools** — it is code from the checkout) or
  `<app config dir>/tools/` (user, trusted; adjust the script
  path in the manifest). Check with `boc tools check` (spawns
  nothing). Format reference: `docs/CUSTOM-TOOLS.md`.
