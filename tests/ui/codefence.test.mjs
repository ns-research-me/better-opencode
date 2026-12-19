/* Round 215 longer and tilde
 * code fences: only a line of
 * exactly three backticks plus
 * one word toggled a block, so
 * the four-backtick fence models
 * emit around an example that
 * itself holds a triple-backtick
 * block closed at the inner
 * fence and spilled the rest as
 * prose, a tilde fence never
 * opened, an indented fence
 * never opened, and an info
 * string with attributes never
 * opened. Now an opening fence
 * is up to three leading spaces,
 * a run of three or more
 * backticks or tildes and an
 * optional info string (first
 * word is the language label);
 * it closes only at a run of
 * the same character at least
 * as long with nothing after
 * it, so a shorter run, the
 * other character, or a closing
 * line carrying a language stays
 * content. Content lines lose
 * up to the opening indent.
 * Honest scope: a backtick
 * fence whose info holds a
 * backtick is not a fence (a
 * tilde fence's info may hold
 * backticks), four or more
 * leading spaces or a tab is
 * not a fence (indented code
 * blocks were not parsed then;
 * round 216), a
 * fence in a quote, list item
 * or table cell is not parsed,
 * an unclosed fence runs to
 * the end of the reply, and a
 * definition or reference
 * inside any fence never
 * counts. Display only: stored
 * text/Copy/model payload
 * unchanged, raw HTML escaped
 * inside the block, own prompts
 * plain text, streaming plain
 * until completion, rendering
 * answers nothing. Renderer
 * exercised directly; wiring is
 * static contract; the DEMO
 * scene exercises the real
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

test("four-backtick fence holds an inner triple block", () => {
  const html = renderMarkdown(
    "````md\n```js\nconst x = 1;\n```\n````\nafter");
  assert.deepEqual(pres(html),
    ["```js\nconst x = 1;\n```"]);
  assert.ok(html.includes("<span>md</span>"));
  assert.ok(html.includes("<p>after</p>"));
});

test("tilde fence opens and holds backticks", () => {
  const html = renderMarkdown(
    "~~~js\nconst x = `y`;\n~~~\nafter");
  assert.deepEqual(pres(html), ["const x = `y`;"]);
  assert.ok(html.includes("<span>js</span>"));
  assert.ok(html.includes("<p>after</p>"));
});

test("closing run may be longer, never shorter", () => {
  assert.deepEqual(pres(renderMarkdown(
    "```\ncode\n`````\nafter")), ["code"]);
  assert.deepEqual(pres(renderMarkdown(
    "`````\n````\n`````")), ["````"]);
  assert.deepEqual(pres(renderMarkdown(
    "~~~~\n~~~\n~~~~")), ["~~~"]);
});

test("the other character does not close", () => {
  assert.deepEqual(pres(renderMarkdown(
    "```\n~~~\n```")), ["~~~"]);
  assert.deepEqual(pres(renderMarkdown(
    "~~~\n```\n~~~")), ["```"]);
});

test("a closing line with a language stays content", () => {
  const html = renderMarkdown(
    "```js\ncode\n```js\nmore\n```\nafter");
  assert.deepEqual(pres(html),
    ["code\n```js\nmore"]);
  assert.ok(html.includes("<p>after</p>"));
  assert.deepEqual(pres(renderMarkdown(
    "~~~\ncode\n~~~ js\n~~~")),
    ["code\n~~~ js"]);
});

test("info string attributes keep the first word", () => {
  const html = renderMarkdown(
    "```js title=\"x\" linenums\ncode\n```");
  assert.ok(html.includes("<span>js</span>"));
  assert.ok(!html.includes("title="));
  assert.deepEqual(pres(html), ["code"]);
  assert.ok(renderMarkdown("``` js\ncode\n```")
    .includes("<span>js</span>"));
  assert.ok(renderMarkdown("~~~\ncode\n~~~")
    .includes("<span>code</span>"));
});

test("indented fence opens, content dedents", () => {
  const html = renderMarkdown(
    "  ```js\n  code\n   indented\n plain\n  ```");
  assert.deepEqual(pres(html),
    ["code\n indented\nplain"]);
  assert.deepEqual(pres(renderMarkdown(
    " ```\ncode\n   ```")), ["code"]);
});

test("four spaces or a tab is not a fence", () => {
  /* Round 216: it is an indented code block
   * instead, so the fence line is code content
   * under the plain "code" label, never a fence
   * with a language. */
  for (const src of ["    ```js\ncode",
      "\t```js\ncode", "    ~~~\ncode"]) {
    const html = renderMarkdown(src);
    assert.ok(html.includes("<span>code</span>"), src);
    assert.ok(!html.includes("<span>js</span>"), src);
    assert.ok(html.includes("<p>code</p>"), src);
  }
});

