/* Round 212 reference-style links:
 * "[the docs][docs]" with a
 * "[docs]: https://…" definition
 * line in an assistant reply
 * rendered both literally; only
 * inline "[text](url)" linked. Now
 * the full "[text][label]",
 * collapsed "[label][]" and
 * shortcut "[label]" forms render
 * the same link an inline link
 * renders, definitions may sit
 * before or after references,
 * labels match case-insensitively
 * with internal whitespace
 * collapsed, and an optional
 * quoted title becomes the link
 * title. Honest scope: labels are
 * 1-64 chars starting with a letter
 * or digit, then letters, digits,
 * spaces and "._-/:#+"; only
 * http(s) destinations link;
 * undefined references and
 * unreferenced, duplicate (first
 * wins) and invalid definitions
 * stay literal where written;
 * definitions or references in
 * fenced code or a code span,
 * references in link text,
 * definitions in a quote or list
 * item, images, next-line
 * destinations/titles and nested
 * brackets in link text are not
 * parsed. Display only: stored
 * text/Copy/model payload
 * unchanged, raw HTML escaped,
 * own prompts plain text,
 * streaming plain until
 * completion, rendering answers
 * nothing. Renderer exercised
 * directly; wiring is static
 * contract; the DEMO scene
 * exercises the real renderMessage
 * and computed link colour/wrapping
 * in check-ui.mjs. UI-only: no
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

test("full, collapsed and shortcut forms link", () => {
  assert.equal(
    renderMarkdown(
      "See [the docs][docs], [spec][] and [blog].\n\n" +
      "[docs]: https://example.com/docs \"Docs title\"\n" +
      "[spec]: <https://example.com/spec>\n" +
      "[blog]: https://example.com/blog 'Blog'"),
    '<p>See <a href="https://example.com/docs" ' +
    'title="Docs title" target="_blank" ' +
    'rel="noreferrer">the docs</a>, ' +
    '<a href="https://example.com/spec" ' +
    'target="_blank" rel="noreferrer">spec</a> and ' +
    '<a href="https://example.com/blog" title="Blog" ' +
    'target="_blank" rel="noreferrer">blog</a>.</p>');
});

test("a definition may precede its reference", () => {
  const html = renderMarkdown(
    "[docs]: https://example.com\n\nEarly [docs].");
  assert.ok(html.startsWith("<p>Early"));
  assert.ok(!html.includes("[docs]:"));
});

test("labels match case-insensitively, whitespace collapsed", () => {
  const html = renderMarkdown(
    "[MDN Web Docs]: https://example.com/mdn\n\n" +
    "See [MDN  web   docs] and [the guide][ mdn web docs ].");
  assert.equal(html.split("<a ").length - 1, 2);
  assert.ok(html.includes(">MDN  web   docs</a>"));
});

test("an undefined reference stays literal", () => {
  assert.equal(renderMarkdown("Missing [x][nope] and [nope]."),
    "<p>Missing [x][nope] and [nope].</p>");
  const html = renderMarkdown(
    "[text][missing] but [docs] works\n\n" +
    "[docs]: https://example.com");
  assert.ok(html.includes("[text][missing]"));
  assert.ok(html.includes(">docs</a>"));
});

test("an unreferenced definition stays literal", () => {
  const html = renderMarkdown(
    "[unused]: https://example.com/unused");
  assert.ok(html.includes("[unused]:"));
  assert.ok(html.includes("https://example.com/unused"));
});

test("a duplicate definition stays literal, first wins", () => {
  const html = renderMarkdown(
    "Ref [a][x].\n\n[x]: https://example.com/first\n" +
    "[x]: https://example.com/second\n[x]: javascript:evil");
  assert.ok(html.includes('href="https://example.com/first"'));
  assert.ok(html.includes(
    "<p>[x]: https://example.com/second</p>"));
  assert.ok(html.includes("<p>[x]: javascript:evil</p>"));
});

test("only http(s) destinations link", () => {
  for (const dest of ["javascript:alert(1)", "data:text/html,x",
      "mailto:a@example.com", "/relative/path", "ftp://example.com"]) {
    const html = renderMarkdown(
      "Bad [a][x].\n\n[x]: " + dest);
    assert.ok(!html.includes('href="' + dest), dest);
    assert.ok(html.includes("[a][x]"), dest);
  }
});

test("invalid definitions stay literal", () => {
  const junk = renderMarkdown(
    "[a][x]\n\n[x]: https://example.com junk");
  assert.ok(junk.includes("[a][x]"));
  const indented = renderMarkdown(
    "[a][x]\n\n    [x]: https://example.com");
  assert.ok(indented.includes("[a][x]"));
  const longUrl = renderMarkdown(
    "[a][x]\n\n[x]: https://example.com/" + "a".repeat(2100));
  assert.ok(longUrl.includes("[a][x]"));
  const longTitle = renderMarkdown(
    "[a][x]\n\n[x]: https://example.com \"" +
    "t".repeat(600) + "\"");
  assert.ok(longTitle.includes("[a][x]"));
  const longLabel = "x".repeat(65);
  assert.ok(renderMarkdown(
    "[a][" + longLabel + "]\n\n[" + longLabel +
    "]: https://example.com").includes("[a][" + longLabel + "]"));
});

test("coded and quoted definitions are not parsed", () => {
  assert.ok(renderMarkdown(
    "`[docs]` code.\n\n[docs]: https://example.com")
    .includes("<code>[docs]</code>"));
  const fenced = renderMarkdown(
    "```\n[docs]: https://example.com\n```\nRef [docs].");
  assert.ok(fenced.includes("[docs]: https://example.com"));
  assert.ok(fenced.includes("Ref [docs]."));
  const quoted = renderMarkdown(
    "> [docs]: https://example.com\n\nRef [docs].");
  assert.ok(quoted.includes("[docs]:"));
  assert.ok(quoted.includes("Ref [docs]."));
});

test("images and escaped brackets stay literal", () => {
  const html = renderMarkdown(
    "![alt][img] and ![img][] and \\[docs].\n\n" +
    "[img]: https://example.com/i.png\n" +
    "[docs]: https://example.com");
  assert.ok(html.includes("![alt][img]"));
  assert.ok(html.includes("![img][]"));
  assert.ok(html.includes("\\[docs]"));
  assert.ok(!html.includes(">alt</a>"));
  assert.ok(html.includes("[img]:"));
});

test("emphasis and code work in link text", () => {
  const html = renderMarkdown(
    "[*em text*][docs] and **[docs]** and " +
    "[`code`][docs]\n\n[docs]: https://example.com");
  assert.ok(html.includes("<em>em text</em></a>"));
  assert.ok(html.includes("<strong><a "));
  assert.ok(html.includes("<code>code</code></a>"));
  assert.ok(!html.includes("\uE000"));
});

test("references work in lists, quotes, headings, tables", () => {
  const html = renderMarkdown(
    "## See [docs]\n\n- item [docs]\n\n> quoted [docs]\n\n" +
    "| [docs] | b |\n| --- | --- |\n| 1 | 2 |\n\n" +
    "[docs]: https://example.com");
  assert.equal(html.split('href="https://example.com"').length - 1, 4);
});

test("a task marker is not a shortcut reference", () => {
  const html = renderMarkdown(
    "- [x] task done\n\n[x]: https://example.com/x");
  assert.ok(html.includes('type="checkbox" disabled checked'));
  assert.ok(html.includes("[x]:"));
});

test("url and title are escaped", () => {
  const html = renderMarkdown(
    "[a][x]\n\n[x]: https://example.com/?a=1&b=2 " +
    "\"T & <script>\"");
  assert.ok(html.includes(
    'href="https://example.com/?a=1&amp;b=2"'));
  assert.ok(html.includes(
    'title="T &amp; &lt;script&gt;"'));
  assert.ok(!html.includes("<script>"));
});

test("footnotes and reference links coexist", () => {
  renderMarkdown._fnSeq = 0;
  const html = renderMarkdown(
    "Claim[^a] see [docs].\n\n" +
    "[^a]: Note with [docs] inside.\n" +
    "[docs]: https://example.com");
  assert.ok(html.includes('class="md-fn-ref"'));
  assert.equal(
    html.split('href="https://example.com"').length - 1, 2);
});

test("existing rendering is unchanged without definitions", () => {
  assert.equal(renderMarkdown("plain *em* [bracket] text"),
    "<p>plain <em>em</em> [bracket] text</p>");
  assert.equal(renderMarkdown(""),
    "");
  assert.equal(
    renderMarkdown("[docs](https://example.com)"),
    '<p><a href="https://example.com" ' +
    'target="_blank" rel="noreferrer">docs</a></p>');
  assert.equal(
    renderMarkdown("[docs](javascript:evil)"),
    "<p>[docs](javascript:evil)</p>");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css, /\.msg \.body a \{ color: var\(--accent\);/);
  assert.match(css, /overflow-wrap: anywhere/);
  assert.match(app, /Round 212: reference-style links/);
  assert.match(app, /scene === "reflink"/);
  assert.match(app,
    /divider\|autolink\|nestedlist\|footnote\|reflink\|linkdest\|codespan\|codefence|indentcode`/);
  assert.match(shots,
    /"divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=reflink/);
});
