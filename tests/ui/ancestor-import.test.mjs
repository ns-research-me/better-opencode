/* Round 303 ancestor import (OpenCode parity
 * rows 5/6): `boc import --ancestors` is the
 * explicit opt-in that merges the git-bounded
 * ancestor chain under the named file; plain
 * import still reads only the named file. Core
 * behaviour is Rust-tested; here the CLI surface,
 * completions and DEMO staging are pinned as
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
const cli = read("crates/cli/src/main.rs");
const coreConfig = read("crates/core/src/config.rs");
const completions = read("crates/core/src/completions.rs");
const checks = read("scripts/check-ui.mjs");

test("core: ancestor import merges chain, named file last, strict refusals", () => {
  for (const needle of [
    "import_opencode_json_with_ancestors",
    "ancestor_import_merges_chain_named_file_wins",
    "ancestor_import_without_git_boundary_inherits_nothing",
    "ancestor_import_refuses_invalid_ancestor_without_echo",
    "ancestor_import_refuses_symlinked_ancestor",
    "named file (applied last)",
    "project_chain_dirs(&start_dir)",
  ]) {
    assert.ok(coreConfig.includes(needle), needle);
  }
});

test("CLI: --ancestors opt-in, sources reported, plain import unchanged", () => {
  for (const needle of [
    '"--ancestors" => set_flag(&mut ancestors, "--ancestors", IMPORT_USAGE)?',
    "import_opencode_json_with_ancestors(&parsed.path)",
    '"import_sources"',
    "sources (farthest first):",
    "[--ancestors] [--json]",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
  assert.ok(completions.includes('flag("--ancestors")'));
});

test("DEMO stages ancestor-import opt-in, labelled, persists nothing", () => {
  assert.ok(app.includes(
    "boc import --ancestors is the explicit opt-in to import the ancestor chain (DEMO)"));
  assert.ok(checks.includes("ancestor import opt-in stated"));
});
