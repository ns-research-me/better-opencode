/* Round 233 live merged `compaction` config
 * (OpenCode parity rows 5/6/25 improve):
 * auto/prune/reserved merge field-for-field from
 * trusted layers; round 263 adds keep.tokens
 * (preserve_recent_tokens alias) and buffer
 * (percent/token, unit-merged with reserved),
 * round 264 the v1 tail_turns cap, from
 * trusted layers under user config, env kill
 * switches win, project compaction is ignored
 * with a warning, prune replaces old tool
 * outputs before any summary call. Core
 * behaviour is Rust-tested; here the wiring and
 * DEMO honesty are pinned as contract (Tauri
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
const compaction = read("crates/core/src/compaction.rs");
const agent = read("crates/core/src/agent.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: settings resolve auto/prune/reserved, prune placeholders", () => {
  for (const needle of [
    "CompactionSettings",
    "settings_resolve_auto_prune_and_reserved",
    "settings_resolve_keep_tokens_and_buffer",
    "keep_tokens_tail_by_estimate_not_count",
    "tail_turns_caps_kept_user_turns",
    "buffer_parse_percent_tokens_and_refusals",
    "prune_old_tool_outputs",
    "prune_replaces_old_tool_outputs_only_until_it_fits",
    "PRUNED_TOOL_OUTPUT_PREFIX",
  ]) {
    assert.ok(compaction.includes(needle), needle);
  }
  assert.ok(agent.includes("prune_only_compaction_makes_no_summary_call"));
  assert.ok(agent.includes("pruned_count"));
});

test("core: trusted merge, project ignored, env switches win", () => {
  for (const needle of [
    "parse_compaction_layer",
    "compaction_merges_trusted_layers_and_project_is_ignored",
    "compaction in project config is ignored",
    "OPENCODE_DISABLE_AUTOCOMPACT",
    "OPENCODE_DISABLE_PRUNE",
    "compaction.tail_turns",
    "compaction_keep_buffer_merge_alias_and_unit_rules",
    "keep.tokens wins",
    "buffer wins",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config key known, get/inspect redact, import carries raw", () => {
  for (const needle of [
    "compaction_display_value",
    "compaction_known_get_inspect_import_and_refuses_wholesale_edit",
    '"compaction"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("compaction auto"));
});

test("CLI + shell: turns resolve merged compaction, prune event honest", () => {
  assert.ok(cli.includes("merged.compaction.resolve("));
  assert.ok(cli.includes("without_compaction()"));
  assert.ok(cli.includes("old tool output(s)"));
  assert.ok(shell.includes("merged.compaction.resolve("));
  assert.ok(shell.includes("without_compaction()"));
  assert.ok(shell.includes("pruned_count"));
});

test("UI: DEMO settings, merged row text, divider, scene checks", () => {
  for (const needle of [
    "mergedCompactionText",
    "project config cannot set compaction",
    "buffer: \"12.5%\"",
    "keep_tokens: 15000",
    "tail_turns: 3",
    "old tool output",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("compaction auto stated"));
  assert.ok(checks.includes("project compaction limit stated"));
  assert.ok(checks.includes("compaction buffer stated"));
  assert.ok(checks.includes("compaction keep tokens stated"));
  assert.ok(checks.includes("compaction tail turns stated"));
});
