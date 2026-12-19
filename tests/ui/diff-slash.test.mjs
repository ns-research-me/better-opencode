/* Round 118 diff by typing: finding one file in a multi-file
 * diff meant scrolling the pane by eye, because /diff refused
 * every argument (round 104) and the file chips were inert
 * labels. Now /diff [show|hide|<file>] jumps to that file's
 * section in the diff already shown (chips are jump buttons
 * too), bare still toggles, ambiguous/unknown names refuse
 * (unknown unrepeated) and open nothing, and jumping is
 * display only. Parser exercised for real by extracting it;
 * wiring is static contract; the DEMO scene exercises the
 * real handler in check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM — missing
 * webkit2gtk/gtk). Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const html = read("ui/index.html");
const css = read("ui/styles.css");
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("function parseDiffSlash"),
  app.indexOf("/* Jump to one file's section"));
const parse = new Function(helperSrc + "\nreturn parseDiffSlash;")();
const FILES = ["src/main.rs", "src/parser.rs", "tests/parser_test.rs"];

test("bare toggles; show/hide are explicit", () => {
  assert.deepEqual(parse("", FILES), { action: "toggle" });
  assert.deepEqual(parse("   ", FILES), { action: "toggle" });
  assert.deepEqual(parse(null, FILES), { action: "toggle" });
  for (const word of ["show", "open", "on", "SHOW"]) {
    assert.deepEqual(parse(word, FILES), { action: "show" });
  }
  for (const word of ["hide", "close", "off", "Hide"]) {
    assert.deepEqual(parse(word, FILES), { action: "hide" });
  }
  /* Show/hide work with no diff yet (empty pane). */
  assert.deepEqual(parse("show", []), { action: "show" });
});

test("exact path, basename and unique substring jump", () => {
  assert.deepEqual(parse("src/parser.rs", FILES),
    { action: "jump", file: "src/parser.rs" });
  assert.deepEqual(parse("SRC/PARSER.RS", FILES),
    { action: "jump", file: "src/parser.rs" });
  assert.deepEqual(parse("main.rs", FILES),
    { action: "jump", file: "src/main.rs" });
  assert.deepEqual(parse("parser_test", FILES),
    { action: "jump", file: "tests/parser_test.rs" });
  assert.deepEqual(parse("tests/", FILES),
    { action: "jump", file: "tests/parser_test.rs" });
});

test("exact path wins over the show/hide keywords", () => {
  assert.deepEqual(parse("show", ["show", "src/main.rs"]),
    { action: "jump", file: "show" });
  assert.deepEqual(parse("hide", ["docs/hide"]),
    { action: "hide" });
});

test("ambiguous name lists matches and jumps nowhere", () => {
  const err = parse("parser", FILES).error;
  assert.match(err, /matches 2 files in the diff/);
  assert.match(err, /src\/parser\.rs, tests\/parser_test\.rs/);
  assert.match(err, /nothing was opened or changed/);
  const many = parse("rs",
    Array.from({ length: 9 }, (_, i) => "src/f" + i + ".rs")).error;
  assert.match(many, /matches 9 files/);
  assert.match(many, /…/);
});

test("unknown name refuses unrepeated, names the diff", () => {
  const err = parse("secret-key.rs", FILES).error;
  assert.match(err, /No file in the current diff matches/);
  assert.match(err, /not repeated here, in case it was a key/);
  assert.ok(!err.includes("secret-key"), "argument must not be echoed");
  assert.match(err, /In the diff: src\/main\.rs/);
  assert.match(err, /nothing was opened or changed/i);
});

test("no diff yet and over-long argument refuse, open nothing", () => {
  const err = parse("src/parser.rs", []).error;
  assert.match(err, /No diff to jump in yet/);
  assert.match(err, /Nothing was opened/);
  const long = parse("x".repeat(501), FILES).error;
  assert.match(long, /501 characters; keep it under 500/);
  assert.ok(!long.includes("xxxx"), "argument must not be echoed");
});

test("chips jump, heads are tagged, jump marks and scrolls", () => {
  assert.match(app, /chip\.addEventListener\("click", \(\) => jumpToDiffFile\(f\)\)/);
  assert.match(app, /row\.dataset\.diffFile = text;/);
  assert.match(app, /function jumpToDiffFile\(file\) \{/);
  assert.match(app, /diff-jump-target/);
  assert.match(app, /Display only; no file was changed/);
  assert.match(app, /DEMO: mock diff/);
  /* A diff without diff --git headers still gets a head;
   * /dev/null never becomes a file. */
  assert.match(app, /line\.slice\(6\) !== "\/dev\/null"/);
  assert.match(css, /\.diff-jump-target \{/);
  assert.match(css, /\.diff-file-chip:hover/);
});

test("slash case, palette, Settings docs and DEMO scene listed", () => {
  assert.match(app, /case "diff": \{/);
  assert.match(app, /runDiffSlash\(rest\);/);
  assert.match(app, /already open/);
  assert.match(app, /already hidden/);
  /* /diff left the round-104 guard (/terminal in round 119;
   * two remain after round 120). */
  /* Round 121: the round-104 guard is gone entirely (/undo /redo were last). */
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
  assert.match(app, /"Jump to file in diff\\u2026", "\/diff <file>"/);
  assert.match(app, /input\.value = "\/diff ";/);
  assert.match(app,
    /diff: "Diff pane \\u2014 bare toggles; status, show, hide, toggle, or a file name to jump to it \(display only, works mid-turn\)"/);
  assert.match(html,
    /<kbd>\/diff \[status\|show\|hide\|toggle\|file\]<\/kbd>/);
  assert.match(html, /already loaded<\/strong>/);
  assert.match(html, /no file is changed/);
  assert.doesNotMatch(html,
    /take no argument \(<kbd>\/undo<\/kbd> <kbd>\/redo<\/kbd> <kbd>\/diff<\/kbd>/);
  assert.match(app, /scene === "diff-slash"/);
  assert.match(app, /runBuiltinSlash\("\/diff src\/parser\.rs"\)/);
  assert.match(shots, /"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
