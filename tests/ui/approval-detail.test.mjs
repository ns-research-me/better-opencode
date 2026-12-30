/* Finding F-01: the desktop approval modal used to truncate the tool detail
 * to its first 500 characters. A long benign prefix could hide a destructive
 * command suffix, and Unicode bidi/control characters could reorder it
 * visually. Core now formats consent detail with head+tail preservation and
 * visible escaping; the shell must use it and the modal must scroll. */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");

test("F-01: core formats approval detail with head+tail and bidi escaping", () => {
  const core = read("crates/core/src/agent.rs");
  assert.match(core, /pub const APPROVAL_DETAIL_MAX_CHARS: usize = 8_000;/);
  assert.match(core, /pub fn format_approval_detail\(detail: &str, max_chars: usize\) -> String/);
  assert.match(core, /\\u\{202A\}.*\\u\{202E\}/s);
  assert.match(core, /showing head AND tail/);
  assert.match(core, /approval_detail_keeps_both_ends_and_escapes_bidi_and_controls/);
});

test("F-01: desktop shell uses the bounded tail-preserving formatter", () => {
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /let raw_detail = if call\.name == "remember"/);
  assert.match(shell, /boc_core::agent::format_approval_detail\(\s*&raw_detail,\s*boc_core::agent::APPROVAL_DETAIL_MAX_CHARS,\s*\)/);
  // The old head-only 500-char prompt truncation must be gone.
  assert.doesNotMatch(shell, /truncate_chars\(\s*&format!\("\{\} - \{note\}"[\s\S]{0,120}?500,/);
  assert.doesNotMatch(shell, /truncate_chars\(&tool_detail\(&call\), 500\)/);
});

test("F-07: allow-always scope is explicit for bash and file mutations", () => {
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /stops asking for EVERY bash command in future turns/);
  assert.match(shell, /stops asking for ALL file writes\/edits by this tool/);
  for (const p of ["crates/cli/src/main.rs", "crates/cli/src/serve.rs"]) {
    assert.match(read(p), /\[a\]lways ALL future calls of this tool/);
  }
});

test("F-01: permission detail is a scrollable, isolated LTR code block", () => {
  const html = read("ui/index.html");
  const css = read("ui/styles.css");
  assert.match(html, /<pre id="permission-detail" class="code-block" dir="ltr"><\/pre>/);
  assert.match(css, /#permission-detail \{[^}]*max-height: 42vh;[^}]*overflow: auto;[^}]*unicode-bidi: isolate;/s);
  // Detail still renders as text, never as HTML.
  assert.match(read("ui/app.js"), /\$\("permission-detail"\)\.textContent = req\.detail \|\| "";/);
});
