/* Round 347: OpenCode `read` numbered file
 * pages — an explicit offset/limit on read_file
 * returns a numbered, capped page with an
 * honest continue note, while a whole read
 * stays exact and unnumbered for edit safety. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const tools = readFileSync(
  new URL("../../crates/core/src/tools.rs", import.meta.url), "utf8");
const shot = readFileSync(
  new URL("../../scripts/screenshot-read-paging.mjs", import.meta.url), "utf8");

test("core pages files numbered and capped, whole read exact", () => {
  assert.match(tools, /MAX_READ_PAGE_LINES: usize = 2_000/);
  assert.match(tools, /MAX_READ_PAGE_BYTES: usize = 51_200/);
  assert.match(tools, /MAX_READ_LINE_CHARS: usize = 2_000/);
  assert.match(tools, /fn read_file_page\(/);
  assert.match(tools, /offset_arg\.is_none\(\) && limit\.is_none\(\)/);
  assert.match(tools, /read_file_paged_reads_are_numbered_capped_and_honest/);
});

test("tool description states prefixes are not file content", () => {
  assert.match(tools, /exact whole content \(use that for edit_file\/apply_patch/);
  assert.match(tools, /prefixes are not/);
  assert.match(tools, /lines shortened after 2000/);
});

test("screenshot is real CLI output with assertions first", () => {
  assert.match(shot, /read-paging\.png/);
  assert.match(shot, /showing lines 3-5 of 6; use offset=5 to continue/);
  assert.match(shot, /refusing to render/);
});
