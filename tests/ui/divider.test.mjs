/* Round 208 thematic breaks:
 * "---", "***" and "___"
 * section separators in an
 * assistant reply rendered as
 * literal punctuation. Now a
 * line of three or more of the
 * same "-", "*" or "_" (spaces/
 * tabs between, up to three
 * leading spaces, nothing else)
 * renders one quiet rule in
 * the existing border colour,
 * closing any open list or
 * quote. Honest scope: "--",
 * "**", mixed markers, trailing
 * text and four leading spaces
 * stay literal, a rule inside a
 * quote, table cell or fenced
 * code is not parsed, and a
 * "---" under a text line is a
 * rule here, not a setext
 * heading. Display only: stored
 * text/Copy/model payload are
 * unchanged, raw HTML stays
 * escaped, your own prompts are
 * plain text, and streaming
 * stays plain until completion.
 * Renderer exercised directly;
 * wiring is static contract; the
 * DEMO scene exercises the real
 * renderMessage and computed
 * border style/width in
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

const rule = '<hr class="md-rule">';

test("the three markers render one rule", () => {
  assert.equal(renderMarkdown("---"), rule);
  assert.equal(renderMarkdown("***"), rule);
  assert.equal(renderMarkdown("___"), rule);
  assert.equal(renderMarkdown("-----"), rule);
});

test("spaced markers and leading spaces work", () => {
  assert.equal(renderMarkdown("- - -"), rule);
  assert.equal(renderMarkdown("* * * *"), rule);
  assert.equal(renderMarkdown("_ _ _"), rule);
  assert.equal(renderMarkdown("  ---  "), rule);
  assert.equal(renderMarkdown("   ***"), rule);
  assert.equal(renderMarkdown("-\t-\t-"), rule);
});

test("a rule separates paragraphs", () => {
  assert.equal(
    renderMarkdown("above\n\n---\n\nbelow"),
    "<p>above</p>" + rule + "<p>below</p>");
  assert.equal(renderMarkdown("---\n\nstart"),
    rule + "<p>start</p>");
  assert.equal(renderMarkdown("end\n\n---"),
    "<p>end</p>" + rule);
});

test("a rule closes an open list and quote", () => {
  assert.equal(renderMarkdown("- a\n---\n- b"),
    "<ul><li>a</li></ul>" + rule +
    "<ul><li>b</li></ul>");
  assert.equal(renderMarkdown("> quoted\n---\nafter"),
    "<blockquote><p>quoted</p></blockquote>" +
    rule + "<p>after</p>");
});

test("spaced dashes are a rule, not a bullet", () => {
  assert.equal(renderMarkdown("- - - x"),
    "<ul><li>- - x</li></ul>");
});

test("short, mixed and trailing text stay literal", () => {
  assert.equal(renderMarkdown("--"), "<p>--</p>");
  assert.equal(renderMarkdown("**"), "<p>**</p>");
  assert.equal(renderMarkdown("-*-"), "<p>-*-</p>");
  assert.equal(renderMarkdown("--- note"),
    "<p>--- note</p>");
  assert.equal(renderMarkdown("note ---"),
    "<p>note ---</p>");
});

test("four leading spaces are code, not a rule", () => {
  /* Round 216: indented code, so the dashes are
   * code content and no rule renders. */
  const html = renderMarkdown("    ---");
  assert.ok(html.includes("<pre>---</pre>"));
  assert.ok(!html.includes("<hr"));
});

test("a rule under text is not a setext heading", () => {
  assert.equal(renderMarkdown("Title\n---"),
    "<p>Title</p>" + rule);
  assert.equal(renderMarkdown("Title\n==="),
    "<p>Title</p><p>===</p>");
});

test("rules in quotes, tables and code stay literal", () => {
  assert.ok(!renderMarkdown("> ---").includes("<hr"));
  assert.ok(!renderMarkdown(
    "| a |\n| --- |\n| --- |").includes("<hr"));
  assert.ok(!renderMarkdown("```\n---\n```")
    .includes("<hr"));
});

test("a rule after a table ends it cleanly", () => {
  const html = renderMarkdown(
    "| a |\n| --- |\n| b |\n---\nafter");
  assert.ok(html.includes("</table></div>" + rule));
  assert.ok(html.endsWith("<p>after</p>"));
});

test("raw HTML stays escaped around rules", () => {
  assert.equal(
    renderMarkdown("--- <script>alert(1)</script>"),
    "<p>--- &lt;script&gt;alert(1)" +
    "&lt;/script&gt;</p>");
});

test("existing rendering is unchanged around rules", () => {
  assert.equal(renderMarkdown("- a\n- b"),
    "<ul><li>a</li><li>b</li></ul>");
  assert.equal(renderMarkdown("# Title\n\n---\n\n- [ ] task"),
    "<h3>Title</h3>" + rule +
    '<ul><li class="md-task">' +
    '<input type="checkbox" disabled ' +
    'aria-label="Not done">task</li></ul>');
  assert.equal(renderMarkdown(""), "");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css,
    /\.msg \.body hr\.md-rule \{ border: 0;/);
  assert.match(css,
    /border-top: 1px solid var\(--border\);/);
  assert.match(app, /Round 208: thematic breaks/);
  assert.match(app, /scene === "divider"/);
  assert.match(app,
    /emphasis\|tasklist\|divider\|autolink|nestedlist|footnote|reflink|linkdest|codespan|codefence|indentcode`/);
  assert.match(shots,
    /"emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=divider/);
  assert.match(checks,
    /divider rendering did not fail/);
});
