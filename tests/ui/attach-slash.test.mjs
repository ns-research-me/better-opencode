/* Round 127 attach by typing: staging images was the Attach
 * button, paste and drag-and-drop only, removing one was its
 * chip's × only, and clearing several meant clicking every
 * chip; typing /attach went to the model as a prompt. Now
 * /attach [status|clear|remove <n>] drives the same shared
 * handlers, bare opens the picker, and a typed path refuses
 * unrepeated. Parser and status report exercised for real;
 * wiring is static contract; the DEMO scene exercises the
 * real handlers in check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM — missing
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
const html = read("ui/index.html");
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("function parseAttachSlash"),
  app.indexOf("/* The one picker opener"));
const make = new Function("const MAX_ATTACHMENTS = 4;\n" +
  helperSrc +
  "\nreturn { parseAttachSlash, attachStatusText," +
  " formatAttachmentBytes };");
const h = make();

const STAGED = [
  { name: "error-dialog.png", media_type: "image/png",
    data_base64: "AAAA", size: 184320 },
  { name: "settings-page.png", media_type: "image/png",
    data_base64: "AAAA", size: 96256 },
  { name: "lexer-output.png", media_type: "image/png",
    data_base64: "AAAA", size: 51200 },
];

test("bare/pick/add/open opens the picker", () => {
  for (const arg of ["", "   ", null, "pick", "ADD", "open"]) {
    assert.deepEqual(h.parseAttachSlash(arg), { action: "pick" },
      String(arg));
  }
});

test("status and clear verbs, with aliases", () => {
  for (const arg of ["status", "STATUS", "show", "list"]) {
    assert.deepEqual(h.parseAttachSlash(arg),
      { action: "status" }, arg);
  }
  assert.deepEqual(h.parseAttachSlash("clear"), { action: "clear" });
  assert.deepEqual(h.parseAttachSlash("empty"), { action: "clear" });
});

test("remove/drop take one strip number, 1-based", () => {
  assert.deepEqual(h.parseAttachSlash("remove 2"),
    { action: "remove", index: 1 });
  assert.deepEqual(h.parseAttachSlash("drop 1"),
    { action: "remove", index: 0 });
  assert.deepEqual(h.parseAttachSlash("remove 4"),
    { action: "remove", index: 3 });
});

test("extra words refuse, opening/clearing/changing nothing", () => {
  for (const [arg, phrase] of [["pick now", "Nothing was opened"],
                               ["status now", "Nothing was changed"],
                               ["clear now", "Nothing was cleared"]]) {
    const err = h.parseAttachSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/attach/);
    assert.ok(err.includes(phrase), arg + ": " + err);
  }
});

test("remove refuses missing, word and signed numbers", () => {
  for (const arg of ["remove", "drop", "remove two", "remove -1",
                     "remove 1 2", "remove 1.5", "remove --force"]) {
    const err = h.parseAttachSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/attach remove <n>/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!err.includes("--force"), "flag must not be echoed");
  }
});

test("typed path / unknown verb refuses with usage, unrepeated", () => {
  for (const arg of ["~/secret-screenshot.png", "/tmp/x.png",
                     "frobnicate-secret", "delete 1"]) {
    const err = h.parseAttachSlash(arg).error;
    assert.match(err, /does not know that argument/);
    assert.match(err, /typed path is not/);
    assert.match(err, /boc chat --image/);
    assert.match(err, /Usage: \/attach/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
    assert.ok(!err.includes("secret"), "path must not be echoed");
  }
});

test("status names number/name/type/size, cap and honest scope", () => {
  const text = h.attachStatusText(STAGED, { demo: true });
  assert.match(text, /Staged images \(3 of 4, 324 KiB total\)/);
  assert.match(text, /1\. error-dialog\.png \(image\/png, 180 KiB\)/);
  assert.match(text, /2\. settings-page\.png \(image\/png, 94 KiB\)/);
  assert.match(text, /3\. lexer-output\.png \(image\/png, 50 KiB\)/);
  assert.match(text, /belong to this session's draft/);
  assert.match(text, /in-memory only until sent/);
  assert.match(text, /vision-capable model/);
  assert.match(text, /text-only model will reject/);
  assert.match(text, /\/attach remove <n>/);
  assert.match(text, /DEMO: mock images, nothing will send/);
  const empty = h.attachStatusText([], { demo: false });
  assert.match(empty, /No images staged/);
  assert.match(empty, /max 4, 5 MiB each/);
  assert.equal(h.formatAttachmentBytes(512), "512 B");
  assert.equal(h.formatAttachmentBytes(5 * 1048576), "5.0 MiB");
  assert.equal(h.formatAttachmentBytes(0), "size unknown");
});

test("built-ins, shared handlers, palette, Settings, DEMO", () => {
  assert.match(app, /"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /attach: "Attach images/);
  assert.match(app, /case "attach": \{/);
  /* One shared handler per act: button/chip, palette, slash. */
  assert.match(app, /function openAttachPicker\(\)/);
  assert.match(app, /function removeAttachmentAt\(index\)/);
  assert.match(app, /function clearAttachments\(\)/);
  assert.match(app,
    /\$\("attach-image"\)\.addEventListener\("click", \(\) => openAttachPicker\(\)\);/);
  assert.match(app, /removeAttachmentAt\(index\);/);
  /* Cap and busy guards live in the shared opener. */
  assert.match(app, /state\.attachments\.length >= MAX_ATTACHMENTS/);
  assert.match(app, /queued prompts are text only, so staging now/);
  assert.match(app, /add\("action", "Attach image/);
  assert.match(app, /" staged \\u00b7 \/attach status"/);
  assert.match(app, /" staged \\u00b7 \/attach clear"/);
  assert.match(html,
    /<kbd>\/attach \[status\|clear\|remove\]<\/kbd>/);
  assert.match(html, /A typed path is <strong>not accepted<\/strong>/);
  assert.match(html, /\/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "attach-slash"/);
  assert.match(app, /fileInput\.click = \(\) => \{ pickerClicks\+\+; \};/);
  assert.match(shots, /"queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
