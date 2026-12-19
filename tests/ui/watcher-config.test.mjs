/* Round 238 live merged `watcher.ignore` config
 * (OpenCode parity rows 5/6/27 improve): entries
 * union across global, OPENCODE_CONFIG, user and
 * project layers (ignoring more is tighten-only;
 * negation refuses), pruning the search walk and
 * the @ file list; explicit reads/mentions still
 * work and there is no file watcher here. Core
 * behaviour is Rust-tested; here wiring + DEMO
 * honesty are pinned (Tauri shell uncompiled on
 * this VM — webkit2gtk/gtk).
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
const tools = read("crates/core/src/tools.rs");
const mentions = read("crates/core/src/mentions.rs");
const subagent = read("crates/core/src/subagent.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: settings, parse, matching, search prune", () => {
  for (const needle of [
    "WatcherSettings",
    "fn parse_watcher_value",
    "fn validate_watcher_pattern",
    "watcher_parse_and_matching_rules",
    "search_prunes_watcher_ignore_even_without_gitignore",
    "with_watcher",
  ]) {
    assert.ok(tools.includes(needle), needle);
  }
  assert.ok(mentions.includes("list_project_files_with_watcher"));
  assert.ok(subagent.includes("with_watcher(ctx.watcher.clone())"));
});

test("core: layer union incl. project", () => {
  for (const needle of [
    "parse_watcher_layer",
    "watcher_ignore_unions_layers_including_project",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config key known, get/inspect/import, doctor", () => {
  for (const needle of [
    "watcher_display_value",
    "watcher_known_get_inspect_import_and_complex_refusal",
    '"watcher"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("watcher.ignore"));
});

test("CLI + shell: turns and @ list use merged watcher", () => {
  assert.ok(cli.includes("with_watcher(merged.watcher.clone())"));
  assert.ok(cli.includes("watcher.ignore [dist/** (from user)"));
  assert.ok(shell.includes("with_watcher(merged.watcher.clone())"));
  assert.ok(shell.includes("list_project_files_with_watcher"));
});

test("UI: DEMO watcher, merged row text, scene checks", () => {
  for (const needle of [
    "mergedWatcherText",
    "project config may add watcher patterns",
    'pattern: "dist/**", source: "user"',
    "prunes search and the @ file list",
    "explicit reads still work, no file watcher",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("watcher dist stated"));
  assert.ok(checks.includes("project watcher limit stated"));
});
