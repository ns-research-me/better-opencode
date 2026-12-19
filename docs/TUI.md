# Terminal UI (`boc tui`) — rounds 372 + 378 + 380 + 391 + 392

`boc tui` is the full terminal interface (OpenCode parity row 36):
sessions sidebar, streaming transcript, composer, model/agent/mode
indicators and a status bar, in the approved near-black theme with
this app's own name and layout. It needs a real terminal — a piped
stdin or stdout refuses by name and points at `boc chat` for
scripted turns, instead of spraying escape codes into a file.

```
boc tui [--session <id>] [--model <provider/model>] [--agent <name>] [--plan]
```

`--session` takes an id or unique prefix. Without it, the latest
session bound to the current folder opens; with none, a new session
is created on first send (titled from the prompt). `--model` must
name a known provider/model (`boc models`); without it the merged
config default model is selected, and with no default the composer
refuses to send until you pick one with Ctrl+O — it never guesses a
provider. `--agent` must name a known primary agent (`boc agents`);
the default selection is `default`, which passes no `--agent` so a
configured `default_agent` governs exactly like `boc chat`.

## How a turn runs

A turn is not reimplemented in the TUI. Submitting spawns this same
binary as `boc chat --json --session <id> …` with
`BOC_TUI_BRIDGE=1`, so providers, merged config, custom agents,
permissions, MCP servers, custom tools, compaction, slash-command
expansion and the Experiential Labs preset guards are exactly the
one-shot CLI's. Streamed JSONL events render live (text, tool
calls/results, usage); when the turn ends the stored transcript is
reloaded, so what you see is what the shared sessions database
holds. The bridge only changes how a human is reached: the
`question` tool is registered (the child's stdin is a pipe), and
permission/question prompts arrive as `permission_request` /
`question_request` JSONL lines, rendered as overlays and answered
with one line each on the child's stdin — the same `y`/`a`/`n` and
option-number-or-custom answers the CLI prompt parses. `--yes`
never answers a question, in the TUI either.

Sessions are read and created through core's session store — the
same database the desktop shell and CLI share. Archived and
subagent-child sessions stay out of the sidebar list.

## Keys

| Key | Action |
| --- | --- |
| Enter | send prompt (queues it while a turn runs; picks an open `@` menu row) |
| Alt+Enter | newline in the composer |
| `@` | file/agent autocomplete (↑/↓ choose, Enter/Tab insert, Esc closes) |
| Tab | toggle Build / Plan (Plan is read-only) |
| Shift+Tab | cycle agent |
| Ctrl+O | model picker (type to filter) |
| Ctrl+G | agent picker |
| Ctrl+L | sessions list focus (↑/↓, Enter opens, `n` new) |
| Ctrl+N | new session |
| Ctrl+D | diff view (git status + diff, read-only; `r` refreshes) |
| Ctrl+F | attach picker (type to filter, Enter toggles, Esc closes) |
| Ctrl+R | MCP resource picker (explicit listing; Enter inserts `@server:uri`, Esc closes) |
| F1 | help |
| PgUp / PgDn, mouse wheel | scroll transcript |
| ↑ / ↓ | prompt history (choose in an open `@` menu) |
| Esc | close `@` menu, else stop the running turn / close overlay |
| Ctrl+C | clear composer, else quit (stops a running turn first) |
| Ctrl+Q | quit |
| Ctrl+A/E/U/K/W | line start/end, kill to start/end, delete word |

Slash commands: `/help /new /model /agent /diff /status /sessions
/plan /build /queue /attach /resources /quit`. Any other `/command` is sent to the turn
untouched, where custom commands (`.opencode/commands`) expand
exactly as in `boc chat`. Permission prompts: `y` once, `a` always,
`n`/Esc deny. Questions: type an option number (commas for several)
or your own answer, Enter sends, Esc dismisses.

## Prompt queue (round 378)

Enter while a turn runs queues the prompt instead of refusing it
(the composer placeholder says so, and the header/status bar count
the queue). The queue is capped at 10 — a full queue refuses with
your text kept in the composer — and is in-memory only: quitting
drops it, like prompt history. Each entry binds the session, mode,
agent and model captured at queue time, so toggling Tab or moving
the pickers while a turn runs affects only prompts queued after
the change; a prompt queued in Plan (read-only) can never drain in
Build. Plain prompts and custom `/commands` queue verbatim
(expanded by the turn when they drain, exactly as in `boc chat`);
built-in slash actions still act immediately.

A clean finish drains the queue FIFO, one turn at a time through
the same `boc chat --json` child, and the queued user entry lands
in the transcript only when its turn starts. A stopped (Esc) or
failed turn **holds** the queue — the next prompt does not
auto-run after you said stop or into the same failure — and a head
entry queued for another session holds instead of landing in the
wrong transcript. `/queue` (or `/queue status`) lists the queue
with each entry's captured mode/agent/model; `/queue send-next`
resumes a held queue explicitly (the rest then drain after clean
finishes as before), `/queue remove <n>` drops one, `/queue
edit <n>` moves one back into the composer with its captured
mode/agent/model restored, and `/queue clear` drops them all
(↑ history can still recall the texts). Queue management acts
immediately mid-turn; `send-next` mid-turn, unknown verbs and bad
indexes refuse with your text kept and the typed words not echoed.
While a permission or question overlay is open it takes the keys,
so queue after answering it. A fresh prompt typed while the queue
is held still sends immediately and leaves the held queue
unchanged.

## `@` autocomplete (round 380)

Typing `@` at a mention position — the start of the prompt or
after whitespace/opening punctuation, exactly where core's
mention parser accepts a token, never inside an email or `@@`
— opens a menu above the composer. Rows are invocable
subagents first (built-in `@task`/`@general`/`@explore`/
`@scout` with overrides applied, plus custom subagent/all
agents; disabled/hidden agents never list), then project
files, in the desktop `@` menu's order and ranking (agents:
name contains the query, prefix first, cap 4; files: path
contains the query, basename-prefix then path-prefix then
substring, shorter then lexical, cap 8). Typing filters,
↑/↓ choose (wrapping), Enter/Tab inserts the `@name`/`@path`
plus a trailing space and sends nothing — the turn expands
the mention exactly as `boc chat` does, with the same
per-mention outcomes. Picking mid-token replaces the whole
token. A file whose path needs it inserts in the quoted form
(`@"docs/my notes.md"`; also when a file shares an agent's
name, so it attaches the file instead of invoking the agent).
Esc closes the menu only — it does not stop a running turn,
clear the text, or answer a permission/question prompt (the
menu closes when either overlay arrives); the dismissed
token stays closed until it is edited. Enter with no matching
row sends the prompt as typed (a hand-typed `@path` still
expands, or reports missing, in the turn), and Tab with no
row does nothing rather than flipping Build/Plan mid-token.
The menu works mid-turn for queueing, like typing the next
prompt. History recall and `/queue edit` restore with the
menu dismissed, so Enter sends/re-queues instead of picking.

