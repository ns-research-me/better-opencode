/* Round 291 live merged `attachment.image`
 * config (OpenCode parity rows 5/6/31
 * improve): trusted/user layers merge
 * field-for-field, project config may only
 * tighten (lower a limit / auto_resize
 * false), and a configured limit refuses an
 * oversized image by name instead of
 * resizing it (no resize codec here — stated
 * deviation). Core behaviour is Rust-tested;
 * here wiring + DEMO honesty are pinned
 * (Tauri shell uncompiled on this VM —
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const merged = read("crates/core/src/merged_config.rs");
const types = read("crates/core/src/types.rs");
const config = read("crates/core/src/config.rs");
const doctor = read("crates/core/src/doctor.rs");
const checks = read("scripts/check-ui.mjs");

test("core: settings, dimension headers, refusal not resize", () => {
  for (const needle of [
    "ImageAttachmentSettings",
    "fn image_dimensions",
    "image_dimensions_from_headers",
    "configured_image_limits_refuse_instead_of_resizing",
    "no image resize codec",
    "validate_image_attachments_with_limits",
  ]) {
    assert.ok(types.includes(needle), needle);
  }
});

test("core: trusted merge, project only tightens", () => {
  for (const needle of [
    "parse_attachment_value",
    "attachment_merges_trusted_and_project_only_tightens",
    "project config may only lower attachment.image/media.image limits",
    "auto_resize true in project config is ignored",
  ]) {
    assert.ok(merged.includes(needle), needle);
  }
});

test("core: config key known, get/inspect/import, doctor", () => {
  for (const needle of [
    "attachment_display_value",
    "attachment_known_get_inspect_import_and_set_refuses",
    '"attachment"',
  ]) {
    assert.ok(config.includes(needle), needle);
  }
  assert.ok(doctor.includes("merged.attachment.describe()"));
});

test("CLI + shell: limits enforced before storage/contact", () => {
  assert.ok(cli.includes("image_attachment_from_bytes_with_limits"));
  assert.ok(cli.includes("Some(&merged.attachment)"));
  assert.ok(cli.includes("attachment.image/media.image {};"));
  assert.ok(shell.includes(
    "validate_image_attachments_with_limits(&attachments, Some(&merged.attachment))"));
});

test("UI: DEMO limits, merged row text, scene checks", () => {
  for (const needle of [
    "mergedAttachmentText",
    "project config may only tighten",
    "max_width: 800, max_width_source: \"user, media.image\"",
    "oversized images are refused, not resized",
    "built-in caps only: 5 MiB per image",
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.ok(checks.includes("attachment limits stated"));
  assert.ok(checks.includes("project attachment limit stated"));
});
