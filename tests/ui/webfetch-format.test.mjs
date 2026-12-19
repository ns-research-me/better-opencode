/* Round 350 OpenCode `webfetch` argument shape
 * (parity row 29): `format` markdown/text/html and
 * `timeout` seconds (documented max 120) on the
 * `web_fetch` tool and `boc web fetch`. Core
 * parsing/conversion/capping is Rust-tested; here
 * the schema, CLI flags, completions and gate
 * resource wiring are pinned as contract (Tauri
 * shell uncompiled on this VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const web = read("crates/core/src/web.rs");
const agent = read("crates/core/src/agent.rs");
const cli = read("crates/cli/src/main.rs");
const completions = read("crates/core/src/completions.rs");

test("web_fetch schema advertises format and timeout", () => {
  assert.match(web, /"format": \{"type": "string", "enum": \["markdown", "text", "html"\]/);
  assert.match(web, /"timeout": \{"type": "number"/);
  assert.match(web, /MAX_WEBFETCH_TIMEOUT_SECS: f64 = 120\.0/);
});

test("unset format/timeout keeps standing behaviour, timeout only shortens", () => {
  assert.match(web, /OpenCode's markdown default\s*\n\/\/\/ is not adopted/);
  assert.match(web, /capped at the configured limit/);
  assert.match(web, /unknown argument '\{key\}'/);
});

test("gate resource is the URL, never a description label", () => {
  assert.match(agent, /matches!\(call\.name\.as_str\(\), "web_fetch" \| "webfetch"\)/);
  assert.ok(agent.includes("denied URL/query past a pattern rule"));
});

test("CLI flags and completions carry the same shape", () => {
  assert.match(cli, /--format markdown\|text\|html/);
  assert.match(cli, /--timeout exceeds the documented maximum of 120 seconds/);
  assert.match(completions, /vflag\("--format"\)/);
});
