/* Round 292 native V2 `media.image` spelling
 * for the round-291 image limits: valid media
 * fields win over attachment within a layer,
 * invalid media overrides nothing, project
 * media tightens only. Core behaviour is
 * Rust-tested; here wiring + DEMO honesty are
 * pinned (shell uncompiled on this VM).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const merged = read("crates/core/src/merged_config.rs");
const config = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: media parses, wins within layer, project tightens", () => {
  for (const needle of [
    'for top in ["attachment", "media"]',
    "media_image_is_native_v2_spelling_and_wins_within_layer",
    "media.image.max_height in project config is ignored",
    "user_config.media",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: media known key, get/inspect/import, set refuses", () => {
  for (const needle of [
    "media_display_value",
    "media_known_get_inspect_import_and_set_refuses",
    "pub media: Option<Value>",
  ]) {
    assert.ok(config.includes(needle), needle);
  }
});

test("UI: DEMO media source, merged row names both spellings", () => {
  for (const needle of [
    "attachment.image/media.image: auto_resize",
    'max_width_source: "user, media.image"',
    "project config may only tighten",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes(
    "max_width 800 (from user, media.image)"));
});
