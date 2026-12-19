/* Round 204 blockquotes:
 * a quoted passage in an
 * assistant reply rendered as
 * literal "> " paragraphs, one
 * per line. Now consecutive
 * quote lines (up to three
 * leading spaces, ">", optional
 * single space) form one
 * <blockquote>: soft-wrapped
 * lines join with a space, a
 * blank quote line starts a new
 * paragraph inside, and inline
 * code, bold and http(s) links
 * work inside. Honest scope:
 * one level only (a nested ">>"
 * keeps its second ">" literal),
 * headings, lists and fences
 * inside a quote are not parsed,
 * a non-quote line ends the
 * quote (no lazy continuation),
 * four leading spaces or a
 * mid-line ">" is not a quote,
 * a ">" in fenced code stays
 * code, raw HTML stays escaped,
 * and your own prompts are plain
 * text so a leading ">" there
 * stays literal. Display only:
 * the stored text, what Copy
 * copies and what is sent to a
 * model are unchanged, and
 * streaming text stays plain
 * until the reply completes.
 * Renderer exercised directly;
 * wiring is static contract; the
 * DEMO scene exercises the real
 * renderMessage and computed
 * border/padding/margins in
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

test("consecutive quote lines form one blockquote", () => {
  assert.equal(renderMarkdown("> quoted"),
    "<blockquote><p>quoted</p></blockquote>");
  assert.equal(
    renderMarkdown("> first line\n> wrapped line"),
    "<blockquote><p>first line wrapped line</p></blockquote>");
  assert.equal(renderMarkdown("> one\n>\n> two"),
    "<blockquote><p>one</p><p>two</p></blockquote>");
  assert.equal(renderMarkdown(">\n> only para"),
    "<blockquote><p>only para</p></blockquote>");
  assert.equal(renderMarkdown(">"), "");
  assert.equal(renderMarkdown("> \n>"), "");
});

test("marker forms: no space and up to three spaces", () => {
  assert.equal(renderMarkdown(">no space"),
    "<blockquote><p>no space</p></blockquote>");
  assert.equal(renderMarkdown(" > one space"),
    "<blockquote><p>one space</p></blockquote>");
  assert.equal(renderMarkdown("   > three spaces"),
    "<blockquote><p>three spaces</p></blockquote>");
  assert.ok(!renderMarkdown("    > four spaces")
    .includes("<blockquote>"));
  assert.ok(!renderMarkdown("a > b")
    .includes("<blockquote>"));
  assert.ok(!renderMarkdown("\t> tab indent")
    .includes("<blockquote>"));
});

test("inline code, bold and http(s) links inside", () => {
  const html = renderMarkdown(
    "> **bold** and `code` and " +
    "[x](https://example.com)");
  assert.match(html, /<strong>bold<\/strong>/);
  assert.match(html, /<code>code<\/code>/);
  assert.match(html,
    /<a href="https:\/\/example\.com"/);
  assert.ok(!renderMarkdown("> [y](javascript:evil)")
    .includes("href="));
});

test("raw HTML inside a quote stays escaped", () => {
  assert.equal(
    renderMarkdown("> <script>alert(1)</script>"),
    "<blockquote><p>&lt;script&gt;alert(1)" +
    "&lt;/script&gt;</p></blockquote>");
  assert.ok(!renderMarkdown('> <img src=x onerror="e">')
    .includes("<img"));
});

test("one level only; blocks inside stay literal", () => {
  assert.equal(renderMarkdown(">> nested"),
    "<blockquote><p>&gt; nested</p></blockquote>");
  assert.equal(
    renderMarkdown("> # not heading\n> - not list"),
    "<blockquote><p># not heading - not list</p></blockquote>");
  assert.equal(renderMarkdown("> ```\n> still quote"),
    "<blockquote><p>``` still quote</p></blockquote>");
});

test("a > in fenced code stays code", () => {
  const html = renderMarkdown("```\n> in code\n```");
  assert.match(html, /<pre>&gt; in code<\/pre>/);
  assert.ok(!html.includes("<blockquote>"));
});

test("quote boundaries: no lazy continuation", () => {
  assert.equal(renderMarkdown("before\n> quote\nafter"),
    "<p>before</p><blockquote><p>quote</p>" +
    "</blockquote><p>after</p>");
  assert.equal(renderMarkdown("> quote\n\n- item"),
    "<blockquote><p>quote</p></blockquote>" +
    "<ul><li>item</li></ul>");
  assert.equal(renderMarkdown("- item\n> quote"),
    "<ul><li>item</li></ul>" +
    "<blockquote><p>quote</p></blockquote>");
  assert.equal(renderMarkdown("> quote\n# Heading"),
    "<blockquote><p>quote</p></blockquote>" +
    "<h3>Heading</h3>");
  assert.equal(
    renderMarkdown("> one\n\n> two"),
    "<blockquote><p>one</p></blockquote>" +
    "<blockquote><p>two</p></blockquote>");
});

test("existing rendering is unchanged around quotes", () => {
  assert.equal(renderMarkdown("# Title\n\n- a\n- b"),
    "<h3>Title</h3><ul><li>a</li><li>b</li></ul>");
  assert.equal(renderMarkdown("plain **bold**"),
    "<p>plain <strong>bold</strong></p>");
  assert.equal(renderMarkdown(""), "");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css,
    /\.msg \.body blockquote \{ margin: 0 0 var\(--paragraph-gap\);/);
  assert.match(css,
    /border-inline-start: 2px solid var\(--border-strong\);/);
  assert.match(css,
    /\.msg \.body blockquote:last-child \{ margin-bottom: 0; \}/);
  assert.match(app, /Round 204: blockquotes/);
  assert.match(app, /scene === "blockquote"/);
  assert.match(app, /headings-slash\|blockquote\|table\|emphasis\|tasklist|divider|autolink|nestedlist|footnote|reflink|linkdest|codespan|codefence|indentcode`/);
  assert.match(shots,
    /"headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=blockquote/);
  assert.match(checks,
    /blockquote rendering did not fail/);
});
