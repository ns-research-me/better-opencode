/* Round 213 inline link destinations:
 * only the bare "[text](https://…)"
 * form linked — a quoted title, an
 * angle-bracket destination and
 * padding inside the parentheses
 * rendered literally, and a
 * destination with balanced
 * parentheses (the Wikipedia
 * "…/Foo_(bar)" form) was
 * truncated at the first ")",
 * leaving a broken href and a
 * stray ")". Now all of those
 * render the same link a bare
 * inline link renders (new tab,
 * noreferrer, existing accent
 * colour, scheme any case), a
 * single- or double-quoted title
 * becomes the link title (empty
 * renders no title attribute),
 * and one level of balanced
 * parentheses may sit anywhere
 * in a bare destination, more
 * than once. Honest scope:
 * http(s) destinations only
 * (javascript:/data:/mailto:/
 * relative/empty stay literal,
 * though a bare http(s) URL
 * inside a form that stays
 * literal may still autolink as
 * written); a parenthesised
 * title, nested parentheses
 * beyond one level, an
 * unbalanced or escaped
 * parenthesis in a bare
 * destination, a space inside
 * an angle destination, a
 * next-line destination/title,
 * a code span inside the
 * destination or title and
 * nested brackets in link text
 * are not parsed; images are
 * still not rendered or fetched
 * (no <img>), the alt text
 * linking as it already did. A
 * label or footnote marker
 * inside a destination or title
 * never counts as a reference.
 * Display only: stored
 * text/Copy/model payload
 * unchanged, raw HTML escaped
 * (title too), own prompts
 * plain text, streaming plain
 * until completion, rendering
 * answers nothing. Renderer
 * exercised directly; wiring is
 * static contract; the DEMO
 * scene exercises the real
 * renderMessage and computed
 * link colour/wrapping in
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

test("double- and single-quoted titles link", () => {
  assert.equal(
    renderMarkdown(
      "[docs](https://example.com/docs \"Docs title\")"),
    '<p><a href="https://example.com/docs" ' +
    'title="Docs title" target="_blank" ' +
    'rel="noreferrer">docs</a></p>');
  assert.ok(renderMarkdown(
    "[docs](https://example.com/docs 'Docs title')")
    .includes('title="Docs title"'));
});

test("angle-bracket destination, with and without title", () => {
  assert.equal(
    renderMarkdown("[spec](<https://example.com/spec>)"),
    '<p><a href="https://example.com/spec" ' +
    'target="_blank" rel="noreferrer">spec</a></p>');
  assert.ok(renderMarkdown(
    "[spec](<https://example.com/spec> \"Spec\")")
    .includes('title="Spec"'));
  assert.ok(renderMarkdown(
    "[spec](<https://example.com/a_(b)>)")
    .includes('href="https://example.com/a_(b)"'));
});

test("balanced parentheses are not truncated", () => {
  assert.equal(
    renderMarkdown(
      "[wiki](https://en.wikipedia.org/wiki/Foo_(bar)) end"),
    '<p><a href="https://en.wikipedia.org/wiki/Foo_(bar)" ' +
    'target="_blank" rel="noreferrer">wiki</a> end</p>');
  assert.ok(renderMarkdown(
    "[x](https://example.com/a_(b)_c_(d) \"T\")")
    .includes(
      'href="https://example.com/a_(b)_c_(d)" title="T"'));
});

test("padding and scheme case", () => {
  assert.ok(renderMarkdown(
    "[pad](  https://example.com  \"T\"  )")
    .includes('href="https://example.com" title="T"'));
  assert.ok(renderMarkdown(
    "[x](HTTPS://EXAMPLE.COM/Path)")
    .includes('href="HTTPS://EXAMPLE.COM/Path"'));
});

test("non-http destinations stay literal", () => {
  const html = renderMarkdown(
    "[a](javascript:evil \"t\") [b](data:text/html,x) " +
    "[c](mailto:a@example.com) [d](/relative \"t\") [e]()");
  assert.ok(!html.includes("<a "));
  assert.ok(html.includes("[a](javascript:evil"));
  assert.ok(html.includes("[d](/relative"));
});

test("parenthesised title and nested parens not parsed", () => {
  const paren = renderMarkdown(
    "[x](https://example.com (paren title))");
  assert.ok(paren.includes("[x]("));
  assert.ok(!paren.includes('title="paren title"'));
  const nested = renderMarkdown(
    "[x](https://example.com/a_((b)))");
  assert.ok(nested.includes("[x]("));
  assert.ok(!nested.includes(">x</a>"));
  const unbalanced = renderMarkdown(
    "[x](https://example.com/a_(b)");
  assert.ok(!unbalanced.includes(">x</a>"));
});

test("space in angle destination and next-line title", () => {
  assert.ok(!renderMarkdown(
    "[x](<https://example.com/a b>)").includes("<a "));
  const nextLine = renderMarkdown(
    "[x](https://example.com\n\"title\")");
  assert.ok(!nextLine.includes('title="title"'));
});

test("title and url are escaped, never double-escaped", () => {
  const html = renderMarkdown(
    "[x](https://example.com/?a=1&b=2 \"T & <script>\")");
  assert.ok(html.includes(
    'href="https://example.com/?a=1&amp;b=2"'));
  assert.ok(html.includes(
    'title="T &amp; &lt;script&gt;"'));
  assert.ok(!html.includes("&amp;amp;"));
  assert.ok(!html.includes("<script>"));
});

test("empty title renders no title attribute", () => {
  const html = renderMarkdown(
    "[x](https://example.com \"\")");
  assert.ok(html.includes(">x</a>"));
  assert.ok(!html.includes("title="));
});

test("emphasis and code work in link text", () => {
  const html = renderMarkdown(
    "[*em* `code`](https://example.com \"t\") and " +
    "**[bold](https://example.com \"t\")**");
  assert.ok(html.includes("<em>em</em> <code>code</code></a>"));
  assert.ok(html.includes("<strong><a "));
  assert.ok(!html.includes("\uE000"));
});

test("a code span in destination or title refuses the form", () => {
  assert.ok(!renderMarkdown(
    "[x](https://example.com/`code`)")
    .includes(">x</a>"));
  assert.ok(!renderMarkdown(
    "[x](https://example.com \"a `code` title\")")
    .includes(">x</a>"));
  assert.ok(renderMarkdown(
    "[x](https://example.com \"a \\* b\")")
    .includes('title="a * b"'));
});

test("a label inside a title does not consume its definition", () => {
  const html = renderMarkdown(
    "[x](https://example.com \"see [docs]\")\n\n" +
    "[docs]: https://example.com/docs");
  assert.ok(html.includes('title="see [docs]"'));
  assert.ok(html.includes("[docs]:"));
  const real = renderMarkdown(
    "[docs] and [x](https://example.com \"t\")\n\n" +
    "[docs]: https://example.com/docs");
  assert.equal(
    real.split('href="https://example.com/docs"').length - 1, 1);
});

test("a footnote marker inside a title is not a reference", () => {
  const html = renderMarkdown(
    "[x](https://example.com \"note [^1]\")\n\n[^1]: source");
  assert.ok(html.includes("[^1]: source"));
  assert.ok(!html.includes("md-footnotes"));
  const real = renderMarkdown(
    "claim[^1] [x](https://example.com \"t\")\n\n[^1]: source");
  assert.ok(real.includes("md-footnotes"));
});

test("images are still not rendered or fetched", () => {
  const html = renderMarkdown(
    "![alt](https://example.com/i.png \"Img\")");
  assert.ok(!html.includes("<img"));
  assert.ok(html.startsWith("<p>!"));
});

test("titled links work in lists, quotes, headings, tables", () => {
  const html = renderMarkdown(
    "## See [a](https://example.com \"t\")\n\n" +
    "- item [a](https://example.com \"t\")\n\n" +
    "> quoted [a](https://example.com \"t\")\n\n" +
    "| [a](https://example.com \"t\") | b |\n" +
    "| --- | --- |\n| 1 | 2 |");
  assert.equal(
    html.split('title="t"').length - 1, 4);
});

test("existing bare rendering is unchanged", () => {
  assert.equal(
    renderMarkdown("[docs](https://example.com)"),
    '<p><a href="https://example.com" ' +
    'target="_blank" rel="noreferrer">docs</a></p>');
  assert.equal(renderMarkdown("plain *em* text"),
    "<p>plain <em>em</em> text</p>");
  assert.equal(renderMarkdown(""), "");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css,
    /\.msg \.body a \{ color: var\(--accent\);/);
  assert.match(css, /overflow-wrap: anywhere;/);
  assert.match(app, /Round 213: inline link destinations/);
  assert.match(app, /scene === "linkdest"/);
  assert.match(app,
    /divider\|autolink\|nestedlist\|footnote\|reflink\|linkdest\|codespan\|codefence|indentcode`/);
  assert.match(shots,
    /"divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=linkdest/);
});
