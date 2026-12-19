/* Round 143 copy by typing: copying a named message was
 * its hover Copy button only (round 98); /copy reached
 * just the last reply and refused every argument, so
 * reaching reply 1 in a long transcript meant scrolling
 * to it and hunting the hover actions. Now /copy
 * [reply <n>|prompt <n>|status] copies that message
 * (bare = last reply, unchanged); reply numbers count
 * copyable replies only (error/empty/reasoning-only/
 * streaming steps excluded), prompt numbers are /jump's,
 * an image-only prompt refuses, a bare number refuses as
 * ambiguous, and status/numbered copies act mid-turn
 * while bare/last waits. Parser and status text
 * exercised for real; wiring is static contract; the
 * DEMO scene exercises the real handlers (clipboard
 * captured) in check-ui.mjs. UI-only; shell still
 * uncompiled on this VM (missing webkit2gtk/gtk), and no
 * shell change was needed.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const html = read("ui/index.html");
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("function parseCopySlash"),
  app.indexOf("async function runCopySlash"));
const make = new Function(helperSrc +
  "\nreturn { parseCopySlash, copyStatusText };");
const n = make();

test("bare, last and latest keep the last-reply shortcut", () => {
  for (const arg of ["", "   ", "last", "LATEST", "reply last",
                     "reply latest"]) {
    assert.deepEqual(n.parseCopySlash(arg),
      { action: "last-reply" }, arg);
  }
});

test("reply/prompt numbers and first/last name one message", () => {
  assert.deepEqual(n.parseCopySlash("reply 1"),
    { action: "reply", index: 1 });
  assert.deepEqual(n.parseCopySlash("REPLY 12"),
    { action: "reply", index: 12 });
  assert.deepEqual(n.parseCopySlash("reply first"),
    { action: "reply", index: 1 });
  assert.deepEqual(n.parseCopySlash("prompt 2"),
    { action: "prompt", index: 2 });
  assert.deepEqual(n.parseCopySlash("prompt first"),
    { action: "prompt", index: 1 });
  assert.deepEqual(n.parseCopySlash("prompt last"),
    { action: "prompt", index: "last" });
  assert.deepEqual(n.parseCopySlash("status"),
    { action: "status" });
});

test("bare numbers and unknown words refuse, unrepeated", () => {
  for (const arg of ["2", "0", "reply 0", "prompt 0",
                     "frobnicate-secret", "reply two",
                     "reply 2 please", "prompt", "reply",
                     "answer 1", "-1", "status please"]) {
    const err = n.parseCopySlash(arg).error;
    assert.ok(err, arg);
    assert.match(err,
      /Usage: \/copy \[reply <n>\|prompt <n>\|status\]/);
    assert.match(err, /Nothing was copied/);
    assert.ok(!err.includes("secret"),
      "words must not be echoed");
    assert.ok(!err.includes("frobnicate"),
      "words must not be echoed");
  }
});

test("status counts copyable replies and prompts honestly", () => {
  const text = n.copyStatusText(
    { replies: 3, prompts: 4, promptsWithText: 3 }, false);
  assert.match(text, /Copyable here: 3 replies and 4 prompts/);
  assert.match(text, /3 with text; an image-only prompt/);
  assert.match(text, /raw Markdown \(reasoning and error/);
  assert.match(text, /exactly as typed \(attached images/);
  assert.match(text, /reasoning-only or\s+still-streaming/);
  assert.ok(!text.includes("DEMO"));
  assert.match(n.copyStatusText(
    { replies: 1, prompts: 1, promptsWithText: 1 }, true),
    /1 reply and 1 prompt\./);
  assert.match(n.copyStatusText(
    { replies: 0, prompts: 0, promptsWithText: 0 }, true),
    /Nothing to copy yet/);
  assert.match(n.copyStatusText(
    { replies: 0, prompts: 0, promptsWithText: 0 }, true),
    /DEMO: mock transcript/);
});

test("run guards: numbering, empty, past-end, image-only", () => {
  const run = app.slice(app.indexOf("async function runCopySlash"),
    app.indexOf("\nfunction renderMessage(role"));
  /* Copyable replies only: error bubbles excluded by the
   * selector, empty/reasoning-only/streaming by the text
   * filter — the same rule as the missing Copy button. */
  assert.match(run, /\.msg\.assistant:not\(\.error\)/);
  assert.match(run,
    /filter\(\(el\) => \(el\.dataset\.content \|\| ""\)\.trim\(\)\)/);
  /* Prompt numbering is /jump's: rendered prompts with
   * ordinals, compaction summaries excluded. */
  assert.match(run, /\.msg\.user\[data-user-ordinal\]/);
  assert.match(run, /copyText\(last\.dataset\.content, "Last reply"\)/);
  assert.match(run, /No reply number/);
  assert.match(run, /No prompt number/);
  assert.match(run, /has no text to copy/);
  assert.match(run, /attached images are\s+" \+\s*"not copied/);
  assert.match(run, /streaming reply is not complete yet/);
  assert.match(run, /Nothing to copy/);
});

test("mid-turn: numbered/status immediate, bare waits", () => {
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /Round 143: \/copy status/);
  assert.match(queue, /parseCopySlash\(copyMatch\[2\]/);
  assert.match(queue, /parsed\.action === "last-reply"/);
  assert.match(queue, /Bare \/copy waits for this turn/);
  assert.match(queue, /Your text\s+" \+\s*"stays in the composer/);
  assert.match(queue, /runCopySlash\(copyMatch\[2\]/);
  /* A custom Markdown /copy still wins and queues. */
  assert.match(queue,
    /cmd\.name\.toLowerCase\(\) === "copy"/);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "copy": \{/);
  assert.match(app, /runCopySlash\(rest\)/);
  assert.match(app,
    /copy: "Copy a message \\u2014 bare: last reply/);
  assert.match(app, /"Copy last reply", "\/copy"/);
  assert.match(app,
    /"Copy reply by number\\u2026", "\/copy reply <n>"/);
  assert.match(app,
    /"Copy prompt by number\\u2026", "\/copy prompt <n>"/);
  assert.match(app,
    /"Copy status \(what \/copy can reach\)", "\/copy status"/);
  assert.match(html,
    /<kbd>\/copy reply &lt;n&gt;<\/kbd> \/ <kbd>\/copy prompt &lt;n&gt;<\/kbd>/);
  assert.match(html,
    /<kbd>\/copy \[reply &lt;n&gt;\|prompt &lt;n&gt;\|status\]<\/kbd>/);
  assert.match(html, /a bare number refuses as ambiguous/);
  assert.match(app, /scene === "copy-slash"/);
  assert.match(shots, /"edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
