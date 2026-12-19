/* Round 243 apply_patch tool (OpenCode parity row 27
 * improves): the *** Begin Patch envelope with Add /
 * Update (+Move to) / Delete sections, validated
 * whole before anything is written, exact context
 * matching, sandbox + duplicate/overwrite refusals,
 * per-file undo snapshots and formatters, permission
 * gate as `edit` with a paths-only detail, and
 * `tools: {patch: false}` disabling both edit_file
 * and apply_patch. Core behaviour is Rust-tested;
 * here the CLI/shell/UI wiring + DEMO honesty are
 * pinned (Tauri shell uncompiled on this VM —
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
const patch = read("crates/core/src/patch.rs");
const tools = read("crates/core/src/tools.rs");
const agent = read("crates/core/src/agent.rs");
const agents = read("crates/core/src/agents.rs");
const checks = read("scripts/check-ui.mjs");

test("core: envelope parse, validate-first, exact match, snapshots", () => {
  for (const needle of [
    '"apply_patch"',
    "*** Begin Patch",
    "*** Add File: ",
    "*** Move to: ",
    "*** End of File",
    "Validate everything, write nothing yet",
    "exact match required",
    "more than once",
    "already exists — refusing to overwrite",
    "rolled back",
    "add_update_delete_move_in_one_patch",
    "bad_hunk_refuses_everything_before_writing",
    "snapshots_capture_each_file_for_undo",
    "pub fn patch_paths(",
  ]) {
    assert.ok(patch.includes(needle), needle);
  }
  assert.ok(tools.includes("crate::patch::ApplyPatchTool"));
});

test("permission + tools aliases: edit gate, paths-only detail", () => {
  assert.ok(agent.includes('"edit_file" | "patch" | "apply_patch" => "edit"'));
  assert.ok(agent.includes("crate::patch::patch_paths(text)"));
  assert.ok(agent.includes("never the patch body"));
  assert.ok(agents.includes('vec!["edit_file".to_string(), "apply_patch".to_string()]'));
  assert.ok(agents.includes('"apply_patch" => "apply_patch"'));
});

test("CLI: local tool table + usage name apply_patch", () => {
  assert.ok(cli.includes('("apply_patch", false)'));
  assert.ok(cli.includes("edit_file, apply_patch, search,"));
  assert.ok(cli.includes("formatted after write_file/edit_file/apply_patch"));
});

test("shell: per-file diff capture for one patch call", () => {
  assert.ok(shell.includes("boc_core::patch::patch_paths(text)"));
  assert.ok(shell.includes("Vec<(String, PathBuf, String)>"));
});

test("UI: summary paths, undo refresh, DEMO scene pinned", () => {
  for (const needle of [
    'call.name === "apply_patch"',
    "summary names the files, never the patch body",
    'data.name === "apply_patch"',
    'scene === "apply-patch"',
    "write_file/edit_file/apply_patch",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  for (const needle of [
    "apply-patch scene is DEMO-labelled",
    "apply_patch summary names files",
    "apply_patch honesty stated",
  ]) {
    assert.ok(checks.includes(needle), needle);
  }
});
