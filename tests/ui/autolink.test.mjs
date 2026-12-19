/* Round 209 autolinks: a bare
 * "https://…" and the angle
 * form "<https://…>" in an
 * assistant reply rendered as
 * literal text — only a
 * Markdown link was clickable,
 * so the PR, issue and docs
 * URLs models paste bare could
 * not be opened. Now both
 * render the same link a
 * Markdown link renders (new
 * tab, noreferrer, existing
 * accent colour, long URLs
 * wrap). Bare form: http/https
 * only, at the start or after
 * whitespace, a bracket, a
 * quote or an emphasis run,
 * dotted host / localhost /
 * IPv6 literal, optional
 * userinfo, valid port;
 * sentence punctuation glued
 * to the end stays outside,
 * balanced brackets stay in.
 * Honest scope: www, ftp,
 * mailto, bare email, relative
 * paths and a host with no dot
 * stay literal, as does a URL
 * in code or Markdown link
 * text, and image syntax is
 * still not parsed. Display
 * only: stored text/Copy/model
 * payload unchanged, raw HTML
 * escaped, your own prompts
 * are plain text, streaming
 * stays plain until
 * completion, and following a
 * link is a click. Renderer
 * exercised directly; wiring
 * is static contract; the DEMO
 * scene exercises the real
 * renderMessage and computed
 * overflow-wrap in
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

const link = (url) => '<a href="' + url +
  '" target="_blank" rel="noreferrer">' + url + "</a>";

test("a bare URL renders a link", () => {
  assert.equal(
    renderMarkdown("See https://example.com/docs now."),
    "<p>See " + link("https://example.com/docs") +
    " now.</p>");
  assert.equal(renderMarkdown("https://example.com"),
    "<p>" + link("https://example.com") + "</p>");
  assert.equal(
    renderMarkdown("a https://one.example.com " +
      "b https://two.example.com c"),
    "<p>a " + link("https://one.example.com") +
    " b " + link("https://two.example.com") + " c</p>");
});

test("sentence punctuation stays outside the link", () => {
  for (const tail of [".", ",", "!", "?", ":", ";",
      "...", ".)", "!", "'"]) {
    const html = renderMarkdown(
      "See https://example.com/docs" + tail + " done");
    assert.ok(html.includes(
      link("https://example.com/docs")),
      "tail " + tail + ": " + html);
  }
  assert.equal(
    renderMarkdown("(see https://example.com/a)"),
    "<p>(see " + link("https://example.com/a") + ")</p>");
  assert.equal(
    renderMarkdown("'https://example.com' quoted"),
    "<p>&#39;" + link("https://example.com") +
    "&#39; quoted</p>");
});

test("balanced brackets and query strings stay in", () => {
  assert.equal(
    renderMarkdown("https://example.com/a_(b) end"),
    "<p>" + link("https://example.com/a_(b)") + " end</p>");
  assert.equal(
    renderMarkdown("(https://example.com/a_(b))"),
    "<p>(" + link("https://example.com/a_(b)") + ")</p>");
  assert.equal(
    renderMarkdown(
      "run http://localhost:3000/app?x=1&y=2 now"),
    "<p>run " +
    link("http://localhost:3000/app?x=1&amp;y=2") +
    " now</p>");
  assert.equal(
    renderMarkdown("https://example.com/a_b_c#frag!"),
    "<p>" + link("https://example.com/a_b_c#frag") +
    "!</p>");
});

test("the angle form keeps everything up to >", () => {
  assert.equal(
    renderMarkdown("<https://example.com/path.>"),
    "<p>" + link("https://example.com/path.") + "</p>");
  assert.equal(
    renderMarkdown("see <https://example.com/a_(b)>."),
    "<p>see " + link("https://example.com/a_(b)") +
    ".</p>");
  assert.ok(!renderMarkdown("<https://example>")
    .includes("<a "));
});

test("localhost, IPv6, userinfo and case work", () => {
  assert.equal(renderMarkdown("http://localhost:3000"),
    "<p>" + link("http://localhost:3000") + "</p>");
  assert.equal(renderMarkdown("http://[::1]:8080/x"),
    "<p>" + link("http://[::1]:8080/x") + "</p>");
  assert.equal(
    renderMarkdown("https://user@example.com/x"),
    "<p>" + link("https://user@example.com/x") + "</p>");
  assert.equal(renderMarkdown("HTTPS://EXAMPLE.COM/Path"),
    "<p>" + link("HTTPS://EXAMPLE.COM/Path") + "</p>");
});

test("emphasis can wrap a link, never rewrites it", () => {
  assert.equal(renderMarkdown("**https://example.com**"),
    "<p><strong>" + link("https://example.com") +
    "</strong></p>");
  assert.equal(
    renderMarkdown("_https://example.com/a_b_"),
    "<p><em>" + link("https://example.com/a_b") +
    "</em></p>");
  assert.equal(renderMarkdown("~~https://example.com~~"),
    "<p><del>" + link("https://example.com") +
    "</del></p>");
  assert.equal(
    renderMarkdown("*em https://example.com inside*"),
    "<p><em>em " + link("https://example.com") +
    " inside</em></p>");
});

test("other schemes and shapes stay literal", () => {
  for (const text of [
    "www.example.com",
    "ftp://example.com/file",
    "mailto:a@example.com",
    "mail a@example.com today",
    "https://example",
    "https://",
    "https://example.com:99999/x",
    "https://example.com:0/x",
    "xhttps://example.com",
    "see:https://example.com",
    "javascript:alert(1)",
    "/relative/path",
  ]) {
    assert.ok(!renderMarkdown(text).includes("<a "),
      text + ": " + renderMarkdown(text));
  }
});

test("code and link text are never re-linked", () => {
  assert.equal(renderMarkdown("`https://example.com`"),
    "<p><code>https://example.com</code></p>");
  assert.ok(!renderMarkdown(
    "```\nhttps://example.com\n```").includes("<a "));
  const html = renderMarkdown(
    "[https://example.com](https://other.example.com)");
  assert.equal(html.split("<a ").length, 2);
  assert.ok(html.includes(
    'href="https://other.example.com"'));
  assert.equal(
    renderMarkdown("[docs](https://example.com)"),
    "<p>" + '<a href="https://example.com" ' +
    'target="_blank" rel="noreferrer">docs</a></p>');
});

test("autolinks work where inline formatting works", () => {
  assert.equal(
    renderMarkdown("- item https://example.com/list"),
    "<ul><li>item " + link("https://example.com/list") +
    "</li></ul>");
  assert.equal(
    renderMarkdown("> quoted https://example.com/q"),
    "<blockquote><p>quoted " +
    link("https://example.com/q") +
    "</p></blockquote>");
  assert.ok(renderMarkdown(
    "| a |\n| --- |\n| https://example.com/cell |")
    .includes("<td>" +
      link("https://example.com/cell") + "</td>"));
  assert.equal(
    renderMarkdown("# See https://example.com"),
    "<h3>See " + link("https://example.com") + "</h3>");
});

test("raw HTML stays escaped around autolinks", () => {
  assert.equal(
    renderMarkdown("https://example.com/<script>"),
    "<p>" + link("https://example.com/") +
    "&lt;script&gt;</p>");
  assert.ok(!renderMarkdown(
    '<a href="https://example.com">x</a>')
    .includes("<a "));
});

test("image syntax is still not parsed", () => {
  const html = renderMarkdown(
    "![alt](https://example.com/i.png)");
  assert.ok(!html.includes("<img"));
  assert.ok(html.startsWith("<p>!"));
});

test("existing rendering is unchanged around autolinks", () => {
  assert.equal(renderMarkdown("plain *em* text"),
    "<p>plain <em>em</em> text</p>");
  assert.equal(renderMarkdown(""), "");
  assert.equal(renderMarkdown("snake_case_name"),
    "<p>snake_case_name</p>");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css,
    /\.msg \.body a \{ color: var\(--accent\);/);
  assert.match(css, /overflow-wrap: anywhere;/);
  assert.match(app, /Round 209: autolinks/);
  assert.match(app, /scene === "autolink"/);
  assert.match(app,
    /emphasis\|tasklist\|divider\|autolink|nestedlist|footnote|reflink|linkdest|codespan|codefence|indentcode`/);
  assert.match(shots,
    /"emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=autolink/);
  assert.match(checks,
    /autolink rendering did not fail/);
});
