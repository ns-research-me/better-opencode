/* Round 266 nested skill grouping directories
 * (OpenCode parity rows 5/6/20 improve):
 * `teams/release/SKILL.md` loads as `release`,
 * search stops six directories below the source
 * root, hidden directories and `node_modules`
 * are skipped, a directory containing `SKILL.md`
 * is not searched for more skills, and flat `.md`
 * files load only at the source root. Core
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
const cli = read("crates/cli/src/main.rs");
const skills = read("crates/core/src/skills.rs");
const checks = read("scripts/check-ui.mjs");

test("core: grouping walk with depth, hidden and node_modules rules", () => {
  for (const needle of [
    "MAX_SKILL_DEPTH: usize = 6",
    "MAX_SKILL_DIRS_SCANNED",
    "load_skills_dir_at",
    'file_name == "node_modules"',
    "nested_grouping_directories_load_like_opencode",
    "nested_depth_stops_at_six_directories",
  ]) {
    assert.ok(skills.includes(needle), needle);
  }
});

test("core: configured/plugin sources and symlink/scan guards", () => {
  for (const needle of [
    "nested_skills_in_configured_and_plugin_sources",
    "symlinked_nested_grouping_directory_is_skipped_with_error",
    "nested_scan_cap_is_named_not_silent",
    "symlinked skill files/directories are not loaded",
  ]) {
    assert.ok(skills.includes(needle), needle);
  }
});

test("CLI: help and empty hint name nested grouping directories", () => {
  assert.ok(cli.includes("nested grouping dirs like teams/<name>/SKILL.md"));
  assert.ok(cli.includes(".boc/skills/teams/<name>/SKILL.md"));
});

test("UI: DEMO configured skill sits in a grouping directory", () => {
  assert.ok(
    app.includes("~/shared/opencode-skills/teams/team-review/SKILL.md (DEMO)"),
  );
  assert.ok(checks.includes("nested grouping skill path stated"));
  assert.ok(
    checks.includes("opencode-skills/teams/team-review/SKILL.md"),
  );
});
