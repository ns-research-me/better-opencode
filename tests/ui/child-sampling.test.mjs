/* Round 277 named agent sampling applied to its
 * subagent child (OpenCode parity rows 2/3/9):
 * temperature/top_p/variant/allowlisted options
 * govern the child's calls, an explicit turn flag
 * wins field-by-field, a project agent tightens
 * only on spend/behaviour fields, and Experiential
 * Labs strips parallel_tool_calls and refuses
 * minimal/medium agent levels by name. Core
 * plan/execution is Rust-tested; here the DEMO
 * card line runs for real and the CLI/shell
 * wiring is pinned as contract (Tauri shell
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/subagent.rs");
const agent = read("crates/core/src/agent.rs");
const checks = read("scripts/check-ui.mjs");

test("DEMO tasks card names applied child sampling, labelled", () => {
  assert.match(app, /child sampling: agent sampling applied: temperature, reasoning_effort \(variant\) \(DEMO\)/);
  assert.match(checks, /child sampling applied stated/);
});

test("core plan: precedence, project tighten-only, Experiential guard", () => {
  assert.match(core, /pub fn plan_child_sampling/);
  assert.match(core, /explicit turn choice/);
  assert.match(core, /project agent tighten-only/);
  assert.match(core, /turn_sampling_refused/);
  assert.match(core, /never sent to Experiential Labs/);
  assert.match(core, /with_turn_sampling/);
  assert.match(core, /\[child sampling:/);
  assert.doesNotMatch(core, /temperature\/top_p\/variant\/options are not applied to the child \(turn sampling rides along\)/);
});

test("provider resampling preserves endpoint/model/key, strips Experiential", () => {
  assert.match(agent, /fn with_sampling_params/);
  assert.match(agent, /self\.clone\(\)\.with_sampling\(sampling\)/);
  assert.match(core, /cannot be resampled/);
});

test("CLI wiring: plan, dry-run fields, warnings, turn sampling", () => {
  assert.match(cli, /plan_child_sampling(_with_variant)?\(/);
  assert.match(cli, /"sampling_applied": sampling_plan\.applied/);
  assert.match(cli, /"sampling_note": sampling_plan\.note\(true\)/);
  assert.match(cli, /child sampling: \{note\}/);
  assert.match(cli, /with_turn_sampling\(sampling\.clone\(\), resolved\.preset\.id\.clone\(\)\)/);
  assert.match(cli, /turn_sampling_refused/);
});

test("shell wiring mirrors CLI (picker is the explicit choice)", () => {
  assert.match(shell, /plan_child_sampling_with_variant\(\s*agent,\s*&sampling,\s*&resolved\.preset\.id/);
  assert.match(shell, /with_turn_sampling\(sampling\.clone\(\), preset\.id\.clone\(\)\)/);
  assert.match(shell, /command agent child sampling/);
  assert.match(shell, /turn_sampling_refused/);
});