The file list is core's `list_project_files_with_watcher`
for the launch folder — the folder turns run in, so mentions
expand against the same root — sorted, gitignore-,
`watcher.ignore`- and build-directory-aware, symlinks never
listed, capped at 2,000 paths, loaded before the alternate
screen and refreshed after each turn ends or is cancelled
(files the agent created join the menu). Paths that cannot
be written as a mention token (control characters, a quote)
or are not plain project-relative paths never list. Picking
reads, runs and sends nothing by itself. MCP resources are
deliberately not in the `@` menu (round 392 below) — listing
them means connecting to every enabled server, which must
never happen on startup or on typing `@`.

## Attach picker (round 391)

Ctrl+F or bare `/attach` opens a filterable picker over the
same launch-folder project-file snapshot as the `@` menu
(same ranking; an `image?` label is an extension hint only —
the turn decides text vs image by content). Enter toggles
the selected file into the pending attachments and stays
open for more; Esc closes with a summary. At most 16 files
stage (the `chat --file` cap; the 17th refuses by name).
`/attach status` (or `report`) lists the staged set,
`/attach remove <n>` drops one, `/attach clear` drops them
all; unknown verbs and bad indexes refuse with your text
kept and the typed words not echoed. Picking reads, runs
and sends nothing.

Pending files send with your next prompt: they are captured
into the submitted or queued request exactly like
session/mode/agent/model (a queued prompt keeps its files
even if you stage more meanwhile; `/queue edit` merges them
back with anything staged since, deduplicated, cap overflow
named) and ride to the turn child as `--file=<path>`. Core's
attach validation is authoritative — confined to the turn
root, text under the mention caps, PNG/JPEG/GIF/WebP by
content under the configured image limits, and a file that
cannot attach (binary, oversized, vanished) refuses the
turn before anything is stored or contacted. The stored
prompt stays as typed; the transcript entry and the
header/status/queue overlays name what is attached. It acts
immediately mid-turn, because queue entries capture
attachments — staging then binds to the next queued prompt,
never the running turn.

