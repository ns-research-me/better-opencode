/* Round 305 htmlbeautifier (OpenCode parity
 * row 17): the 26th built-in runs stdin/stdout
 * (its only mode) with bounded, validated
 * write-back; project config stays tighten-only.
 * Core behaviour is Rust-tested; here the DEMO
 * staging, Settings render and CLI listing flag
 * are pinned as contract (Tauri shell uncompiled
 * on this VM — webkit2gtk/gtk).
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
const core = read("crates/core/src/formatters.rs");
const checks = read("scripts/check-ui.mjs");

test("core: 26 built-ins, htmlbeautifier stdin/stdout, validated write-back", () => {
  for (const needle of [
    "builtin_stdin_stdout(",
    '"htmlbeautifier"',
    "MAX_STDIN_STDOUT_BYTES",
    "validate_stdin_stdout_output",
    "empty output for a non-empty file",
    "file changed while formatting",
    "htmlbeautifier_is_the_26th_builtin_stdin_stdout",
    "stdin_stdout_output_validation_refuses_by_reason",
    "htmlbeautifier_runs_stdin_to_stdout_and_refuses_empty",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
  // No in-place claim for htmlbeautifier remains.
  assert.ok(!core.includes("no reliable in-place mode to invoke"));
});

test("CLI listing names the stdin/stdout mode", () => {
  assert.ok(cli.includes('summary.mode == "stdin_stdout"'));
  assert.ok(cli.includes('" [stdin/stdout]"'));
});

test("DEMO stages htmlbeautifier, labelled, persists nothing", () => {
  assert.ok(app.includes('name: "htmlbeautifier"'));
  assert.ok(app.includes('mode: "stdin_stdout"'));
  assert.ok(app.includes('def.mode === "stdin_stdout" ? " \\u00b7 stdin/stdout" : ""'));
  assert.ok(checks.includes("htmlbeautifier built-in listed"));
  assert.ok(checks.includes("htmlbeautifier stdin/stdout stated"));
});
