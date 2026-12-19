/* Round 289 live merged `worktree.directory`
 * config (OpenCode parity rows 5/6/43 improve):
 * trusted/user layers merge (later wins),
 * project config cannot choose where a checkout
 * is written, relative paths resolve against the
 * repo's main checkout and ~/ against home, and
 * CLI + desktop creation use the configured
 * parent. Core behaviour is Rust-tested; here
 * wiring + DEMO honesty are pinned (Tauri shell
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
const merged = read("crates/core/src/merged_config.rs");
const worktrees = read("crates/core/src/worktrees.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: settings, validation, resolution, create-in", () => {
  for (const needle of [
    "WorktreeSettings",
    "fn validate_worktree_directory",
    "fn resolve_worktree_directory",
    "fn create_worktree_in",
    "worktree_directory_validation_and_resolution",
    "create_worktree_in_configured_parent",
  ]) {
    assert.ok(worktrees.includes(needle), needle);
  }
});

test("core: trusted merge, project ignored", () => {
  for (const needle of [
    "parse_worktree_value",
    "worktree_directory_merges_trusted_and_project_is_ignored",
    "worktree in project config is ignored",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config key known, get/inspect/import, doctor", () => {
  for (const needle of [
    "worktree_display_value",
    "worktree_known_get_inspect_import_and_set_refuses",
    '"worktree"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("worktree.directory"));
});

test("CLI + shell: creation uses configured parent", () => {
  assert.ok(cli.includes("configured_worktree_parent"));
  assert.ok(cli.includes("create_worktree_in"));
  assert.ok(cli.includes("worktree.directory ~/trees (from user)"));
  assert.ok(shell.includes("create_worktree_in"));
  assert.ok(shell.includes("merged.worktree.resolved_parent"));
});

test("UI: DEMO directory, merged row text, scene checks", () => {
  for (const needle of [
    "mergedWorktreeText",
    "project config cannot set worktree.directory",
    'worktree: { directory: "~/trees", source: "user" }',
    "new worktrees are created under it",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("worktree directory stated"));
  assert.ok(checks.includes("project worktree limit stated"));
});
