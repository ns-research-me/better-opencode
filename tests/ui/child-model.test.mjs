/* Round 276 named agent model applied to its child
 * (OpenCode parity rows 2/3/40): a user/global
 * agent's model runs the subagent child on that
 * provider/model, a project agent's never redirects
 * it, and usage records against the model that
 * actually ran. Core plan/execution is Rust-tested;
 * here the desktop card behaviour runs for real and
 * the CLI/shell wiring is pinned as contract (Tauri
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
const core = read("crates/core/src/subagent.rs");
const checks = read("scripts/check-ui.mjs");

const slice = (from, to) => app.slice(app.indexOf(from), app.indexOf(to));

test("child card names the applied model once, inherited shows nothing", () => {
  const src = slice("function onSubagentEvent", "\n// ---------------------------------------------------------------- permissions");
  const state = { subagentActivity: new Map() };
  const onSubagentEvent = new Function(
    "state", "assignSubagentCard", "refreshSubagentCards", "setActivity", "toolSummary",
    src + "\nreturn onSubagentEvent;")(
    state, () => {}, () => {}, () => {}, () => "detail");
  const call = { type: "tool_call", data: { id: "s1", name: "search", arguments: {} } };
  onSubagentEvent({ task_id: "t1", description: "look",
    provider_id: "inferway", model_id: "qwen-x", event: call });
  onSubagentEvent({ task_id: "t1", description: "look",
    provider_id: "inferway", model_id: "qwen-x",
    event: { type: "tool_result", data: { id: "s1", name: "search", is_error: false } } });
  const lines = state.subagentActivity.get("task:t1");
  assert.equal(lines.filter((l) => l.tool === "model").length, 1);
  assert.equal(lines[0].detail, "inferway/qwen-x");
  /* Inherited turn model: no provider/model fields,
   * no model line invented. */
  onSubagentEvent({ task_id: "t2", description: "look", event: call });
  assert.ok(!state.subagentActivity.get("task:t2")
    .some((l) => l.tool === "model"));
  /* DEMO tasks scene shows the applied model,
   * labelled DEMO, through the same event path. */
  assert.match(app, /provider_id: "inferway", model_id: "qwen\/qwen4-35b-a3b-uncensored"/);
  assert.match(app, /child model: inferway\/qwen\/qwen4-35b-a3b-uncensored .*agent model applied \(DEMO\)/);
  assert.match(checks, /scene=tasks/);
});

test("core plan: user/global applies, project/disabled/unsafe inherit", () => {
  assert.match(core, /pub fn plan_child_model/);
  assert.match(core, /project agent cannot redirect/);
  assert.match(core, /provider_disabled_reason/);
  assert.match(core, /endpoint_problem/);
  assert.match(core, /with_child_models/);
  assert.match(core, /provider_id: Option<String>/);
  assert.doesNotMatch(core, /model:` \/ temperature \/ top_p are not applied/);
});

test("CLI wiring: plan, key/guard fallback, dry-run, usage attribution", () => {
  assert.match(cli, /plan_child_model\(agent, &app_config\)/);
  assert.match(cli, /with_child_models\(child_models\)/);
  assert.match(cli, /no API key \\\n?\s*for provider|no API key/);
  assert.match(cli, /plan_child_sampling(_with_variant)?\(/); /* round 277 sampling plan */
  assert.match(cli, /"model_applied": child_plan\.applied\(\)/);
  assert.match(cli, /"provider_id": event\.provider_id/);
  assert.match(cli, /child_preset\.unwrap_or_else/);
  assert.doesNotMatch(cli, /its model would not be applied \(child runs on the turn model\)/);
  assert.doesNotMatch(cli, /agent mention model \{model\} not applied/);
});

test("shell wiring mirrors CLI; permission note names the model surface", () => {
  assert.match(shell, /plan_child_model\(agent, &merged\.config\)/);
  assert.match(shell, /with_child_models\(child_models\)/);
  assert.match(shell, /child_preset\.as_deref\(\)\.unwrap_or\(&preset\.id\)/);
  assert.match(shell, /named user\/global agent's configured model/);
  assert.doesNotMatch(shell, /command agent model \{model\} was not applied/);
});
