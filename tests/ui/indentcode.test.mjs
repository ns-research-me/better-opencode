/* Round 216 indented code
 * blocks: a code block indented
 * four spaces rendered as a
 * paragraph with its leading
 * spaces collapsed by the
 * browser, so line structure
 * and alignment were lost. Now
 * a line indented at least four
 * spaces, or starting with a
 * tab, at the reply start or
 * after a blank line opens an
 * indented code block in the
 * same code surface as a fence
 * (existing colour/font, "code"
 * label, Copy and line numbers
 * the same): exactly four
 * spaces (or the one tab) are
 * stripped, extra indent kept,
 * blank lines between indented
 * lines stay inside as empty
 * lines, and the block ends at
 * the first non-blank line that
 * is not indented. Honest
 * scope: the blank line (or
 * reply start) is required, so
 * an indented line directly
 * under a paragraph, heading,
 * list item, quote or fence
 * stays what it was and
 * indented code inside a list
 * item or quote is not parsed;
 * mixed space-then-tab indent
 * is not code; an indented list
 * marker, heading, quote or
 * rule after a blank line is
 * code content; a definition
 * or reference inside an
 * indented block never counts.
 * Display only: stored text,
 * Copy (rendered code, prefix
 * stripped) and model payload
 * unchanged, raw HTML escaped
 * inside, own prompts plain
 * text, streaming plain until
 * completion, rendering answers
 * nothing. Renderer exercised
 * directly; wiring is static
 * contract; the DEMO scene
 * exercises the real
 * renderMessage and computed
 * code font/background in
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
const pres = (html) =>
  [...html.matchAll(/<pre>([\s\S]*?)<\/pre>/g)]
    .map((m) => m[1]);

test("four-space block after a blank line is code", () => {
  const html = renderMarkdown(
    "Intro:\n\n    const x = 1;\n" +
    "    const y = 2;\n\nDone.");
  assert.deepEqual(pres(html),
    ["const x = 1;\nconst y = 2;"]);
  assert.ok(html.includes("<span>code</span>"));
  assert.ok(html.includes("<p>Intro:</p>"));
  assert.ok(html.includes("<p>Done.</p>"));
});

test("a block at the reply start is code", () => {
  assert.deepEqual(
    pres(renderMarkdown("    first line")),
    ["first line"]);
});

test("extra indent beyond four spaces is kept", () => {
  assert.deepEqual(pres(renderMarkdown(
    "    outer\n        inner\n      mid")),
    ["outer\n    inner\n  mid"]);
});

test("a leading tab opens, one tab stripped", () => {
  assert.deepEqual(pres(renderMarkdown(
    "\tconst x = 1;\n\t\tindented")),
    ["const x = 1;\n\tindented"]);
  /* Tab and space lines mix in one block. */
  assert.deepEqual(pres(renderMarkdown(
    "    spaces\n\ttab")),
    ["spaces\ntab"]);
});

test("interior blank lines stay, trailing do not", () => {
  assert.deepEqual(pres(renderMarkdown(
    "    one\n\n\n    two\n\n\npara")),
    ["one\n\n\ntwo"]);
  const html = renderMarkdown(
    "    one\n\n\npara");
  assert.deepEqual(pres(html), ["one"]);
  assert.ok(html.includes("<p>para</p>"));
});

test("the blank line before is required", () => {
  for (const src of ["para\n    not code",
      "# Head\n    not code",
      "---\n    not code",
      "```\ncode\n```\n    not code"]) {
    assert.ok(!renderMarkdown(src)
      .includes("<pre>not code</pre>"), src);
  }
  assert.equal(renderMarkdown("para\n    not code"),
    "<p>para</p><p>    not code</p>");
});

test("three spaces or mixed indent is not code", () => {
  for (const src of ["   three", "  \tmixed",
      " \ttwo", "  code"]) {
    assert.ok(!renderMarkdown(src)
      .includes("code-wrap"), src);
  }
});

test("an indented nested list item stays a list", () => {
  const html = renderMarkdown("- a\n    - nested");
  assert.ok(html.includes("<li>nested</li>"));
  assert.ok(!html.includes("code-wrap"));
});

