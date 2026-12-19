/* Round 348: OpenCode `edit` replaceAll +
 * filePath/oldString/newString spellings on
 * edit_file (filePath on write_file too) —
 * default edit still requires a unique exact
 * match, replaceAll replaces every occurrence
 * and counts, old must differ from new, and
 * conflicting/junk arguments refuse by name. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const tools = readFileSync(
  new URL("../../crates/core/src/tools.rs", import.meta.url), "utf8");
const agent = readFileSync(
  new URL("../../crates/core/src/agent.rs", import.meta.url), "utf8");
const shot = readFileSync(
  new URL("../../scripts/screenshot-edit-replace-all.mjs", import.meta.url), "utf8");

test("core applies replaceAll and OpenCode spellings", () => {
  assert.match(tools, /fn req_str_no_conflict/);
  assert.match(tools, /"old_text", "old_string", "oldString"/);
  assert.match(tools, /"new_text", "new_string", "newString"/);
  assert.match(tools, /content\.replace\(old_text, new_text\)/);
  assert.match(tools, /replaced \{n\} occurrence/);
  assert.match(tools, /old_text and new_text must differ/);
  assert.match(tools, /edit_file_replace_all_and_opencode_spellings/);
});

test("tool description states uniqueness and aliases", () => {
  assert.match(tools, /must occur exactly once unless `replaceAll` is true/);
  assert.match(tools, /filePath`\/`oldString`\/`newString` are accepted as aliases/);
});

test("permission resource stays the path, never old/new text", () => {
  assert.match(agent, /Round 348: edit\/write `filePath`/);
  assert.match(agent, /assert_eq!\(tool_detail\(&alias\), "src\/a\.rs"\)/);
});

test("screenshot is real CLI output with assertions first", () => {
  assert.match(shot, /edit-replace-all\.png/);
  assert.match(shot, /edited src\/notes\.txt \(replaced 3 occurrences\)/);
  assert.match(shot, /refusing to render/);
});