Two guards keep a picked path honest: switching sessions
drops staged files (named in the status — they belonged to
the previous draft), and the picker refuses when the open
session is bound to a different folder than the launch
folder the snapshot lists, so a launch-relative path can
never attach a same-named file from the session's folder.
Open the TUI in that folder, or type an `@path` mention.
There are no typed/outside paths and no clipboard-image
paste in the picker.

## MCP resource picker (round 392)

Ctrl+R or bare `/resources` is the explicit ask that lists
MCP resources. Only then does the TUI spawn
`boc mcp resources --json --timeout 15` (off the event loop;
the picker shows a listing state, Esc closes it while the
listing keeps running, and the result lands in the status
and the next open). That command connects enabled,
policy-allowed installed servers in parallel — initialize
plus `resources/list` / `resources/templates/list`, then
shutdown. No resource is read, no tool is called, nothing
is sent to a model. Disabled, policy-denied and problem
servers are named as skipped and never contacted/spawned;
a named one (`boc mcp resources <id>`) refuses before any
contact. Servers that do not advertise resources are named
as such; a templates-list failure keeps the resources and
names the gap. `boc mcp resources [--json] [--timeout <secs>]
[<id>]` is the same listing for scripts (exit 1 when a
probed server fails or has a problem).

Rows are resources then templates, filterable by server,
name, URI or description (cap 500 rows across servers,
truncation named). Enter inserts `@server:uri ` into the
composer at the cursor and closes — text only, nothing
sent or read; the submitted turn fetches it exactly like a
typed mention, validated against the server's live list.
A template row inserts its `{…}` placeholder form with a
fill-in note (the turn refuses an unexpanded template).
A row whose URI cannot round-trip through the mention
parser exactly (no `://`, characters the token cannot
carry, trailing sentence punctuation) is labelled not
attachable and Enter refuses in place — it stays reachable
through the `read_resource` catalog tool in a turn.
Attachability is re-verified in the TUI against core's
parser, never trusted from the listing alone. The picker
works mid-turn: inserting binds to the composer (the next
queued prompt), never the running turn. `/resources` with
extra words refuses strict and un-echoed, composer kept.

The terminal is restored on quit, on error and on panic (raw mode
off, alternate screen left, cursor back). Resizing re-renders; the
sidebar drops below 92 columns and a terminal under 40×10 gets a
named too-small message instead of a broken frame.

## Honest limits

- One turn at a time; further prompts queue (above) and switching
  sessions waits for the running turn to finish or Esc.
- Cancelling stops the turn process and holds the queue; the
  transcript keeps whatever the turn had already persisted (the
  stored truth is reloaded).
- The diff view is read-only — per-hunk accept/reject stays in the
  desktop diff pane and `boc diff apply`.
- No MCP resources in the `@` menu by design (listing
  would connect/spawn enabled servers on typing; the
  explicit Ctrl+R picker above is the listing path, and
  typed `@server:uri` mentions still expand in the turn),
  no fuzzy command
  palette; pickers are filterable lists. The `@`/attach file
  snapshot refreshes at startup and after each turn, not on
  external file changes while idle.
- Mouse support is wheel-scroll only. Text width is char-count
  based, so wide glyphs can overhang a column.
- Terminal handling is crossterm 0.29 (raw mode, alternate screen,
  key/resize/mouse/paste events; Unix + Windows). The state
  machine and frame renderer are ours and headless-tested; there
  is no ratatui. Windows behaviour is CI-prepared, not yet proven
  on a Windows machine.
