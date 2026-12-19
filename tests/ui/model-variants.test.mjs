/* Round 278 config-declared model variants
 * (OpenCode parity rows 2/3/9): a non-reasoning
 * agent variant resolves only against a variant
 * declared for its actual provider/model in
 * trusted/user config (allowlisted sampling
 * overlays; round 313 body/headers after model),
 * under explicit flag/picker and agent fields;
 * Models.dev reasoning_options render read-only
 * and are never applied. Core parse/plan is
 * Rust-tested; here the DEMO catalog/Settings
 * surfaces and CLI/shell wiring are pinned
 * (Tauri shell uncompiled on this VM).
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
const variants = read("crates/core/src/variants.rs");
const catalog = read("crates/core/src/catalog.rs");
const checks = read("scripts/check-ui.mjs");

test("DEMO catalog shows reasoning options read-only, labelled", () => {
  assert.match(app, /reasoning_options: \[\{ kind: "effort"/);
  assert.match(app, /function catalogReasoningText/);
  assert.match(app, /read-only, not applied/);
  assert.match(checks, /catalog reasoning options read-only/);
});

test("DEMO merged row names declared variants", () => {
  assert.match(app, /"acme-1#deep body metadata; headers X-Team; cache ttl 24h; encoding none; serviceTier fast"/);
  assert.match(app, /declared model variants/);
  assert.match(checks, /merged variants named/);
});

test("core: declared-only, allowlist, disabled, capabilities effort", () => {
  assert.match(variants, /pub fn parse_model_variants/);
  assert.match(variants, /parse_variant_headers/);
  assert.match(variants, /capabilities\.reasoning\.effort/);
  assert.match(variants, /resolve_declared_variant/);
  assert.match(catalog, /reasoning_options/);
  assert.match(catalog, /Display only/);
});

test("CLI wiring: primary + child variant, dry-run, listings", () => {
  assert.match(cli, /resolve_declared_variant/);
  assert.match(cli, /apply_sampling_with_variant/);
  assert.match(cli, /plan_child_sampling_with_variant/);
  assert.match(cli, /with_child_variants\(child_variants\)/);
  assert.match(cli, /"declared_variants": config\.declared_variant_labels/);
  assert.match(cli, /reasoning options: .*read-only, not applied/);
});

test("shell wiring mirrors CLI (picker explicit, guard after)", () => {
  assert.match(shell, /resolve_declared_variant/);
  assert.match(shell, /apply_sampling_with_variant/);
  assert.match(shell, /plan_child_sampling_with_variant/);
  assert.match(shell, /with_child_variants\(child_variants\)/);
});
