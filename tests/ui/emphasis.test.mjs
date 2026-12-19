/* Round 206 italic and
 * strikethrough: "*text*",
 * "_text_" and "~~text~~" in an
 * assistant reply rendered as
 * literal asterisks, underscores
 * and tildes. Now they render
 * <em>/<del> (both together for
 * "***text***" / "___text___"),
 * nesting with bold, inside link
 * text and around a whole link or
 * code span. Delimiters must hug
 * their text, an underscore pair
 * inside a word never fires
 * (snake_case stays literal), a
 * single "~" is not
 * strikethrough, unclosed or
 * spaced delimiters stay literal,
 * and "\*", "\_", "\~", "\`"
 * outside code render the literal
 * character. Code spans and link
 * URLs are held aside while
 * emphasis runs, so code content
 * (bold and links included, which
 * the old replace chain rewrote
 * inside <code>) and URLs are
 * never rewritten. Honest limits:
 * emphasis does not span lines,
 * nesting the same delimiter
 * pairs the innermost span only,
 * a closing run shared by bold
 * and italic can mis-nest (the
 * browser repairs it), an escaped
 * backtick still starts a code
 * span, other backslash escapes
 * keep their backslash, raw HTML
 * stays escaped, and your own
 * prompts are plain text.
 * Display only: the stored text,
 * what Copy copies and what is
 * sent to a model are unchanged,
 * and streaming text stays plain
 * until the reply completes.
 * Renderer exercised directly;
 * wiring is static contract; the
 * DEMO scene exercises the real
 * renderMessage and computed
 * italic/line-through/muted
 * colour in check-ui.mjs.
 * UI-only: no core/CLI/shell
 * change (shell still uncompiled
 * on this VM — missing
 * webkit2gtk/gtk).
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

test("asterisk and underscore italic", () => {
  assert.equal(renderMarkdown("*italic*"),
    "<p><em>italic</em></p>");
  assert.equal(renderMarkdown("_italic_"),
    "<p><em>italic</em></p>");
  assert.equal(renderMarkdown("a *b c* d and _e f_ g"),
    "<p>a <em>b c</em> d and <em>e f</em> g</p>");
  assert.equal(renderMarkdown("(_paren_)"),
    "<p>(<em>paren</em>)</p>");
});

test("strikethrough needs a double tilde", () => {
  assert.equal(renderMarkdown("~~gone~~"),
    "<p><del>gone</del></p>");
  assert.equal(renderMarkdown("~single~"),
    "<p>~single~</p>");
  assert.equal(renderMarkdown("~~a~~ and ~~b~~"),
    "<p><del>a</del> and <del>b</del></p>");
});

test("triple delimiters render bold italic", () => {
  assert.equal(renderMarkdown("***both***"),
    "<p><strong><em>both</em></strong></p>");
  assert.equal(renderMarkdown("___both___"),
    "<p><strong><em>both</em></strong></p>");
});

test("bold, italic and strikethrough nest", () => {
  assert.equal(renderMarkdown("**bold *em* text**"),
    "<p><strong>bold <em>em</em> text</strong></p>");
  assert.equal(renderMarkdown("*em **bold** em*"),
    "<p><em>em <strong>bold</strong> em</em></p>");
  assert.equal(renderMarkdown("~~**x**~~ and **~~y~~**"),
    "<p><del><strong>x</strong></del> and " +
    "<strong><del>y</del></strong></p>");
  assert.equal(renderMarkdown("*a ~~b~~ c*"),
    "<p><em>a <del>b</del> c</em></p>");
});

test("delimiters must hug their text", () => {
  assert.equal(renderMarkdown("2 * 3 and 4 * 5"),
    "<p>2 * 3 and 4 * 5</p>");
  assert.equal(renderMarkdown("a * spaced * b"),
    "<p>a * spaced * b</p>");
  assert.equal(renderMarkdown("~~ spaced ~~"),
    "<p>~~ spaced ~~</p>");
  assert.equal(renderMarkdown("*unclosed and ~~unclosed"),
    "<p>*unclosed and ~~unclosed</p>");
});

test("intraword underscores stay literal", () => {
  assert.equal(renderMarkdown("snake_case_name"),
    "<p>snake_case_name</p>");
  assert.equal(renderMarkdown("a_b_c and file_name_here"),
    "<p>a_b_c and file_name_here</p>");
  /* Round 209: a bare URL is an autolink now;
   * its underscores still never italicise. */
  assert.equal(
    renderMarkdown("https://example.com/a_b_c"),
    '<p><a href="https://example.com/a_b_c" ' +
    'target="_blank" rel="noreferrer">' +
    "https://example.com/a_b_c</a></p>");
});

