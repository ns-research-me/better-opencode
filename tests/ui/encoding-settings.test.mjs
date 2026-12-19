/* Round 323 request encoding (OpenCode parity
 * rows 5/6/7/9): provider/model/variant
 * settings.encoding none/gzip/zstd, most
 * specific wins; gzip compresses the chat/stream
 * request body, zstd sends a valid stored frame
 * that does not shrink it in this build, and
 * Experiential Labs never receives encoding.
 * Core/CLI behaviour is Rust-tested; here
 * UI/DEMO/shell wiring is pinned (Tauri shell
 * uncompiled on this VM).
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
const shell = read("src-tauri/src/main.rs");
const merged = read("crates/core/src/merged_config.rs");
const provider = read("crates/core/src/provider.rs");
const variants = read("crates/core/src/variants.rs");
const config = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: encoding parses, merges trusted-only, encodes once", () => {
  for (const needle of [
    "pub fn usable_encoding",
    "pub fn encode_request_body",
    "settings_encoding_applies_provider_model_variant",
    "content-encoding",
  ]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(merged.includes("encoding_merges_trusted_only"));
  assert.ok(variants.includes("variant_encoding_parses_v2_settings"));
  assert.ok(config.includes("import_and_inspect_encoding"));
});

test("CLI/shell: encoding listed, shell DTO carries it", () => {
  assert.ok(cli.includes('provider["encoding"]'));
  assert.ok(cli.includes("encoding: {}"));
  assert.ok(shell.includes("encoding: String,"));
  assert.ok(shell.includes("configured.encoding_label()"));
});

test("DEMO stages encoding labels; Settings validates", () => {
  assert.ok(app.includes('encoding: "gzip"'));
  assert.ok(app.includes("encoding zstd"));
  assert.ok(app.includes("encoding none"));
  assert.ok(app.includes("function providerEncodingText"));
  assert.ok(app.includes("zstd sends a valid stored frame"));
  assert.ok(checks.includes("merged encoding named"));
  assert.ok(checks.includes("custom encoding named"));
});
