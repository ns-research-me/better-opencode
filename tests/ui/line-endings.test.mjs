/* Finding F-02: Windows checkouts used to inherit core.autocrlf=true because
 * the repository had no .gitattributes, while UI tests match literal "\n"
 * source patterns. A standard Windows clone therefore failed 63 UI tests.
 * The repository now normalizes every text file to LF on every OS. */
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");

test("F-02: .gitattributes pins LF text endings on every OS", () => {
  assert.ok(existsSync(join(root, ".gitattributes")),
    ".gitattributes must exist so Windows checkouts keep LF");
  const attrs = read(".gitattributes");
  assert.match(attrs, /^\* text=auto eol=lf$/m);
  for (const ext of ["png", "ico", "icns", "bmp"]) {
    assert.match(attrs, new RegExp(`^\\*\\.${ext} binary$`, "m"));
  }
});

test("F-02: files the UI tests read literally use LF in this checkout", () => {
  for (const rel of ["ui/app.js", "ui/i18n.js", "tests/ui/sessions.test.mjs",
    "Cargo.toml", "src-tauri/capabilities/default.json"]) {
    assert.ok(!read(rel).includes("\r\n"), `${rel} must not contain CRLF`);
  }
});
