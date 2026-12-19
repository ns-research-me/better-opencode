/* Round 367 debug config/agent (OpenCode parity
 * row 44): `boc debug config [project-folder]`
 * prints the resolved (merged) configuration with
 * secrets redacted, `boc debug agent <name>` /
 * `boc debug agents` show the loaded agents through
 * the tested agents surfaces, `--tool/--params`
 * manual execution refuses by name, and the other
 * documented debug forms refuse with their real
 * route. CLI behaviour is Rust-tested; here the
 * contract is pinned. No desktop/DEMO surface:
 * terminal command.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const completions = read("crates/core/src/completions.rs");

test("CLI: debug config/agent/agents parser and refusals", () => {
  for (const needle of [
    "enum DebugArgs",
    "fn parse_debug_tail(",
    "boc debug config [project-folder]",
    "boc debug agent <name>",
    "manual tool execution",
    "Nothing was executed",
    "boc debug heap-dump is not built",
    "debug_config_and_agent_forms_and_refusals",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("CLI: resolved config render is labels-only and honest", () => {
  for (const needle of [
    "fn render_debug_config(",
    "resolved configuration (boc debug config) — merged layers, secrets redacted",
    "fn debug_config_command(",
    '"merged_config": summary',
    "debug_config_render_is_redacted_and_honest",
    // Loaded-agent view reuses the agents surfaces.
    'vec!["agents".to_string(), "show".to_string()]',
    'vec!["agents".to_string(), "list".to_string()]',
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("completions spec carries debug config/agent/agents", () => {
  for (const needle of [
    '"config",\n                "Print the resolved (merged) configuration, secrets redacted"',
    '"agent",\n                "Show one loaded agent configuration"',
    '"agents",\n                "List every loaded agent"',
  ]) {
    assert.ok(completions.includes(needle), needle);
  }
});
