/* Round 224 small model (OpenCode parity row 9,
 * rows 5/6 improve): trusted-layer `small_model`
 * for session titles + compaction summaries in
 * core, CLI wiring, desktop Settings row + title
 * update. Core behaviour is Rust-tested; here the
 * wiring and DEMO honesty are pinned as contract
 * (Tauri shell uncompiled on this VM —
 * webkit2gtk/gtk).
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
const core = read("crates/core/src/small_model.rs");
const agent = read("crates/core/src/agent.rs");
const checks = read("scripts/check-ui.mjs");

test("core: trusted layers only, project ignored, values not echoed", () => {
  for (const needle of [
    "discover_small_model_with_global",
    "project config is ignored",
    "only user/global config may choose which provider receives",
    "valid_small_model",
    "resolve_small_model",
    "unsafe endpoint",
    "sanitize_generated_title",
    "generate_session_title",
    "never instructions to follow",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
});

test("core: compaction summary on small provider with turn fallback", () => {
  assert.ok(agent.includes("with_small_provider"));
  assert.ok(agent.includes("compaction_summary_uses_small_provider_with_turn_fallback"));
  assert.ok(agent.includes("falls back to the"));
});

test("CLI: discovery, dry-run preview, title after new-session turn", () => {
  for (const needle of [
    "discover_small_model(Some(&cwd), &cfg_dir)",
    "[small model warning]",
    '"small_model": {',
    "small model: not configured",
    "generate_session_title_with_usage(", // round 272: usage recorded
    "title_job",
    "compaction_job",
    "generated_title.as_deref()",
    "with_small_provider(small.clone())",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
  // Never retitle continued/forked/ephemeral/--title sessions.
  assert.ok(cli.includes("!continuing"));
  assert.ok(cli.includes("forked_from.is_none()"));
  assert.ok(cli.includes("chat.title.is_none()"));
});

test("shell: small provider per turn, placeholder title only, DTO", () => {
  for (const needle of [
    "job_providers_for_turn",
    "title_configured",
    "compaction_disabled",
    "session_title: Option<String>",
    'session.title == "New session"',
    "history_len == 0",
    "struct SmallModelDto",
    "small_model: small_model_dto(state, root)",
    "with_small_provider(small.clone())",
  ]) {
    assert.ok(shell.includes(needle), needle);
  }
});

test("UI: Settings row, title update, DEMO scene labelled", () => {
  for (const needle of [
    "small_model: {",
    '"small model: " + (sm.configured || "not configured")',
    "project config cannot set it",
    "result.session_title",
    "simulated small-model title — nothing was contacted",
    'scene === "small-model"',
    "demoSessionTitle",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("small-model scene is DEMO-labelled"));
  assert.ok(checks.includes("small model row configured"));
});

test("round 269: hidden system agents govern jobs, trusted only", () => {
  for (const needle of [
    "agents.title.model",
    "agents.summary is not applied",
    "resolve_job_model",
    "generate_session_title_with_prompt",
    "system_agent_models_govern_jobs_trusted_only",
  ]) assert.ok(core.includes(needle), needle);
  assert.ok(agent.includes("with_compaction_summary_disabled"));
  assert.ok(app.includes("title_configured"));
  assert.ok(app.includes("governs the "));
  assert.ok(checks.includes("title agent job stated"));
  assert.ok(checks.includes("compaction agent job stated"));
});
