/* Round 214 multi-backtick code
 * spans: only a single-backtick
 * span rendered whole — the
 * double-backtick form models
 * emit when the code itself
 * contains a backtick broke into
 * stray backticks around two
 * wrong spans. Now a run of
 * backticks opens a span and
 * the next run of exactly the
 * same length closes it, so
 * shorter or longer runs inside
 * are content; one leading and
 * trailing space is stripped
 * when both are present and the
 * content is not all spaces. An
 * escaped single backtick is
 * literal text instead of
 * starting a span (the round
 * 206 limit), a backslash before
 * a multi-backtick run stays
 * literal and the run still
 * opens, and a backslash inside
 * a span is content. Honest
 * scope: a span does not cross
 * lines, an unclosed run stays
 * literal (a shorter pair inside
 * it can still code), and a line
 * starting with three backticks
 * is still a fenced block, so a
 * triple span only renders
 * mid-line. A label or footnote
 * marker inside a span never
 * counts as a reference.
 * Display only: stored
 * text/Copy/model payload
 * unchanged, raw HTML escaped
 * inside the span, own prompts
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

test("double-backtick span holds a single backtick", () => {
  assert.equal(
    renderMarkdown("Use ``a `b` c`` here"),
    "<p>Use <code>a `b` c</code> here</p>");
  assert.equal(renderMarkdown("`` ` ``"),
    "<p><code>`</code></p>");
});

test("triple span mid-line holds a double run", () => {
  assert.equal(
    renderMarkdown("x ```a `` b``` y"),
    "<p>x <code>a `` b</code> y</p>");
  assert.ok(renderMarkdown("``a```b``")
    .includes("<code>a```b</code>"));
  assert.ok(renderMarkdown("`a``b`")
    .includes("<code>a``b</code>"));
});

test("one padding space stripped, all-space kept", () => {
  assert.equal(renderMarkdown("a `` b `` c"),
    "<p>a <code>b</code> c</p>");
  assert.ok(renderMarkdown("``  padded  ``")
    .includes("<code> padded </code>"));
  assert.ok(renderMarkdown("`` ``")
    .includes("<code> </code>"));
});

test("escaped single backtick is literal", () => {
  assert.equal(renderMarkdown("\\`not code\\`"),
    "<p>`not code`</p>");
  assert.ok(renderMarkdown("\\\\`code`")
    .includes("\\\\<code>code</code>"));
});

test("backslash before a multi run stays literal", () => {
  assert.equal(renderMarkdown("\\``x``"),
    "<p>\\<code>x</code></p>");
  assert.ok(renderMarkdown("`a \\` b`")
    .includes("<code>a \\</code> b`"));
});

test("unclosed run literal, inner pair still codes", () => {
  assert.equal(
    renderMarkdown("``unclosed `b` end"),
    "<p>``unclosed <code>b</code> end</p>");
  assert.equal(renderMarkdown("``unclosed"),
    "<p>``unclosed</p>");
});

test("emphasis, links and HTML stay literal inside", () => {
  const html = renderMarkdown(
    "``*em* https://example.com <script>``");
  assert.ok(html.includes(
    "<code>*em* https://example.com " +
    "&lt;script&gt;</code>"));
  assert.ok(!html.includes("<em>"));
  assert.ok(!html.includes("<a "));
  assert.ok(!html.includes("<script>"));
});

test("emphasis wraps a span, span works in link text", () => {
  assert.ok(renderMarkdown("**``a `b` ``**")
    .includes(
      "<strong><code>a `b` </code></strong>"));
  assert.ok(renderMarkdown(
    "[``x``](https://example.com)")
    .includes("<code>x</code></a>"));
});

test("a span in a link destination refuses the form", () => {
  const html = renderMarkdown(
    "[x](https://example.com/``code``)");
  assert.ok(html.includes("[x]("));
  assert.ok(!html.includes(">x</a>"));
  assert.ok(html.includes("<code>code</code>"));
});

test("a label inside a span does not consume its definition", () => {
  const html = renderMarkdown(
    "``a ` [docs] ` b``\n\n" +
    "[docs]: https://example.com/docs");
  assert.ok(html.includes(
    "<code>a ` [docs] ` b</code>"));
  assert.ok(html.includes("[docs]:"));
  const real = renderMarkdown(
    "[docs] and ``code``\n\n" +
    "[docs]: https://example.com/docs");
  assert.equal(
    real.split('href="https://example.com/docs"')
      .length - 1, 1);
});

test("a footnote marker inside a span is not a reference", () => {
  const html = renderMarkdown(
    "``[^1]``\n\n[^1]: note");
  assert.ok(html.includes("[^1]: note"));
  assert.ok(!html.includes("md-footnotes"));
  const real = renderMarkdown(
    "claim[^1] ``code``\n\n[^1]: note");
  assert.ok(real.includes("md-footnotes"));
});

test("spans work in lists, quotes, headings, tables", () => {
  const html = renderMarkdown(
    "## head ``a `b` ``\n\n" +
    "- item ``a `b` ``\n\n" +
    "> quoted ``a `b` ``\n\n" +
    "| ``a `b` `` | c |\n" +
    "| --- | --- |\n| 1 | 2 |");
  assert.equal(
    html.split("<code>a `b` </code>").length - 1, 4);
});

test("a span does not cross lines", () => {
  assert.equal(renderMarkdown("``a\nb``"),
    "<p>``a</p><p>b``</p>");
});

test("line-start triple backticks stay a fence", () => {
  const html = renderMarkdown(
    "```js\nconst x = `y`;\n```");
  assert.ok(html.includes('class="code-wrap"'));
  assert.ok(html.includes("const x = `y`;"));
  assert.ok(!html.includes("<code>"));
});

test("existing single-span rendering is unchanged", () => {
  assert.equal(renderMarkdown("`code` and ``code``"),
    "<p><code>code</code> and " +
    "<code>code</code></p>");
  assert.equal(renderMarkdown("plain *em* text"),
    "<p>plain <em>em</em> text</p>");
  assert.equal(renderMarkdown(""), "");
});

test("many unmatched runs stay literal and fast", () => {
  const line = Array.from({ length: 200 },
    (_, i) => "`".repeat(i + 1) + " x").join(" ");
  const html = renderMarkdown(line);
  assert.ok(!html.includes("<code>"));
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css,
    /\.msg \.body code \{ font-family: var\(--mono\);/);
  assert.match(app,
    /Round 214: multi-backtick code spans/);
  assert.match(app, /scene === "codespan"/);
  assert.match(app,
    /divider\|autolink\|nestedlist\|footnote\|reflink\|linkdest\|codespan\|codefence|indentcode`/);
  assert.match(shots,
    /"divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=codespan/);
});
