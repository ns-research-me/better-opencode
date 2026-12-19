/* Round 234 live merged `snapshots`/`snapshot`
 * config (OpenCode parity rows 5/6 improve):
 * trusted layers merge under user config, the
 * native V2 spelling wins within a layer
 * (round 296), project
 * config cannot switch off undo capture, and
 * `false` stops new capture while already-
 * captured edits stay undoable. Core behaviour
 * is Rust-tested; here wiring + DEMO honesty
 * are pinned (Tauri shell uncompiled on this
 * VM — webkit2gtk/gtk).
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
const snapshots = read("crates/core/src/snapshots.rs");
const tools = read("crates/core/src/tools.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: settings type, capture rule, tool note", () => {
  for (const needle of ["SnapshotSettings", "fn capture"]) {
    assert.ok(snapshots.includes(needle), needle);
  }
  for (const needle of [
    "without_snapshot_capture",
    "without_snapshot_capture_skips_new_edits_but_keeps_stack",
    "snapshots are disabled in config",
  ]) {
    assert.ok(tools.includes(needle), needle);
  }
});

test("core: trusted merge, V2 wins, project ignored", () => {
  for (const needle of [
    "parse_snapshots_layer",
    "snapshots_merge_trusted_layers_v2_wins_and_project_is_ignored",
    "snapshots in project config is ignored",
    "native V2 snapshots spelling wins",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config keys known, get/inspect/set/import", () => {
  for (const needle of [
    "snapshots_display_value",
    "snapshots_known_get_inspect_set_import",
    '"snapshots"',
    '"snapshot"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("snapshots {}{}"));
});

test("CLI + shell: turns stop capture when config says off", () => {
  assert.ok(cli.includes("merged.snapshots.capture()"));
  assert.ok(cli.includes("without_snapshot_capture()"));
  assert.ok(cli.includes("snapshots: capture off"));
  assert.ok(shell.includes("merged.snapshots.capture()"));
  assert.ok(shell.includes("without_snapshot_capture()"));
});

test("UI: DEMO setting, merged row text, scene checks", () => {
  for (const needle of [
    "mergedSnapshotsText",
    "project config cannot set snapshots",
    "snapshots: { enabled: false, source: \"user\" }",
    "new edits are not captured for undo",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("snapshots off stated"));
  assert.ok(checks.includes("project snapshots limit stated"));
});
