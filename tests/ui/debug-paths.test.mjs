/* Round 366 debug paths (OpenCode parity row 44):
 * `boc debug paths [home|config|data|db|tmp]
 * [--json|--format json|default]` — OpenCode prints
 * its global paths or one selector alone for scripts;
 * here only locations this app really uses resolve,
 * cache/state/bin/log/repos refuse by name, and
 * heap-dump refuses (no server); debug config/
 * agent/agents landed in round 367. CLI behaviour is Rust-tested; here the
 * contract is pinned. No desktop/DEMO surface:
 * terminal command.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const paths = read("crates/core/src/paths.rs");
const completions = read("crates/core/src/completions.rs");

test("core: supported keys, unsupported named, legacy db honest", () => {
  for (const needle of [
    'DEBUG_PATH_KEYS: &[&str] = &["home", "config", "data", "db", "tmp"]',
    'DEBUG_PATH_UNSUPPORTED: &[&str] = &["cache", "state", "bin", "log", "repos"]',
    "pub fn debug_paths(",
    "SessionsDbState::LegacyOnly",
    "debug_paths_report_real_locations_and_legacy_db",
  ]) {
    assert.ok(paths.includes(needle), needle);
  }
});

test("CLI: parser, refusals, help", () => {
  for (const needle of [
    "fn parse_debug_args(",
    "boc debug paths [home|config|data|db|tmp]",
    "keeps no {other} directory",
    "unknown path name (value not shown)",
    "boc debug heap-dump is not built",
    "debug_paths_forms_and_refusals",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("completions spec carries debug paths", () => {
  for (const needle of [
    'cmd(\n        "debug",',
    '"paths",\n                "Print global paths, or one path alone"',
  ]) {
    assert.ok(completions.includes(needle), needle);
  }
});
