/* Round 364 sessions list limit/format (OpenCode parity
 * rows 14/37): `boc sessions [list] --max-count <n>|-n <n>
 * --format table|json` — OpenCode documents
 * `session list --max-count/-n --format table|json`;
 * here `list` itself was refused and no limit existed.
 * CLI behaviour is Rust-tested; here the contract is
 * pinned. No desktop/DEMO surface: terminal command.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const completions = read("crates/core/src/completions.rs");

test("CLI: parser, limit order, reporting, help", () => {
  for (const needle of [
    "fn parse_sessions_list_args(",
    "[--max-count <n>|-n <n>]",
    "[--format table|json|--json]",
    "showing {} of {total} sessions (--max-count {})",
    '"truncated"',
    "sessions_list_max_count_format_forms_and_refusals",
    "pinned\\n",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("completions spec carries list + --max-count/-n/--format", () => {
  for (const needle of [
    'sub(\n                "list",\n                "List saved sessions"',
    'vflag("--max-count")',
    'vflag("-n")',
    '"--max-count" | "-n" => "Keep only the first N sessions in list order"',
  ]) {
    assert.ok(completions.includes(needle), needle);
  }
});