test("backtick in backtick info is not a fence", () => {
  const html = renderMarkdown("```a`b\ntext");
  assert.ok(!html.includes("code-wrap"));
  assert.ok(html.includes("```a`b"));
  /* A tilde fence's info may hold backticks. */
  assert.deepEqual(pres(renderMarkdown(
    "~~~a`b\ncode\n~~~")), ["code"]);
});

test("unclosed fence runs to the end, HTML escaped", () => {
  const html = renderMarkdown(
    "before\n\n~~~js\n<script>alert(1)</script>");
  assert.deepEqual(pres(html),
    ["&lt;script&gt;alert(1)&lt;/script&gt;"]);
  assert.ok(!html.includes("<script>"));
  assert.ok(html.includes("<p>before</p>"));
});

test("emphasis, links and headings stay literal inside", () => {
  const html = renderMarkdown(
    "````\n# head\n*em* https://example.com\n````");
  assert.deepEqual(pres(html),
    ["# head\n*em* https://example.com"]);
  assert.ok(!html.includes("<em>"));
  assert.ok(!html.includes("<a "));
  assert.ok(!html.includes("<h3>"));
});

test("a definition inside a longer fence does not count", () => {
  const html = renderMarkdown(
    "````\n[docs]: https://example.com\n```\n````\n" +
    "[docs]");
  assert.deepEqual(pres(html),
    ["[docs]: https://example.com\n```"]);
  assert.ok(html.includes("<p>[docs]</p>"));
  assert.ok(!html.includes("<a "));
  const real = renderMarkdown(
    "[docs]\n\n[docs]: https://example.com/docs");
  assert.ok(real.includes(
    'href="https://example.com/docs"'));
});

test("a footnote definition inside a tilde fence stays", () => {
  const html = renderMarkdown(
    "~~~\n[^1]: in code\n~~~\nRef[^1].");
  assert.deepEqual(pres(html), ["[^1]: in code"]);
  assert.ok(!html.includes("md-footnotes"));
  const real = renderMarkdown(
    "~~~\n[^1]: in code\n~~~\nRef[^1].\n\n[^1]: real");
  assert.ok(real.includes("md-footnotes"));
  assert.ok(real.includes("real"));
});

test("a fence line ends a table", () => {
  const html = renderMarkdown(
    "| a |\n| --- |\n| 1 |\n~~~js\ncode\n~~~");
  assert.ok(html.includes("<table"));
  assert.deepEqual(pres(html), ["code"]);
  assert.ok(!html.includes("<td>~~~js</td>"));
});

test("a fence in a quote or list item is not parsed", () => {
  const quoted = renderMarkdown("> ```js\n> code");
  assert.ok(quoted.includes("<blockquote>"));
  assert.ok(!quoted.includes("code-wrap"));
  const listed = renderMarkdown("- ```js\n- code");
  assert.ok(!listed.includes("code-wrap"));
});

test("existing triple-backtick rendering is unchanged", () => {
  const html = renderMarkdown(
    "```js\nconst x = `y`;\n```\n\nplain *em*");
  assert.deepEqual(pres(html), ["const x = `y`;"]);
  assert.ok(html.includes("<span>js</span>"));
  assert.ok(html.includes("<p>plain <em>em</em></p>"));
  assert.equal(renderMarkdown(""), "");
  assert.equal(renderMarkdown("`code`"),
    "<p><code>code</code></p>");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css, /\.code-wrap pre \{/);
  assert.match(app,
    /Round 215: longer and tilde code fences/);
  assert.match(app, /scene === "codefence"/);
  assert.match(app,
    /divider\|autolink\|nestedlist\|footnote\|reflink\|linkdest\|codespan\|codefence|indentcode`/);
  assert.match(shots,
    /"divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=codefence/);
});
