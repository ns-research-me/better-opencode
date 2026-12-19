/* Round 239 live merged `update`/`autoupdate`
 * config (OpenCode parity rows 5/6/34 improve):
 * disable/notify/auto (default notify) merge
 * from trusted layers + user config, project
 * values are ignored (OpenCode ignores
 * project-level update too); disable makes no
 * check and no network, auto checks + notifies
 * only (no installer/signing channel). Core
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
const update = read("crates/core/src/update.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: mode parse, disabled no-network, auto notify-only", () => {
  for (const needle of [
    "UpdateSettings",
    "parse_update_values",
    "check_for_updates_with_settings",
    "UpdateStatus::Disabled",
    "update_mode_parse_current_wins_legacy_and_invalid_never_echoed",
    "disabled_mode_makes_no_check_and_auto_only_notifies",
    "automatic installation is not implemented",
  ]) {
    assert.ok(update.includes(needle), needle);
  }
});

test("core: trusted merge, project ignored", () => {
  for (const needle of [
    "parse_update_layer",
    "update_mode_merges_trusted_and_project_is_ignored",
    "update in project config is ignored",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config keys known, get/inspect/set/import, doctor", () => {
  for (const needle of [
    "update_display_value",
    "update_known_get_inspect_set_import",
    '"update"',
    '"autoupdate"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("merged.update.effective_mode()"));
});

test("CLI + shell: boc update and desktop check honour mode", () => {
  assert.ok(cli.includes("check_for_updates_with_settings"));
  assert.ok(cli.includes("update disable (from user)"));
  assert.ok(shell.includes("check_for_updates_with_settings"));
  assert.ok(shell.includes("&merged.update"));
});

test("UI: DEMO auto, merged row text, disabled status, scene checks", () => {
  for (const needle of [
    "mergedUpdateText",
    "project config cannot set update",
    'update: { mode: "auto"',
    "checks + notifies only, no automatic install",
    "disabled by config",
    "no network request",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("update auto stated"));
  assert.ok(checks.includes("project update limit stated"));
});
