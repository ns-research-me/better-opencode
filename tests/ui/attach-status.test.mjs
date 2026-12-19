/* Round 164 staged-image management mid-turn: /attach
 * [status|clear|remove <n>] existed since round 127, but
 * mid-turn every verb refused to queue, exactly when
 * checking or shedding images staged for a later send
 * beside a long turn matters (a chip's x already worked
 * mid-turn; the typed form did not). Now status (also
 * report), remove and clear act immediately mid-turn —
 * they touch only images staged for a later send, never
 * the running turn's (captured when it was sent), and
 * queued prompts are unaffected (text only, staged
 * images do not attach to them) — while bare/pick waits
 * with its text kept, because staging mid-turn would
 * attach to a later send. Parser, status text and runner
 * exercised for real; wiring is static contract; the
 * DEMO scene exercises the real handler in check-ui.mjs.
 * UI-only: no core/CLI/shell change (shell still
 * uncompiled on this VM — missing webkit2gtk/gtk).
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
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function parseAttachSlash"),
  app.indexOf("/* Round 87: a reasoning/thinking block."));

const STAGED = [
  { name: "error-dialog.png", media_type: "image/png",
    data_base64: "AAAA", size: 184320 },
  { name: "settings-page.png", media_type: "image/png",
    data_base64: "AAAA", size: 96256 },
  { name: "lexer-output.png", media_type: "image/png",
    data_base64: "AAAA", size: 51200 },
];

function harness(opts = {}) {
  const state = {
    attachments: (opts.staged === undefined
      ? STAGED : opts.staged).map((x) => ({ ...x })),
    turnInFlight: !!opts.turnRunning,
    sending: !!opts.turnRunning,
    pendingPermission: false,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  let pickerClicks = 0;
  let renders = 0;
  const make = new Function("state", "toast", "DEMO", "$",
    "renderAttachmentStrip", "const MAX_ATTACHMENTS = 4;\n" +
    helperSrc +
    "\nreturn { parseAttachSlash, attachStatusText," +
    " runAttachSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo,
    () => ({ click: () => { pickerClicks += 1; } }),
    () => { renders += 1; });
  return { ...api, state, toasts,
    pickerClicks: () => pickerClicks,
    renders: () => renders };
}

test("report joins status; bare/pick and remove unchanged", () => {
  const h = harness();
  for (const arg of ["status", "REPORT", " report ", "show",
                     "list"]) {
    assert.deepEqual(h.parseAttachSlash(arg),
      { action: "status" }, arg);
  }
  assert.deepEqual(h.parseAttachSlash(""),
    { action: "pick" });
  assert.deepEqual(h.parseAttachSlash("remove 2"),
    { action: "remove", index: 1 });
  assert.deepEqual(h.parseAttachSlash("clear"),
    { action: "clear" });
  /* Only the exact single words are verbs. */
  const err = h.parseAttachSlash("status please").error;
  assert.match(err, /Usage: \/attach/);
  assert.match(err, /Nothing was changed/);
  const path = h.parseAttachSlash(
    "~/secret-screenshot.png").error;
  assert.match(path, /typed path is not/);
  assert.ok(!path.includes("secret"),
    "path must not be echoed");
});

test("status text idle: no mid-turn clause", () => {
  const h = harness();
  const text = h.attachStatusText(STAGED, { demo: true });
  assert.match(text, /^Staged images \(3 of 4/);
  assert.ok(!text.includes("waits until"));
  assert.ok(!text.includes("queued prompt"));
  assert.match(h.attachStatusText([], {}),
    /No images staged/);
});

test("status text mid-turn: picker waits, queued unaffected", () => {
  const h = harness();
  const text = h.attachStatusText(STAGED, {
    turnRunning: true, queued: 2 });
  assert.match(text,
    /Bare \/attach \(the picker\) waits until this turn finishes/);
  assert.match(text, /queued prompts are text only/);
  assert.match(text,
    /status, remove and clear work now and touch only images staged for a later send, never the running turn's\./);
  assert.match(text,
    /2 queued prompts are unaffected — text only, staged images do not attach to them\./);
  const one = h.attachStatusText([], {
    turnRunning: true, queued: 1 });
  assert.match(one, /No images staged/);
  assert.match(one,
    /1 queued prompt is unaffected — text only, staged images do not attach to it\./);
  const none = h.attachStatusText(STAGED,
    { turnRunning: true });
  assert.ok(!none.includes("unaffected"));
});

test("runner mid-turn: status/report change nothing", () => {
  const h = harness({ demo: true, turnRunning: true,
    queue: [{}] });
  assert.equal(h.runAttachSlash("status"), true);
  assert.match(h.toasts.at(-1), /^Staged images \(3 of 4/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected/);
  assert.equal(h.runAttachSlash("report"), true);
  assert.equal(h.state.attachments.length, 3);
  assert.equal(h.pickerClicks(), 0);
});

test("runner mid-turn: remove and clear drop staged only", () => {
  const h = harness({ turnRunning: true, queue: [{}] });
  assert.equal(h.runAttachSlash("remove 2"), true);
  assert.deepEqual(h.state.attachments.map((x) => x.name),
    ["error-dialog.png", "lexer-output.png"]);
  assert.match(h.toasts.at(-1), /2 left staged/);
  assert.equal(h.runAttachSlash("remove 9"), false);
  assert.equal(h.state.attachments.length, 2);
  assert.equal(h.runAttachSlash("clear"), true);
  assert.equal(h.state.attachments.length, 0);
  assert.match(h.toasts.at(-1),
    /Cleared 2 staged image\(s\)/);
  assert.equal(h.state.promptQueue.length, 1);
  assert.equal(h.pickerClicks(), 0);
});

test("runner: bare still reaches the guarded picker idle", () => {
  const h = harness();
  assert.equal(h.runAttachSlash(""), true);
  assert.equal(h.pickerClicks(), 1);
  /* Busy guard in the shared opener still refuses. */
  const busy = harness({ turnRunning: true });
  assert.equal(busy.runAttachSlash(""), false);
  assert.equal(busy.pickerClicks(), 0);
  assert.match(busy.toasts.at(-1),
    /Attachments wait for the current turn/);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app,
    /Round 164: \/attach status, remove and clear act/);
  assert.match(app, /const attachMatch =/);
  assert.match(app,
    /Bare \/attach waits for this turn/);
  assert.match(app,
    /case "attach": \{[\s\S]*?runAttachSlash\(rest\)/);
  assert.match(app,
    /attach: "Attach images \\u2014 bare opens the picker \(waits mid-turn\); status, clear, remove <n> \(work mid-turn\)"/);
  assert.match(html,
    /<kbd>\/attach \[status\|clear\|remove\]<\/kbd>/);
  assert.match(html,
    /never the running turn's, and queued prompts are unaffected/);
  assert.match(html,
    /\/sessions status and \/attach status\/remove\/clear management/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "attach-status"/);
  assert.match(app, /queueSubmit\("\/attach status"\)/);
  assert.match(app, /queueSubmit\("\/attach report"\)/);
  assert.match(app, /queueSubmit\("\/attach remove 2"\)/);
  assert.match(app, /queueSubmit\("\/attach clear"\)/);
  assert.match(checks, /scene=attach-status/);
  assert.match(shots,
    /"worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
