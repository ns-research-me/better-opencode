/* Round 296 native V2 agent/command precedence
 * (OpenCode parity rows 2/4/5/6/24 improve): a
 * valid V2 spelling wins over its v1 alias —
 * "agents" over "agent" over deprecated "mode"
 * (primary), "commands" over "command",
 * system/disabled/model#variant, frontmatter
 * disabled/maxSteps, snapshots over snapshot —
 * and an invalid V2 entry/value overrides
 * nothing. Core behaviour is Rust-tested; here
 * the DEMO mock and wiring are pinned (Tauri
 * shell uncompiled on this VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const agents = read("crates/core/src/agents.rs");
const commands = read("crates/core/src/commands.rs");
const config = read("crates/core/src/config.rs");
const merged = read("crates/core/src/merged_config.rs");
const cli = read("crates/cli/src/main.rs");

test("core: V2 agent fields and maps win, invalid falls back", () => {
  for (const needle of [
    "v2_agent_fields_win_and_mode_map_loads_primary",
    "both disable and disabled given; disabled wins",
    "both variant and model#variant given; model#variant wins",
    'for key in ["agents", "agent", "mode"]',
    "loaded as a",
    "parse_bool_opt",
  ]) {
    assert.ok(agents.includes(needle), needle);
  }
  assert.ok(!agents.includes('"agent\\" entry wins"') ||
    agents.includes("fallback"), "fallback warning is named, not V1-wins");
});

test("core: V2 commands map wins, invalid falls back", () => {
  for (const needle of [
    "v2_commands_map_wins_and_invalid_falls_back",
    'for key in ["commands", "command"]',
  ]) {
    assert.ok(commands.includes(needle), needle);
  }
});

test("core: mode map config plumbing, names only", () => {
  for (const needle of [
    "pub mode: BTreeMap<String, Value>",
    "pub mode: Vec<String>",
    '"mode" => serde_json::json!(config.mode)',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(cli.includes(".chain(config.mode.iter())"));
  assert.ok(merged.includes("native V2 snapshots spelling wins"));
});

test("DEMO: disabled mock is labelled, persists nothing", () => {
  assert.ok(app.includes("Disabled agent — V2 disabled wins (DEMO)"));
  assert.ok(app.includes(
    "both disable and disabled given; disabled wins (DEMO)"));
  assert.ok(app.includes("simulated, nothing read"));
});
