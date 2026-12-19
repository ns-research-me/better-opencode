# Custom tools (code-defined, trust-gated)

A custom tool is a function the model can call beside the
built-ins (`read`, `bash`, …), defined by you. OpenCode
defines them as TypeScript/JavaScript files in
`.opencode/tools/` (project) or `~/.config/opencode/tools/`
(global), using a `tool()` helper with Zod argument schemas;
the filename is the tool name.

**This app does not execute TypeScript/JavaScript tool
definitions.** There is no JS runtime here, and checkout code
is never evaluated in-process. A `.ts`/`.js` file in a tools
directory is recognised and reported as unsupported — never
run, never silently ignored. Instead, a tool is a declarative
JSON manifest naming an executable/script argv in any
language:

```json
{
  "description": "Add two numbers",
  "command": ["python3", ".opencode/tools/add.py"],
  "args": {
    "a": { "type": "number", "description": "First number", "required": true },
    "b": { "type": "number", "required": true }
  },
  "timeout_ms": 10000
}
```

The script reads one JSON object on stdin —
`{"args": {"a": 2, "b": 3}, "context": {"tool": "add",
"directory": "<project root>", "worktree": "<git worktree root or null>",
"source": "project (opencode)",
"sessionID": "…", "messageID": "msg_…", "callID": "call_…",
"agent": "build", "abort": {"supported": true,
"mode": "host-kills-process", "timeout_ms": 30000}}}`
— and prints the result text on stdout. Exit non-zero (with
the reason on stderr) for a tool error.

## Invocation context (rounds 382 + 389)

OpenCode's `execute(args, context)` receives `directory`,
`worktree`, `sessionID`, `messageID`, `agent` and an
`abort` signal. Here the same fields ride the stdin
`context` (plus `callID`, the model's tool-call ID, and
the existing tool/source/export fields):

- `directory` — the project root the session is bound
  to.
- `worktree` — the root of the git worktree containing
  `directory` (round 389): equal to `directory` at a
  checkout root, an ancestor when the session is bound
  to a subdirectory of a checkout, and the linked
  checkout itself — never the main checkout — for a
  linked worktree or submodule. `null` when `directory`
  is not in a worktree this app can honestly name (no
  `.git` marker, a bare repo, a directory inside a
  `.git` directory, or a malformed marker). Derivation
  is a pure filesystem walk for the nearest valid
  `.git` marker (a directory containing `HEAD`, or a
  bounded `gitdir:` file whose target contains `HEAD`):
  git is never spawned, so no repo config, hook, filter
  or fsmonitor runs to answer a context question, and
  `GIT_DIR`/`GIT_WORK_TREE` are not consulted. A
  malformed marker stops the walk at `null` rather than
  claiming a parent repo. Naming the containing
  checkout grants no access — the tool already receives
  `directory` and runs only after the opt-in and gate.

- `sessionID` — the stored session this turn belongs to.
  An ephemeral `boc chat --no-save` turn reports `null`:
  its throwaway row is not a session a script could
  continue, so it is never named. Desktop, TUI,
  serve/attach and ACP turns report their real session
  (the latter three ride the same `boc chat` child).
- `messageID` — the assistant message that issued the
  call. The agent loop assigns it (`msg_<uuid>`) before
  any tool runs; it is carried on that message in the
  returned transcript and persisted with the session, so
  a script's log line can be correlated with the stored
  message afterwards. Older messages and user/system/tool
  rows may have no ID; a malformed provider-supplied ID
  is replaced, never trusted.
- `callID` — the model's tool-call ID for this call.
- `agent` — the primary agent: a selected custom agent's
  name, else `build`/`plan`.
- `abort` — a subprocess cannot receive an `AbortSignal`,
  so the mechanism is stated instead of faked:
  `{"supported": bool, "mode": "host-kills-process" |
  "none", "timeout_ms": n}`. `supported` means the
  turn's stop switch is wired into the runner: on
  cancel the host kills the tool process (the runner
  kills and reaps it when it observes the switch
  first; the loop dropping the call kills it via
  `kill_on_drop`), and a call cancelled before it
  starts spawns nothing. There is no
  cooperative-cleanup signal; a script that must not
  leave partial work should write atomically. One
  honest edge: TUI/serve/attach/ACP cancel by killing
  the `boc chat` child process, so a tool process
  already running under it can outlive that kill —
  the same grandchild limit as the timeout below.

