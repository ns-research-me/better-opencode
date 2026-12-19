/* Round 240 live merged `policies` config
 * (OpenCode parity rows 5/6/13 improve):
 * ordered binary statements, broader layers
 * override narrower, provider/tool/mcp/skill/
 * websearch denies hard-refuse and never
 * prompt. Core behaviour is Rust-tested; here
 * wiring + DEMO honesty are pinned (Tauri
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const merged = read("crates/core/src/merged_config.rs");
const policies = read("crates/core/src/policies.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: parse, last-match, legacy, unapplied warns", () => {
  for (const needle of [
    "PolicySettings",
    "parse_policies_root",
    "experimental.policies",
    "last_match_wins_and_allow_only_lifts",
    "tool_use_actions_patterns_and_bare_args",
    "legacy_spellings_convert_and_unapplied_warns",
    "is not applied here",
  ]) {
    assert.ok(policies.includes(needle), needle);
  }
});

test("core: reverse layer order, project cannot lift global", () => {
  for (const needle of [
    "parse_policies_layer",
    "policies_broader_layers_override_project",
    "effective_policies",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config keys known, get/inspect/import, doctor", () => {
  for (const needle of [
    "policies_display_value",
    "policies_known_get_inspect_import_and_complex_refusal",
    '"policies"',
    '"experimental"',
    "provider.use policy",
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("merged.policies.describe()"));
});

test("CLI + shell: gate, mentions, task, skills, mcp honour policies", () => {
  for (const needle of [
    "with_policies(merged.policies.clone())",
    "without_policy_denied(&merged.policies)",
    "policy_denied",
    "mcp.use policy",
  ]) {
    assert.ok(cli.includes(needle), `cli ${needle}`);
  }
  for (const needle of [
    "with_policies(merged.policies.clone())",
    "without_policies()",
    "without_policy_denied(&merged.policies)",
    "policies.mcp_denied(id)",
  ]) {
    assert.ok(shell.includes(needle), `shell ${needle}`);
  }
});

test("UI: DEMO policies, merged row text, scene checks", () => {
  for (const needle of [
    "mergedPoliciesText",
    "broader config overrides project allows",
    "deny hard-refuses, never prompts",
    "provider.use\", effect: \"deny\"",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("policies provider stated"));
  assert.ok(checks.includes("project policies limit stated"));
});