test("indented markers after a blank line are code", () => {
  assert.deepEqual(pres(renderMarkdown(
    "- a\n\n    - not a list")),
    ["- not a list"]);
  assert.deepEqual(pres(renderMarkdown(
    "    # not a heading")), ["# not a heading"]);
  assert.deepEqual(pres(renderMarkdown(
    "    > not a quote")), ["&gt; not a quote"]);
  assert.deepEqual(pres(renderMarkdown(
    "    ---")), ["---"]);
  assert.deepEqual(pres(renderMarkdown(
    "    1. not numbered")), ["1. not numbered"]);
});

test("emphasis, links and HTML stay literal inside", () => {
  const html = renderMarkdown(
    "    *em* https://example.com\n" +
    "    <script>alert(1)</script>");
  assert.deepEqual(pres(html),
    ["*em* https://example.com\n" +
     "&lt;script&gt;alert(1)&lt;/script&gt;"]);
  assert.ok(!html.includes("<em>"));
  assert.ok(!html.includes("<a "));
  assert.ok(!html.includes("<script>"));
});

test("a definition inside indented code does not count", () => {
  const html = renderMarkdown(
    "[docs]\n\n    [docs]: https://example.com");
  assert.deepEqual(pres(html),
    ["[docs]: https://example.com"]);
  assert.ok(html.includes("<p>[docs]</p>"));
  assert.ok(!html.includes("<a "));
  /* A reference only inside indented code does
   * not consume a real definition either. */
  const refOnly = renderMarkdown(
    "    [docs]\n\n[docs]: https://example.com");
  /* The definition stays literal where written
   * (its URL autolinks as written, as an
   * unreferenced definition already did); no
   * link carries the label as its text. */
  assert.ok(refOnly.includes("[docs]:"));
  assert.ok(!refOnly.includes(">docs</a>"));
});

test("a footnote definition inside indented code stays", () => {
  const html = renderMarkdown(
    "Ref[^1].\n\n    [^1]: in code");
  assert.deepEqual(pres(html), ["[^1]: in code"]);
  assert.ok(!html.includes("md-footnotes"));
  const real = renderMarkdown(
    "    [^1]: in code\n\nRef[^1].\n\n[^1]: real");
  assert.ok(real.includes("md-footnotes"));
  assert.ok(real.includes("real"));
});

test("indented lines inside a fence stay fence content", () => {
  const html = renderMarkdown(
    "```\n    in fence\n```\n\n    after blank");
  assert.deepEqual(pres(html),
    ["    in fence", "after blank"]);
});

test("a fence line indented four is code content", () => {
  const html = renderMarkdown("    ```js\ncode");
  assert.deepEqual(pres(html), ["```js"]);
  assert.ok(html.includes("<span>code</span>"));
  assert.ok(html.includes("<p>code</p>"));
});

test("quote and table neighbours are unchanged", () => {
  const quoted = renderMarkdown(
    "> quote\n>\n>     not code");
  assert.ok(quoted.includes("<blockquote>"));
  assert.ok(!quoted.includes("code-wrap"));
  const table = renderMarkdown(
    "| a |\n| --- |\n| 1 |\n\n    code after");
  assert.ok(table.includes("<table"));
  assert.deepEqual(pres(table), ["code after"]);
});

test("two blocks separated by prose stay two", () => {
  assert.deepEqual(pres(renderMarkdown(
    "    one\n\nmiddle\n\n    two")),
    ["one", "two"]);
});

test("existing fenced rendering is unchanged", () => {
  const html = renderMarkdown(
    "```js\nconst x = 1;\n```\n\nplain *em*");
  assert.deepEqual(pres(html), ["const x = 1;"]);
  assert.ok(html.includes("<span>js</span>"));
  assert.ok(html.includes("<p>plain <em>em</em></p>"));
  assert.equal(renderMarkdown(""), "");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css, /\.code-wrap pre \{/);
  assert.match(app,
    /Round 216: indented code blocks/);
  assert.match(app, /scene === "indentcode"/);
  assert.match(app,
    /divider\|autolink\|nestedlist\|footnote\|reflink\|linkdest\|codespan\|codefence\|indentcode`/);
  assert.match(shots,
    /"divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=indentcode/);
});
