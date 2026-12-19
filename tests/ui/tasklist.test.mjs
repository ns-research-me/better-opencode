/* Round 207 task list items:
 * "- [ ]" / "- [x]" in an
 * assistant reply rendered their
 * brackets as literal text. Now
 * a bullet item starting "[ ]",
 * "[x]" or "[X]" plus a
 * space/tab (or nothing) renders
 * a disabled checkbox in the
 * bullet gutter, checked with
 * muted text for x/X, inline
 * formatting works in the item
 * text, and task and plain
 * items mix in one list.
 * Honest scope: unordered only
 * (numbered stays literal),
 * "[y]", "[]", "[  ]" and
 * "[x]no-space" stay literal, a
 * marker mid-item or inside a
 * quote, table cell or fenced
 * code is not parsed, and
 * (round 210) an indented
 * task item nests. The checkbox
 * is disabled on purpose:
 * display only, clicking
 * toggles nothing, it is not
 * the app task list, stored
 * text/Copy/model payload are
 * unchanged, raw HTML stays
 * escaped, your own prompts are
 * plain text, and streaming
 * stays plain until completion.
 * Renderer exercised directly;
 * wiring is static contract; the
 * DEMO scene exercises the real
 * renderMessage and computed
 * list-style/muted colour/
 * checkbox state in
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

const open = (body) =>
  '<ul><li class="md-task">' +
  '<input type="checkbox" disabled ' +
  'aria-label="Not done">' + body + "</li></ul>";
const done = (body) =>
  '<ul><li class="md-task">' +
  '<input type="checkbox" disabled checked ' +
  'aria-label="Done">' +
  '<span class="md-task-done">' + body +
  "</span></li></ul>";

test("open and done items render disabled checkboxes", () => {
  assert.equal(renderMarkdown("- [ ] open item"),
    open("open item"));
  assert.equal(renderMarkdown("- [x] done item"),
    done("done item"));
  assert.equal(renderMarkdown("- [X] capital"),
    done("capital"));
});

test("star bullets and empty items work", () => {
  assert.equal(renderMarkdown("* [ ] star"),
    open("star"));
  assert.equal(renderMarkdown("- [ ]"), open(""));
  assert.equal(renderMarkdown("- [x]"),
    '<ul><li class="md-task">' +
    '<input type="checkbox" disabled checked ' +
    'aria-label="Done"></li></ul>');
});

test("extra spaces and tabs after the marker", () => {
  assert.equal(renderMarkdown("- [ ]  two spaces"),
    open("two spaces"));
  assert.equal(renderMarkdown("- [ ]\ttabbed"),
    open("tabbed"));
});

test("inline formatting works in item text", () => {
  assert.equal(
    renderMarkdown("- [ ] **bold** *em* ~~gone~~ `code`"),
    open("<strong>bold</strong> <em>em</em> " +
      "<del>gone</del> <code>code</code>"));
  assert.equal(
    renderMarkdown("- [x] [docs](https://example.com)"),
    done('<a href="https://example.com" ' +
      'target="_blank" rel="noreferrer">docs</a>'));
});

test("task and plain items mix in one list", () => {
  assert.equal(
    renderMarkdown("- plain\n- [ ] task\n- [x] done\n- last"),
    "<ul><li>plain</li>" +
    '<li class="md-task">' +
    '<input type="checkbox" disabled ' +
    'aria-label="Not done">task</li>' +
    '<li class="md-task">' +
    '<input type="checkbox" disabled checked ' +
    'aria-label="Done">' +
    '<span class="md-task-done">done</span></li>' +
    "<li>last</li></ul>");
});

test("non-markers stay literal", () => {
  assert.equal(
    renderMarkdown("- [y] no\n- [] no\n- [  ] no"),
    "<ul><li>[y] no</li><li>[] no</li>" +
    "<li>[  ] no</li></ul>");
  assert.equal(renderMarkdown("- [x]no-space"),
    "<ul><li>[x]no-space</li></ul>");
  assert.equal(renderMarkdown("- mid [ ] marker"),
    "<ul><li>mid [ ] marker</li></ul>");
  assert.equal(renderMarkdown("[ ] not a list"),
    "<p>[ ] not a list</p>");
});

test("numbered markers stay literal", () => {
  assert.equal(renderMarkdown("1. [ ] numbered"),
    "<ol><li>[ ] numbered</li></ol>");
  assert.equal(renderMarkdown("2) [x] numbered"),
    "<ol><li>[x] numbered</li></ol>");
});

test("markers in quotes, tables and code stay literal", () => {
  assert.ok(!renderMarkdown("> - [ ] quoted")
    .includes('type="checkbox"'));
  assert.ok(!renderMarkdown(
    "| task |\n| --- |\n| - [ ] cell |")
    .includes('type="checkbox"'));
  assert.ok(!renderMarkdown("```\n- [ ] in code\n```")
    .includes('type="checkbox"'));
});

test("an indented task item nests (round 210)", () => {
  assert.equal(
    renderMarkdown("- [ ] top\n  - [x] nested"),
    "<ul>" +
    '<li class="md-task">' +
    '<input type="checkbox" disabled ' +
    'aria-label="Not done">top<ul>' +
    '<li class="md-task">' +
    '<input type="checkbox" disabled checked ' +
    'aria-label="Done">' +
    '<span class="md-task-done">nested</span></li>' +
    "</ul></li></ul>");
});

test("raw HTML stays escaped, bad links stay literal", () => {
  assert.equal(
    renderMarkdown("- [ ] <script>alert(1)</script>"),
    open("&lt;script&gt;alert(1)" +
      "&lt;/script&gt;"));
  assert.ok(!renderMarkdown(
    "- [ ] [y](javascript:evil)").includes("href="));
});

test("existing rendering is unchanged around tasks", () => {
  assert.equal(renderMarkdown("- a\n- b"),
    "<ul><li>a</li><li>b</li></ul>");
  assert.equal(renderMarkdown("# Title\n\n- [ ] task"),
    "<h3>Title</h3>" + open("task"));
  assert.equal(renderMarkdown(""), "");
});

test("CSS, DEMO scene and screenshot wiring", () => {
  assert.match(css,
    /\.msg \.body li\.md-task \{ list-style: none; \}/);
  assert.match(css, /accent-color: var\(--accent\);/);
  assert.match(css,
    /\.msg \.body \.md-task-done \{ color: var\(--muted\); \}/);
  assert.match(app, /Round 207: task list items/);
  assert.match(app, /scene === "tasklist"/);
  assert.match(app,
    /headings-slash\|blockquote\|table\|emphasis\|tasklist|divider|autolink|nestedlist|footnote|reflink|linkdest|codespan|codefence|indentcode`/);
  assert.match(shots,
    /"blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=tasklist/);
  assert.match(checks,
    /tasklist rendering did not fail/);
});
