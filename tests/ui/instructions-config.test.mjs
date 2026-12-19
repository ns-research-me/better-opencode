/* Round 232 live merged `instructions` array
 * (OpenCode parity rows 5/6/42 improve): extra
 * instruction files named in config combine from
 * every layer (global, OPENCODE_CONFIG, user,
 * project) and load after the AGENTS.md chain;
 * trusted/user layers may name ~/ and absolute
 * paths, project entries are confined to relative
 * paths inside the project, URL entries are not
 * fetched. Core behaviour is Rust-tested; here
 * the wiring and DEMO honesty are pinned as
 * contract (Tauri shell uncompiled on this VM —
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
const merged = read("crates/core/src/merged_config.rs");
const instructions = read("crates/core/src/instructions.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: entries combine across layers, project confined, URLs dropped", () => {
  for (const needle of [
    "parse_instructions_layer",
    "instructions_entries_combine_across_layers_with_project_confinement",
    "URL instructions entries are not fetched",
    "confined to relative paths inside the project",
    "InstructionLayerSummary",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: loader order, globs, dedupe, symlink escape refused", () => {
  for (const needle of [
    "load_instructions_with_configured",
    "configured_entries_load_after_agents_in_order_with_globs",
    "configured_missing_duplicate_and_untrusted_escapes_are_named",
    "configured_project_entry_cannot_escape_via_symlinked_dir",
    "MAX_GLOB_MATCHES",
    "InstructionScope::Configured",
  ]) {
    assert.ok(instructions.includes(needle), needle);
  }
});

test("core: config key known, get/inspect redact URLs, import carries raw", () => {
  for (const needle of [
    "instructions_display_value",
    "instructions_known_get_inspect_redacts_urls_and_refuses_wholesale_edit",
    '"instructions"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("instructions {} entr"));
});

test("CLI + shell: turns and listings load configured entries", () => {
  assert.ok(cli.includes("load_instructions_with_configured(Some(&cwd), &cfg_dir, &merged.instructions)"));
  assert.ok(shell.includes("load_instructions_with_configured(Some(&root), &state.config_dir, &merged.instructions)"));
  assert.ok(shell.includes("load_instructions_with_configured(Some(root), &state.config_dir, &merged.instructions)"));
});

test("UI: DEMO configured file, merged row text, scene checks", () => {
  for (const needle of [
    "mergedInstructionsText",
    "configured instructions",
    "load after AGENTS.md; URL entries are not fetched",
    'entries: ["CONTRIBUTING.md", "docs/guidelines/*.md"]',
    'scope: "configured"',
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("configured instructions listed"));
  assert.ok(checks.includes("instructions layers stated"));
});
