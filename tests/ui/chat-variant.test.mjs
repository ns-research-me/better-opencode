/* Round 368 chat --variant (OpenCode `run --variant`,
 * parity rows 9/37 improve): a reasoning level or a
 * variant declared for the final provider/model in
 * trusted/user config selects directly on the turn,
 * beating agent/command variant layers while explicit
 * sampling flags win field-by-field; an
 * undeclared/disabled named variant refuses before
 * anything is stored or contacted, and Experiential
 * Labs takes only low/high/max (a declared overlay
 * never reshapes it). Core/CLI behaviour is
 * Rust-tested; here the wiring is pinned (CLI-only —
 * the desktop Reasoning picker already covers levels;
 * Tauri shell uncompiled on this VM).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const variants = read("crates/core/src/variants.rs");
const provider = read("crates/core/src/provider.rs");
const completions = read("crates/core/src/completions.rs");
const cli = read("crates/cli/src/main.rs");

test("core: flag variant parses strict, applies with variant source", () => {
  for (const needle of [
    "pub fn parse_variant_flag",
    "the value is not echoed",
    "pub fn apply_variant",
    "flag_variant_parses_and_applies_with_variant_source",
  ]) {
    assert.ok(variants.includes(needle), needle);
  }
  assert.ok(provider.includes('SamplingSource::Variant => "variant"'));
  assert.ok(provider.includes("change `--variant` to low/high/max"));
});

test("CLI: flag, precedence, refusals and report are wired", () => {
  for (const needle of [
    "variant: Option<String>",
    '"--variant" => {',
    "--variant given twice",
    "flag_variant_report",
    'report["flag_variant"] = flag_variant_report.clone()',
    "has no declaration for",
    "is declared disabled for",
    "declared variant overlay never reshapes that",
    "Nothing was stored or contacted.",
    "[--variant <name>] select a model variant",
    "chat_variant_flag_forms_and_refusals",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
  assert.ok(completions.includes('vflag("--variant")'));
});

test("Experiential Labs identity stays exact and untouched", () => {
  assert.ok(provider.includes(
    'EXPERIENTIAL_LABS_MODEL_ID: &str = "deepseek-v4.1-flash-1214-uncensored:free"'));
  assert.ok(cli.includes("its variants are low/high/max only"));
});
