/* R10-05 (performance/robustness): the bare-URL autolink regex backtracked
 * over long emphasis runs and the inline-link regex rescanned to the next
 * `]` from every `[`. A provider reply or tool output containing 80k `*` or
 * `[` froze the UI for ~4-9 seconds. The fixed patterns are linear; these
 * generous ceilings fail on the pre-fix code and pass with huge headroom. */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const app = readFileSync(join(root, "ui/app.js"), "utf8");
const escSrc = app.slice(app.indexOf("function esc(s)"), app.indexOf("function errText"));
const gutterStart = app.indexOf("function codeGutterText");
const gutterSrc = app.slice(gutterStart, gutterStart + 400).split("\n}\n")[0] + "\n}\n";
const renderSrc = app.slice(app.indexOf("function renderMarkdown"), app.indexOf("function wireCopyButtons"));
const renderMarkdown = new Function(escSrc + gutterSrc + renderSrc + "\nreturn renderMarkdown;")();

test("R10-05: long emphasis and bracket runs render in linear time", () => {
  const n = 40000;
  for (const [label, input, marker] of [
    ["stars", "*".repeat(n) + "x" + "*".repeat(n), "x"],
    ["brackets", "[".repeat(n) + "x" + "]".repeat(n), "x"],
  ]) {
    const started = performance.now();
    const html = renderMarkdown(input);
    const ms = performance.now() - started;
    assert.ok(html.includes(marker), `${label}: content must still render`);
    assert.ok(ms < 1500, `${label}: 80k-char run took ${ms.toFixed(1)} ms (quadratic regression?)`);
  }
});
