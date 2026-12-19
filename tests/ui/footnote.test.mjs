/* Round 211 footnotes:
 * "claim[^1]" with a "[^1]: source"
 * definition line in an assistant
 * reply rendered both literally, so
 * the citations models emit read as
 * punctuation. Now a reference to a
 * defined id renders a superscript
 * number (first-reference order,
 * repeats keep their number) linking
 * to a footnote section at the end of
 * the reply, each note linking back
 * to its first reference, anchor ids
 * unique per render. Honest scope:
 * ids are 1-64 chars of letters,
 * digits, "-" and "_"; definitions
 * are single-line, up to three
 * leading spaces, non-empty text;
 * undefined references and
 * unreferenced, duplicate (first
 * wins) and empty definitions stay
 * literal where written; definitions
 * or references in fenced code or a
 * code span, references in link text
 * and definitions in a quote or list
 * item are not parsed; continuation
 * lines are ordinary lines. Display
 * only: stored text/Copy/model
 * payload unchanged, raw HTML
 * escaped, own prompts plain text,
 * streaming plain until completion,
 * rendering answers nothing.
 * Renderer exercised directly;
 * wiring is static contract; the
 * DEMO scene exercises the real
 * renderMessage and computed
 * footnote size/rule in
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
const fresh = (text) => {
  renderMarkdown._fnSeq = 0;
  return renderMarkdown(text);
};

test("a reference and definition render a footnote", () => {
  assert.equal(
    fresh("Claim[^a].\n\n[^a]: The source."),
    '<p>Claim<sup class="md-fn-ref">' +
    '<a id="fnref-1-1-1" href="#fn-1-1" ' +
    'aria-label="Footnote 1">1</a></sup>.</p>' +
    '<section class="md-footnotes"><ol>' +
    '<li id="fn-1-1">The source. ' +
    '<a class="md-fn-back" href="#fnref-1-1-1" ' +
    'aria-label="Back to reference 1">Back</a></li>' +
    "</ol></section>");
});

test("numbering follows first reference, not definition", () => {
  const html = fresh(
    "One[^b] two[^a].\n\n[^a]: A note.\n[^b]: B note.");
  assert.ok(html.indexOf("B note.") < html.indexOf("A note."));
  assert.ok(html.includes('aria-label="Footnote 1">1</a>'));
  assert.ok(html.includes('aria-label="Footnote 2">2</a>'));
});

test("a definition may precede its reference", () => {
  const html = fresh("[^a]: Early note.\n\nClaim[^a].");
  assert.ok(html.startsWith("<p>Claim"));
  assert.ok(html.includes("Early note."));
  assert.ok(!html.includes("[^a]:"));
});

test("repeated references keep their number", () => {
  const html = fresh("A[^x] B[^x] C[^x].\n\n[^x]: Note.");
  assert.equal(html.split('class="md-fn-ref"').length - 1, 3);
  assert.ok(html.includes('id="fnref-1-1-3"'));
  assert.equal(html.split("<li id=").length - 1, 1);
  assert.ok(html.includes('href="#fnref-1-1-1"'));
});

test("anchor ids are unique per render", () => {
  renderMarkdown._fnSeq = 0;
  const one = renderMarkdown("A[^x].\n\n[^x]: Note.");
  const two = renderMarkdown("A[^x].\n\n[^x]: Note.");
  assert.ok(one.includes('id="fn-1-1"'));
  assert.ok(two.includes('id="fn-2-1"'));
  assert.ok(two.includes('href="#fn-2-1"'));
});

test("an undefined reference stays literal", () => {
  assert.equal(fresh("Missing[^nope] here."),
    "<p>Missing[^nope] here.</p>");
});

test("an unreferenced definition stays literal", () => {
  assert.equal(fresh("[^unused]: Never cited."),
    "<p>[^unused]: Never cited.</p>");
});

test("a duplicate definition stays literal, first wins", () => {
  const html = fresh(
    "Ref[^a].\n\n[^a]: First.\n[^a]: Second.");
  assert.ok(html.includes("<p>[^a]: Second.</p>"));
  assert.ok(html.includes('<li id="fn-1-1">First.'));
});

test("an empty definition stays literal", () => {
  const html = fresh("Ref[^a].\n\n[^a]:");
  assert.ok(html.includes("[^a]:"));
  assert.ok(!html.includes("md-footnotes"));
});

test("invalid ids stay literal", () => {
  const html = fresh(
    "Bad[^a b] and [^a.b] and [^].\n\n[^a]: Note.");
  assert.ok(html.includes("[^a b]"));
  assert.ok(html.includes("[^a.b]"));
  assert.ok(html.includes("[^]"));
  const long = "x".repeat(65);
  assert.ok(fresh("Ref[^" + long + "].\n\n[^" + long + "]: N.")
    .includes("[^" + long + "]"));
});

test("coded and quoted footnotes are not parsed", () => {
  assert.ok(fresh("`code[^a]` here.\n\n[^a]: Note.")
    .includes("<code>code[^a]</code>"));
  const fenced = fresh("```\n[^a]: in code\n```\nRef[^a].");
  assert.ok(fenced.includes("[^a]: in code"));
  assert.ok(!fenced.includes("md-footnotes"));
  const quoted = fresh("> [^a]: quoted\n\nRef[^a].");
  assert.ok(quoted.includes("[^a]: quoted"));
  assert.ok(!quoted.includes("md-footnotes"));
});

test("inline formatting and links work in note text", () => {
  const html = fresh(
    "Ref[^a].\n\n[^a]: **Bold** `code` " +
    "https://example.com/notes");
  assert.ok(html.includes("<strong>Bold</strong>"));
  assert.ok(html.includes("<code>code</code>"));
  assert.ok(html.includes(
    '<a href="https://example.com/notes"'));
});

test("references work in lists, quotes and emphasis", () => {
  const html = fresh(
    "- item[^a]\n\n> quoted[^b]\n\n**bold[^a]**\n\n" +
    "[^a]: A.\n[^b]: B.");
  assert.equal(html.split('class="md-fn-ref"').length - 1, 3);
  assert.ok(html.includes("<strong>bold<sup"));
});

test("raw HTML stays escaped in notes", () => {
  const html = fresh(
    "Ref[^a].\n\n[^a]: <script>alert(1)</script>");
  assert.ok(html.includes("&lt;script&gt;"));
  assert.ok(!html.includes("<script>"));
});

test("existing rendering is unchanged without footnotes", () => {
  assert.equal(fresh("plain *em* text"),
    "<p>plain <em>em</em> text</p>");
  assert.equal(fresh(""), "");
  assert.equal(fresh("[docs](https://example.com)"),
    '<p><a href="https://example.com" ' +
    'target="_blank" rel="noreferrer">docs</a></p>');
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css, /\.msg \.body sup\.md-fn-ref/);
  assert.match(css, /\.msg \.body \.md-footnotes/);
  assert.match(css, /border-top: 1px solid var\(--border\)/);
  assert.match(app, /Round 211: footnotes/);
  assert.match(app, /scene === "footnote"/);
  assert.match(app,
    /divider\|autolink\|nestedlist\|footnote|reflink|linkdest|codespan|codefence|indentcode`/);
  assert.match(shots,
    /"divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=footnote/);
});
