/* Round 205 tables: a table in an
 * assistant reply rendered as literal
 * pipe paragraphs, one per line. Now
 * a header line holding an unescaped
 * pipe and at least one non-empty
 * cell, followed by a delimiter row
 * whose cells are each at least
 * three hyphens with optional
 * alignment colons and whose count
 * matches the header exactly, forms
 * one table: consecutive pipe lines
 * are body rows, short rows pad with
 * empty cells, long rows truncate,
 * "\|" is a literal pipe, and inline
 * code, bold and http(s) links work
 * in cells. Honest scope: a
 * mismatched or two-hyphen
 * delimiter, or no delimiter at
 * all, stays literal paragraphs; a
 * table inside a quote, list or
 * fenced code is not parsed; a pipe
 * inside inline code still splits
 * the cell unless escaped; raw HTML
 * stays escaped; a header with no
 * body rows renders the header
 * alone; your own prompts are plain
 * text so pipes there stay literal.
 * Display only: the stored text,
 * what Copy copies and what is sent
 * to a model are unchanged, and
 * streaming text stays plain until
 * the reply completes. Renderer
 * exercised directly; wiring is
 * static contract; the DEMO scene
 * exercises the real renderMessage
 * and computed border/padding/
 * alignment/overflow in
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

test("header plus delimiter forms one table", () => {
  assert.equal(
    renderMarkdown("| a | b |\n| --- | --- |\n| 1 | 2 |"),
    '<div class="md-table-wrap">' +
    '<table class="md-table"><thead><tr>' +
    '<th scope="col">a</th><th scope="col">b</th>' +
    "</tr></thead><tbody><tr>" +
    "<td>1</td><td>2</td></tr></tbody></table></div>");
  assert.match(renderMarkdown("a | b\n--- | ---\n1 | 2"),
    /<td>1<\/td><td>2<\/td>/);
  assert.match(renderMarkdown("  | a |\n  | --- |\n  | 1 |"),
    /<td>1<\/td>/);
  assert.match(renderMarkdown("| a |\n---\n| 1 |"),
    /<td>1<\/td>/);
});

test("alignment colons are honoured per column", () => {
  const html = renderMarkdown(
    "| a | b | c | d |\n" +
    "| :--- | :---: | ---: | --- |\n" +
    "| 1 | 2 | 3 | 4 |");
  assert.match(html,
    /<th scope="col" class="md-align-left">a<\/th>/);
  assert.match(html,
    /<th scope="col" class="md-align-center">b<\/th>/);
  assert.match(html,
    /<th scope="col" class="md-align-right">c<\/th>/);
  assert.match(html, /<th scope="col">d<\/th>/);
  assert.match(html, /<td class="md-align-right">3<\/td>/);
});

test("short rows pad, long rows truncate", () => {
  assert.match(
    renderMarkdown("| a | b |\n| --- | --- |\n| 1 |"),
    /<td>1<\/td><td><\/td>/);
  const html = renderMarkdown(
    "| a | b |\n| --- | --- |\n| 1 | 2 | 3 |");
  assert.match(html, /<td>1<\/td><td>2<\/td><\/tr>/);
  assert.ok(!html.includes("<td>3</td>"));
});

test("no matching delimiter stays literal", () => {
  for (const src of [
    "| a | b |\n| --- |",
    "| a | b |\n| -- | -- |",
    "| a | b |\n| --- | --- | --- |",
    "a | b\nnext line",
    "a \\| b\n---",
    "|  |  |\n| --- | --- |",
    "    | a |\n    | --- |",
  ]) {
    assert.ok(!renderMarkdown(src).includes("<table"),
      src);
  }
  assert.equal(renderMarkdown("plain | pipe"),
    "<p>plain | pipe</p>");
});

test("inline formatting and escaped pipes in cells", () => {
  const html = renderMarkdown(
    "| **bold** | `code` |\n| --- | --- |\n" +
    "| [x](https://example.com) | beta \\| gamma |");
  assert.match(html, /<strong>bold<\/strong>/);
  assert.match(html, /<code>code<\/code>/);
  assert.match(html,
    /<a href="https:\/\/example\.com"/);
  assert.match(html, /<td>beta \| gamma<\/td>/);
  assert.ok(!renderMarkdown(
    "| a |\n| --- |\n| [y](javascript:evil) |")
    .includes("href="));
});

test("raw HTML in cells stays escaped", () => {
  const html = renderMarkdown(
    "| <script>x</script> |\n| --- |\n" +
    '| <img src=x onerror="e"> |');
  assert.match(html, /&lt;script&gt;x&lt;\/script&gt;/);
  assert.ok(!html.includes("<script>"));
  assert.ok(!html.includes("<img"));
});

test("tables inside quote, list or fence stay literal", () => {
  assert.ok(!renderMarkdown("> | a |\n> | --- |")
    .includes("<table"));
  assert.ok(!renderMarkdown("- a | b\n--- | ---")
    .includes("<table"));
  const fenced = renderMarkdown(
    "```\n| a |\n| --- |\n```");
  assert.match(fenced, /<pre>\| a \|\n\| --- \|<\/pre>/);
  assert.ok(!fenced.includes("<table"));
});

test("table boundaries and header-only table", () => {
  assert.equal(
    renderMarkdown(
      "before\n\n| a |\n| --- |\n| 1 |\n\nafter"),
    "<p>before</p>" +
    '<div class="md-table-wrap">' +
    '<table class="md-table"><thead><tr>' +
    '<th scope="col">a</th></tr></thead>' +
    "<tbody><tr><td>1</td></tr></tbody>" +
    "</table></div><p>after</p>");
  const headOnly = renderMarkdown("| a |\n| --- |");
  assert.match(headOnly, /<thead>/);
  assert.ok(!headOnly.includes("<tbody>"));
  assert.match(
    renderMarkdown("| a | b |\n| --- | --- |\n# Head | x"),
    /<\/table><\/div><h3>Head \| x<\/h3>/);
  assert.match(
    renderMarkdown("| a |\n| --- |\n| 1 |\nplain"),
    /<\/table><\/div><p>plain<\/p>/);
});

test("existing rendering is unchanged around tables", () => {
  assert.equal(renderMarkdown("> quoted"),
    "<blockquote><p>quoted</p></blockquote>");
  assert.equal(renderMarkdown("# Title\n\n- a\n- b"),
    "<h3>Title</h3><ul><li>a</li><li>b</li></ul>");
  assert.equal(renderMarkdown(""), "");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css,
    /\.msg \.body \.md-table-wrap \{ overflow-x: auto;/);
  assert.match(css,
    /\.msg \.body table\.md-table th \{ background: var\(--panel\);/);
  assert.match(css,
    /\.msg \.body table\.md-table \.md-align-right \{ text-align: right; \}/);
  assert.match(app, /Round 205: tables/);
  assert.match(app, /scene === "table"/);
  assert.match(app, /headings-slash\|blockquote\|table\|emphasis\|tasklist|divider|autolink|nestedlist|footnote|reflink|linkdest|codespan|codefence|indentcode`/);
  assert.match(shots,
    /"headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=table/);
  assert.match(checks,
    /table rendering did not fail/);
});