test("code spans are never rewritten", () => {
  assert.equal(
    renderMarkdown("`*not em* **not bold** ~~not del~~`"),
    "<p><code>*not em* **not bold** ~~not del~~</code></p>");
  assert.equal(
    renderMarkdown("`[x](https://example.com)`"),
    "<p><code>[x](https://example.com)</code></p>");
  assert.equal(renderMarkdown("*em `code` inside*"),
    "<p><em>em <code>code</code> inside</em></p>");
});

test("emphasis in and around links, URLs untouched", () => {
  assert.equal(
    renderMarkdown("[*em*](https://example.com/a_b)"),
    '<p><a href="https://example.com/a_b" ' +
    'target="_blank" rel="noreferrer">' +
    "<em>em</em></a></p>");
  assert.match(
    renderMarkdown("*[wrapped](https://example.com)*"),
    /^<p><em><a href="https:\/\/example\.com"/);
  assert.match(
    renderMarkdown("**[bold](https://example.com)**"),
    /^<p><strong><a href="https:\/\/example\.com"/);
  assert.ok(!renderMarkdown("[y](javascript:evil)")
    .includes("href="));
});

test("escaped delimiters render literally", () => {
  assert.equal(renderMarkdown("\\*literal\\*"),
    "<p>*literal*</p>");
  assert.equal(renderMarkdown("\\_x\\_ and \\~\\~y\\~\\~"),
    "<p>_x_ and ~~y~~</p>");
  assert.equal(renderMarkdown("a \\n b"),
    "<p>a \\n b</p>");
});

test("raw HTML stays escaped, limits hold", () => {
  assert.equal(renderMarkdown("<script>*x*</script>"),
    "<p>&lt;script&gt;<em>x</em>&lt;/script&gt;</p>");
  assert.equal(renderMarkdown("*a *b* c*"),
    "<p>*a <em>b</em> c*</p>");
  assert.equal(renderMarkdown("*one\ntwo*"),
    "<p>*one</p><p>two*</p>");
  assert.equal(renderMarkdown("> *quoted* and ~~struck~~"),
    "<blockquote><p><em>quoted</em> and " +
    "<del>struck</del></p></blockquote>");
  assert.match(
    renderMarkdown("| *a* |\n| --- |\n| ~~b~~ |"),
    /<th scope="col"><em>a<\/em><\/th>/);
});

test("existing rendering is unchanged around emphasis", () => {
  assert.equal(renderMarkdown("**bold**"),
    "<p><strong>bold</strong></p>");
  assert.equal(renderMarkdown("# Title\n\n- a\n- b"),
    "<h3>Title</h3><ul><li>a</li><li>b</li></ul>");
  assert.equal(renderMarkdown(""), "");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css,
    /\.msg \.body em \{ font-style: italic; \}/);
  assert.match(css,
    /\.msg \.body del \{ text-decoration: line-through; color: var\(--muted\); \}/);
  assert.match(app, /Round 206: italic and strikethrough/);
  assert.match(app, /scene === "emphasis"/);
  assert.match(app, /headings-slash\|blockquote\|table\|emphasis\|tasklist|divider|autolink|nestedlist|footnote|reflink|linkdest|codespan|codefence|indentcode`/);
  assert.match(shots,
    /"headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=emphasis/);
  assert.match(checks,
    /emphasis rendering did not fail/);
});
