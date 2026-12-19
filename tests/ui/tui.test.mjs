/* Rounds 372 + 378 + 380 `boc tui` (OpenCode parity row 36): the full
 * terminal UI. State/render/key handling is Rust-tested
 * headlessly (crates/cli/src/tui.rs) and the PTY end-to-end
 * run is scripts/screenshot-tui.mjs; here the wiring is pinned
 * as contract: dispatch/help/completions know the command, a
 * turn reuses `boc chat --json` through the bridge (never a
 * second agent loop), and non-TTY refuses by name.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const tui = read("crates/cli/src/tui.rs");
const completions = read("crates/core/src/completions.rs");
const cargo = read("crates/cli/Cargo.toml");

test("cli contract: tui dispatched, helped, completed", () => {
  assert.match(cli, /^mod tui;$/m);
  assert.match(cli, /"chat",\n\s+"tui",\n\s+"serve",/);
  assert.match(cli, /Some\("tui"\) => \{/);
  assert.match(cli, /boc tui \[--session <id>\]/);
  assert.match(completions, /"tui",\n\s+"Full terminal UI/);
});

test("turn contract: same chat turn via the bridge, no second loop", () => {
  assert.match(tui, /"chat"\.to_string\(\),\n\s+"--json"\.to_string\(\),\n\s+"--session"\.to_string\(\)/);
  assert.match(tui, /\.env\(TUI_BRIDGE_ENV, "1"\)/);
  assert.match(cli, /fn tui_bridge\(\)/);
  assert.match(cli, /stdin_is_terminal\(\) \|\| tui_bridge\(\)/);
  /* Permission/question overlays answer on the child's stdin. */
  assert.match(tui, /"permission_request" =>/);
  assert.match(tui, /"question_request" =>/);
  assert.match(tui, /Action::Answer\("y"\.to_string\(\)\)/);
});

test("queue contract: captured, capped, held on stop (round 378)", () => {
  /* Enter mid-turn queues instead of refusing; the entry binds
   * session/mode/agent/model at queue time and drains FIFO
   * through the same chat child with the captured argv. */
  assert.match(tui, /pub const MAX_QUEUED_PROMPTS: usize = 10;/);
  assert.match(tui, /pub struct QueuedPrompt \{/);
  assert.match(tui, /session_id: self\.current_session\.clone\(\)/);
  assert.match(tui, /pub fn chat_args_for\(request: &QueuedPrompt/);
  assert.match(tui, /if request\.mode == Mode::Plan/);
  assert.match(tui, /pub fn take_next_queued/);
  assert.match(tui, /queued for another session/);
  /* A stopped/failed turn holds; only /queue send-next resumes. */
  assert.match(tui, /pub fn hold_queue/);
  assert.match(tui, /app\.hold_queue\("stopped/);
  assert.match(tui, /\/queue \[status\|clear\|remove <n>\|edit <n>\|send-next\]/);
  assert.match(tui, /queue is full/);
  assert.match(cli, /while it runs queues the next/);
});

test("mention contract: @ autocomplete inserts text only (round 380)", () => {
  /* Agents first, then the core gitignore/watcher-aware file
   * snapshot; picking inserts the @name/@path and sends
   * nothing — expansion stays the turn's job. */
  assert.match(tui, /pub const MAX_MENTION_AGENTS: usize = 4;/);
  assert.match(tui, /pub const MAX_MENTION_FILES: usize = 8;/);
  assert.match(tui, /list_project_files_with_watcher/);
  assert.match(tui, /usable_as_subagent\(\)/);
  assert.match(tui, /fn mention_token_at_cursor/);
  assert.match(tui, /fn pick_mention/);
  assert.match(tui, /@ mention — ↑\/↓ choose/);
  assert.match(cli, /@ file\/agent autocomplete/);
});

test("terminal contract: raw/alternate, restored, non-TTY refuses", () => {
  assert.match(tui, /enable_raw_mode/);
  assert.match(tui, /EnterAlternateScreen/);
  assert.match(tui, /LeaveAlternateScreen/);
  assert.match(tui, /disable_raw_mode/);
  assert.match(tui, /needs an interactive terminal/);
  assert.match(tui, /Event::Resize/);
  assert.match(cargo, /crossterm = \{ version = "0\.29"/);
});

test("resource picker contract: explicit listing only (round 392)", () => {
  /* MCP resources are not in the @ menu: listing connects/
   * spawns enabled servers, so it happens only on the
   * explicit Ctrl+R / /resources ask, via the CLI verb;
   * Enter inserts @server:uri text and sends nothing. */
  assert.match(tui, /Key::Ctrl\('r'\)/);
  assert.match(tui, /Action::LoadResources/);
  assert.match(tui, /"mcp", "resources", "--json", "--timeout", "15"/);
  assert.match(tui, /that must never happen on startup/);
  assert.match(tui, /pub const MAX_RESOURCE_ROWS: usize = 500;/);
  assert.match(tui, /fn insert_resource/);
  assert.match(cli, /McpArgs::Resources/);
  assert.match(cli, /boc mcp resources \[--json\]/);
  assert.match(cli, /skipped_disabled/);
  assert.match(cli, /skipped_policy/);
  assert.match(completions, /"resources",\n\s+"Explicitly list MCP resources/);
});