Keys are always present; a value is `null` when it is
honestly unknown (a direct call has no message/call ID)
or malformed — identifiers are validated to a bounded
printable shape before they reach a subprocess, and a
junk value is dropped, never echoed. Safe values also
ride the environment as `BOC_CUSTOM_TOOL_WORKTREE`,
`BOC_CUSTOM_TOOL_SESSION_ID`,
`BOC_CUSTOM_TOOL_MESSAGE_ID`, `BOC_CUSTOM_TOOL_CALL_ID`
and `BOC_CUSTOM_TOOL_AGENT` (absent when null), beside
`BOC_CUSTOM_TOOL` and `BOC_CUSTOM_TOOL_EXPORT`.
Identifiers only: no prompt text or secrets are added,
and trust is unchanged — project code still needs the
explicit opt-in and a permission-gate decision before
it sees any of this. Message IDs are stripped from
share links/bundles and sanitized exports, and are
never sent to the provider. `boc tools show` (text and
`--json`) and desktop Settings → Project context name
the context without executing anything.

## Multi-tool files (round 381)

OpenCode lets one file export several tools, named
`<filename>_<export>`. The manifest equivalent is a file
whose **only** top-level key is `tools`, mapping export
names to ordinary single-tool definitions:

```json
{
  "tools": {
    "add":      { "description": "Add two numbers",
                  "command": ["python3", ".opencode/tools/math.py"],
                  "args": { "a": { "type": "number", "required": true },
                            "b": { "type": "number", "required": true } } },
    "multiply": { "description": "Multiply two numbers",
                  "command": ["python3", ".opencode/tools/math.py"],
                  "args": { "a": { "type": "number", "required": true },
                            "b": { "type": "number", "required": true } } }
  }
}
```

`math.json` above defines `math_add` and `math_multiply`.
Each export carries its own description, argv, schema,
`timeout_ms`, `max_output_bytes`, `env` and `cwd`, and is
gated, disabled, policy-denied or `tools:`-disabled by its
full composed name. The stdin context gains `"export":
"add"` (and the environment gains `BOC_CUSTOM_TOOL_EXPORT`)
so one script can dispatch; single-tool payloads carry
no `export` key. `boc tools show math_multiply` names the export,
and the JSON listing carries an `export` field (`null` for
single-tool files).

Strictness is all-or-nothing per file: `tools` beside any
single-tool key, an empty map, more than 16 exports, an
export name that is not lowercase letters/digits/`_`/`-`
starting with a letter (camelCase refuses — it is never
silently renamed), a composed name over 64 chars or
colliding with a built-in/`mcp__`, or one invalid entry
refuses the whole file and registers none of it. The
combined cap of 64 custom tools applies per tool, and a
trusted definition colliding with one composed name blocks
only that export — its siblings still load.

## Where definitions live

First definition of a name wins, trusted sources first, so a
checkout cannot shadow your own tool:

| Priority | Location | Trust |
| --- | --- | --- |
| 1 | `<app config dir>/tools/<name>.json` | user, trusted |
| 2 | `~/.config/opencode/tools/`, then `tool/` | global, trusted |
| 3 | `<project>/.boc/tools/<name>.json` | project, **opt-in** |
| 4 | `<project>/.opencode/tools/`, then `tool/` | project, **opt-in** |

The filename is the tool name (lowercase letters, digits,
`_`/`-`, starting with a letter), or the prefix for a
multi-tool file's `<file>_<export>` names. A name colliding
with a built-in (`bash`, `read`, …) or the `mcp__`
namespace is refused — unlike OpenCode, a custom tool never
replaces a built-in here.

## Trust: project tools are off until you opt in

A project manifest names code from the checkout, so project
tools are **disabled by default** and listed with the reason
(`boc tools list`, Settings → Project context). Enable them
only after reading the manifest and script:

- Settings → Project context → "Enable project custom tools"
  (persisted as `enable_project_tools` in `config.json`), or
- `boc config set enable_project_tools true`, or
- `boc chat --enable-project-tools` (one turn), or
- `BOC_ENABLE_PROJECT_TOOLS=1` (overrides the config value).

`boc chat --no-custom-tools` registers none at all, trusted
ones included. User/global tools are always registered —
you wrote them outside any checkout — but every call still
goes through the permission gate: the default for a custom
tool is **ask**, persisted allow/deny rules apply by name,
agent/config `permission` overlays and `policies` hard-denies
apply, config/agent `tools: { "<name>": false }` removes the
tool from the turn, and Plan mode never offers custom tools
(arbitrary code cannot claim to be read-only). Subagent
children do not inherit custom tools.

## Manifest reference

Unknown keys refuse the whole manifest. Fields:

- `description` (required): what the model sees, ≤1000 chars.
- `command` (required): argv array, 1–16 strings. Never a
  shell string, never templated (`{{…}}`/`${…}` refuse).
  Model arguments are **never** interpolated into argv; they
  arrive as JSON on stdin, so an argument value cannot become
  a flag or a shell word. A relative `command[0]` must resolve
  inside the project root (project tools) or the config/global
  dir (trusted tools), symlinks refused; an absolute program
  path is trusted-only; a bare name (`python3`, `node`) is
  looked up on `PATH`.
- `args`: map of argument schemas — `type`
  (`string|number|integer|boolean|array|object`),
  `description`, `required`, `default`, `enum`,
  `minimum`/`maximum`, `min_length`/`max_length`, `pattern`
  (regex), `items` (array element schema), `properties`
  (object fields; additional properties refused). Arguments
  are validated before anything spawns; unknown, missing or
  mistyped arguments refuse by name, values never echoed.
- `timeout_ms`: 100–120000, default 30000. On timeout the
  process is killed and the call errors.
- `max_output_bytes`: 1024–262144, default 32768. Oversize
  stdout stops the process and errors — it is not truncated
  into a result the model mistakes for the whole answer. The
  registry's `tool_output` limits still apply on top.
- `env`: environment variable **names** to inherit (≤16).
  The environment is otherwise scrubbed to a minimal base
  (`PATH` and platform temp/system names) — no secret is
  inherited by default, and there is no `HOME`. A project
  tool may not declare a secret-shaped name
  (`*KEY*`/`*TOKEN*`/`*SECRET*`/`*PASSWORD*`/`*CREDENTIAL*`/`*AUTH*`);
  a user/global tool may, with a warning in listings (names
  only, values never shown).
- `cwd`: optional relative directory inside the project root
  (canonical check). Default is the project root.

Results are strict: exit 0 + UTF-8 stdout is the result
(stderr rides along labelled and capped when present);
non-zero exit, timeout, oversize or non-UTF-8 output is a
tool error carrying the capped stderr.

## Inspecting without executing

```sh
boc tools list [--json] [--enable-project-tools]
boc tools show <name> [--json]
boc tools check [name] [--json]   # validates, spawns nothing, exit 1 on a problem
```

`check` validates the manifest and schema (at load), program
resolution and cwd confinement. It never runs the tool.

## Honest limits

- No TypeScript/JavaScript definitions and no npm
  dependencies. Invocation context (rounds 382/389) is
  directory/worktree plus identifiers and host-kill
  abort — there is no `AbortSignal` a script can poll
  and no cooperative cleanup. `worktree` derivation is
  filesystem-marker only (above): a worktree named
  only through `GIT_DIR`/`GIT_WORK_TREE` or repo
  config reports `null`, not a guess.
- The sandbox is process-level (cwd confinement, scrubbed
  env, caps, permission gate), not an OS sandbox: enabled
  code runs with your user's rights and can read/write
  outside the project if it chooses. That is why project
  tools are opt-in and every call asks by default.
- A tool that daemonises grandchildren can outlive its
  timeout; the direct child is killed.
- Custom tools do not run in Plan mode or subagent children.
