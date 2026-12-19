/* Round 265 live merged `skills` entries
 * (OpenCode parity rows 5/6/20 improve): extra
 * skill directories named in config (v2 array,
 * v1 {paths, urls} object) combine from every
 * layer (global, OPENCODE_CONFIG, user, project)
 * and outrank discovered sources, later entry
 * winning; trusted/user layers may name ~/ and
 * absolute directories, project entries are
 * confined to relative paths inside the project,
 * URL catalogs are not fetched. Core behaviour
 * is Rust-tested; here the wiring and DEMO
 * honesty are pinned as contract (Tauri shell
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
const skills = read("crates/core/src/skills.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: entries combine across layers, project confined, URLs dropped", () => {
  for (const needle of [
    "parse_skills_layer",
    "skills_entries_combine_across_layers_with_project_confinement",
    "URL skills entries (HTTP catalogs) are not fetched",
    "project skills entries are confined to relative paths inside the project",
    "SkillLayerSummary",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: loader precedence, confinement, missing named", () => {
  for (const needle of [
    "discover_skills_with_configured",
    "configured_dirs_outrank_discovered_and_later_entry_wins",
    "configured_missing_and_not_a_directory_are_named",
    "configured_project_entry_cannot_escape_via_symlinked_dir",
    "SkillSource::Configured",
  ]) {
    assert.ok(skills.includes(needle), needle);
  }
});

test("core: config key known, get/inspect redact URLs, import carries raw", () => {
  for (const needle of [
    "skills_display_value",
    "skills_known_get_inspect_redacts_urls_imports_and_refuses_wholesale_edit",
    '"skills"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("skills {} entr"));
});

test("CLI + shell: turns and listings load configured directories", () => {
  assert.ok(cli.includes("discover_skills_with_configured(Some(&cwd), cfg_dir, &merged.skills)"));
  assert.ok(cli.includes("discover_skills_with_configured(Some(&cwd), &cfg_dir, &merged.skills)"));
  assert.ok(shell.includes("discover_skills_with_configured(Some(&root), &state.config_dir, &merged.skills)"));
  assert.ok(shell.includes("discover_skills_with_configured(Some(root), &state.config_dir, &merged.skills)"));
});

test("UI: DEMO configured skill, merged row text, scene checks", () => {
  for (const needle of [
    "mergedSkillsText",
    "team-review",
    "explicit entries outrank discovered sources",
    'entries: ["./team-skills"]',
    'source: "configured"',
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("configured skill listed"));
  assert.ok(checks.includes("skills layers stated"));
});
