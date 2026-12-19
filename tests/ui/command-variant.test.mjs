/* Round 297 command variants (OpenCode parity rows
 * 4/5 improve): V2 `model#variant` and the V1
 * separate `variant` field parse (Markdown + JSON,
 * V2 wins) and apply on the turn — explicit flag /
 * Reasoning picker > command variant > agent >
 * config, declared variants only from trusted/user
 * config, a variant tied to a command model that
 * did not apply is named not applied. Core/CLI
 * behaviour is Rust-tested; here the DEMO mock and
 * shell/UI wiring are pinned (Tauri shell
 * uncompiled on this VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const commands = read("crates/core/src/commands.rs");
const variants = read("crates/core/src/variants.rs");
const provider = read("crates/core/src/provider.rs");
const cli = read("crates/cli/src/main.rs");
const shell = read("src-tauri/src/main.rs");

test("core: command variant parses, V2 wins, junk never echoed", () => {
  for (const needle of [
    "command_variant_v2_wins_over_v1_separate",
    "both variant and model#variant given; model#variant wins",
    "pub variant: Option<String>",
    "split_model_variant(model)",
    "parse_variant_name",
  ]) {
    assert.ok(commands.includes(needle), needle);
  }
});

test("core: application precedence and source are pinned", () => {
  for (const needle of [
    "pub fn apply_command_variant",
    "command_variant_applies_over_agent_under_explicit",
    "SamplingSource::Command",
    "resolve_declared_variant_named",
  ]) {
    assert.ok(variants.includes(needle), needle);
  }
  assert.ok(provider.includes('SamplingSource::Command => "command"'));
  assert.ok(provider.includes("change the command's `model#variant`"));
});

test("CLI + shell: eligibility, report and DTO wiring", () => {
  for (const needle of [
    "command_variant_report",
    '"command_variant": command_variant_report',
    "never retargeted at a different model",
    '"variant": c.variant',
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
  for (const needle of [
    "variant_applied: bool",
    "variant: c.variant.clone()",
    "apply_command_variant(",
    "never retargeted at a different model",
  ]) {
    assert.ok(shell.includes(needle), needle);
  }
});

test("DEMO: staged variant labelled, persists nothing", () => {
  assert.ok(app.includes('model: "inferway/qwen-x", variant: "high"'));
  assert.ok(app.includes('" · variant: " + cmd.variant'));
  assert.ok(app.includes('", variant " + cc.variant + " not applied"'));
  assert.ok(app.includes("variant_applied: false"));
  assert.ok(app.includes("DEMO: expansion simulated"));
});
