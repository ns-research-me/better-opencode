/* Round 363 import into a directory (OpenCode parity
 * row 14): `boc sessions import <file> --directory <dir>`
 * binds the imported session to that existing folder
 * (~/ expands, relative resolves against the process
 * folder, canonicalised, never created), replacing the
 * export's project/worktree binding, and contradicts
 * --keep-project. Core/CLI behaviour is Rust-tested;
 * here the contract is pinned. No desktop/DEMO surface:
 * terminal command, and restore is unchanged.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/export.rs");
const completions = read("crates/core/src/completions.rs");

test("core: explicit import binding, worktree never carries over", () => {
  for (const needle of [
    "pub enum ImportBinding",
    "Directory(String)",
    "pub fn import_session_with_binding(",
    "pub fn import_session_with_binding_options(",
    "pub bound_directory: Option<String>",
    "import_into_directory_replaces_binding_and_worktree",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
});

test("CLI: flag, contradiction, resolution, reporting, help", () => {
  for (const needle of [
    "[--keep-project | --directory <dir>]",
    "fn resolve_import_directory(",
    "contradict each other",
    "it is never created",
    "--directory was not applied",
    "replaced, not kept",
    "import_directory_forms_and_refusals",
    "import_directory_resolution_canonicalises_and_refuses",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
  // Restore keeps its old shape: no --directory there.
  assert.ok(cli.includes(
    "usage: boc sessions restore <folder> [--keep-project] [--skip-duplicates] [--json]"));
});

test("completions spec carries --directory for import", () => {
  assert.ok(completions.includes('vflag("--directory")'));
  assert.ok(completions.includes(
    '"--directory" => "Bind the imported session to this folder"'));
});
