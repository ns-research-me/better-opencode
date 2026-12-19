/* Round 210 nested lists
 * (test file restored in round
 * 211 — the renderer and DEMO
 * scene landed in 210, this
 * file and the end-of-list
 * wiring assertions did not):
 * indentation in an assistant
 * reply was discarded, so
 * sub-bullets flattened into
 * one level. Now an item
 * indented at least two
 * columns past the current
 * level (a tab counts as four)
 * opens a nested list inside
 * the item above it — bullet,
 * numbered and task items mix
 * at any level — and dedenting
 * closes levels. Honest scope:
 * one extra level per item, at
 * most six levels, one extra
 * column is the same level, a
 * blank or non-item line ends
 * the list, quoted/table-cell/
 * coded lists are not parsed,
 * typed numbers are not
 * honoured. Display only:
 * stored text/Copy/model
 * payload unchanged, raw HTML
 * escaped, own prompts plain
 * text, streaming plain until
 * completion. Renderer
 * exercised directly; wiring
 * is static contract; the DEMO
 * scene exercises the real
 * renderMessage and computed
 * nested margin in
 * check-ui.mjs. UI-only: no
 * core/CLI/shell change (shell
 * still uncompiled on this VM —
 * missing webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const css = read("ui/styles.css");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const escSrc = app.slice(
  app.indexOf("function esc(s)"),
  app.indexOf("function errText"));
const gutterSrc = app.slice(
  app.indexOf("function codeGutterText"),
  app.indexOf("function codeGutterText") + 400)
  .split("\n}\n")[0] + "\n}\n";
const renderSrc = app.slice(
  app.indexOf("function renderMarkdown"),
  app.indexOf("function wireCopyButtons"));
const renderMarkdown = new Function(
  escSrc + gutterSrc + renderSrc +
  "\nreturn renderMarkdown;")();

test("two-space indent nests inside the item above", () => {
  assert.equal(
    renderMarkdown("- a\n  - b\n  - c\n- d"),
    "<ul><li>a<ul><li>b</li><li>c</li></ul></li>" +
    "<li>d</li></ul>");
});

test("a deep jump opens one extra level only", () => {
  assert.equal(
    renderMarkdown("- a\n    - deep jump\n- b"),
    "<ul><li>a<ul><li>deep jump</li></ul></li>" +
    "<li>b</li></ul>");
});

test("one extra column is the same level", () => {
  assert.equal(
    renderMarkdown("- a\n - one column\n- b"),
    "<ul><li>a</li><li>one column</li><li>b</li></ul>");
});

test("numbered and bullet lists mix both ways", () => {
  assert.equal(
    renderMarkdown("1. one\n   - sub\n2. two"),
    "<ol><li>one<ul><li>sub</li></ul></li>" +
    "<li>two</li></ol>");
  assert.equal(
    renderMarkdown("- a\n  1. first\n  2. second\n- b"),
    "<ul><li>a<ol><li>first</li><li>second</li></ol>" +
    "</li><li>b</li></ul>");
});

test("a nested task item keeps its checkbox", () => {
  assert.ok(
    renderMarkdown("- [ ] top\n  - [x] done sub\n- next")
      .includes('aria-label="Done">' +
        '<span class="md-task-done">done sub</span>'));
});

test("a tab counts as four columns", () => {
  assert.equal(
    renderMarkdown("- a\n\t- tab\n- b"),
    "<ul><li>a<ul><li>tab</li></ul></li><li>b</li></ul>");
});

test("a blank line ends the whole list", () => {
  assert.equal(
    renderMarkdown("- a\n\n- b"),
    "<ul><li>a</li></ul><ul><li>b</li></ul>");
});

test("a continuation line ends the whole list", () => {
  assert.equal(
    renderMarkdown("- a\ncontinuation\n- b"),
    "<ul><li>a</li></ul><p>continuation</p>" +
    "<ul><li>b</li></ul>");
});

test("nesting caps at six levels", () => {
  const html = renderMarkdown(
    "- a\n  - b\n    - c\n      - d\n" +
    "        - e\n          - f\n" +
    "            - g\n              - h");
  assert.equal(html.split("<ul>").length - 1, 6);
});

test("inline formatting works in nested items", () => {
  assert.equal(
    renderMarkdown("- **bold**\n  - `code`"),
    "<ul><li><strong>bold</strong>" +
    "<ul><li><code>code</code></li></ul></li></ul>");
});

test("quoted and coded items stay literal", () => {
  assert.equal(
    renderMarkdown("> - quoted"),
    "<blockquote><p>- quoted</p></blockquote>");
  assert.ok(
    renderMarkdown("```\n- a\n  - b\n```")
      .includes("- a\n  - b"));
});

test("raw HTML stays escaped in nested items", () => {
  assert.equal(
    renderMarkdown("- a\n  - <script>alert(1)</script>"),
    "<ul><li>a<ul><li>&lt;script&gt;alert(1)" +
    "&lt;/script&gt;</li></ul></li></ul>");
});

test("dedenting closes several levels at once", () => {
  assert.equal(
    renderMarkdown("- a\n  - b\n    - c\n- d"),
    "<ul><li>a<ul><li>b<ul><li>c</li></ul></li></ul>" +
    "</li><li>d</li></ul>");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css,
    /\.msg \.body li > ul, \.msg \.body li > ol/);
  assert.match(app, /Round 210: nested lists/);
  assert.match(app, /scene === "nestedlist"/);
  assert.match(app,
    /divider\|autolink\|nestedlist\|footnote|reflink|linkdest|codespan|codefence|indentcode`/);
  assert.match(shots,
    /"divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=nestedlist/);
});
