/* Round 191 send key: contrast (round 190)
 * made palette strength a preference, but
 * which key sends a prompt was fixed: plain
 * Enter always sent (or queued mid-turn), so
 * one stray Enter halfway through a long
 * prompt sent it unfinished. Now /sendkey
 * [status|enter|ctrl-enter|toggle], palette
 * entries and Settings -> Appearance share
 * one runner, persisted locally as
 * boc.sendKey (validated, enter default);
 * DEMO persists nothing and starts enter.
 * Composer only, every verb acts mid-turn
 * and beside a permission prompt without
 * answering it; the Send/Queue button,
 * menu picking and terminal/find/palette
 * Enter never move, and an IME composition
 * Enter neither sends nor picks. Parser,
 * key decision, status text and runner
 * exercised for real; wiring is static
 * contract; the DEMO scene exercises the
 * real composer keydown handler in
 * check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this
 * VM — missing webkit2gtk/gtk).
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
const i18n = read("ui/i18n.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const SENDKEY_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    sendKey: opts.mode || "enter",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const hints = [];
  const prefBtns = ["enter",
    "ctrl-enter"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-sendkey-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document",
    "refreshComposerHint",
    helperSrc +
    "\nreturn { parseSendKeySlash, sendKeyStatusText," +
    " runSendKeySlash, applySendKey," +
    " validSendKeyPref, sendKeyDecision };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document,
    () => hints.push(state.sendKey));
  return { ...api, state, toasts, stored, hints,
    rootEl, prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseSendKeySlash(arg),
      { action: "status" }, arg);
  }
});

test("enter/ctrl-enter parse, case-insensitively", () => {
  const h = harness();
  for (const arg of ["enter", "ENTER",
      "default", "plain"]) {
    assert.deepEqual(h.parseSendKeySlash(arg),
      { action: "set", mode: "enter" }, arg);
  }
  for (const arg of ["ctrl-enter", "CTRL-ENTER",
      "ctrl", "cmd-enter", "command-enter"]) {
    assert.deepEqual(h.parseSendKeySlash(arg),
      { action: "set", mode: "ctrl-enter" }, arg);
  }
  assert.deepEqual(h.parseSendKeySlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseSendKeySlash("flip"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "ctrl-enter please", "shift-enter", "off"]) {
    const parsed = h.parseSendKeySlash(arg);
    assert.match(parsed.error, /Usage: \/sendkey/, arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/, arg);
  }
});

test("decision: enter mode is the old mapping", () => {
  const h = harness();
  const d = (e) => h.sendKeyDecision("enter", e);
  assert.equal(d({ key: "Enter" }), "send");
  assert.equal(d({ key: "Enter", shiftKey: true }),
    "newline");
  assert.equal(d({ key: "Enter", ctrlKey: true }),
    "send");
  assert.equal(d({ key: "Enter", metaKey: true }),
    "send");
  assert.equal(d({ key: "Enter", altKey: true }),
    "send");
  assert.equal(d({ key: "a" }), "ignore");
  assert.equal(d({}), "ignore");
  /* A hand-edited stored value falls back. */
  assert.equal(h.validSendKeyPref("bogus"), "enter");
  assert.equal(h.sendKeyDecision("bogus",
    { key: "Enter" }), "send");
});

test("decision: ctrl-enter needs Ctrl/Cmd", () => {
  const h = harness();
  const d = (e) => h.sendKeyDecision("ctrl-enter", e);
  assert.equal(d({ key: "Enter" }), "newline");
  assert.equal(d({ key: "Enter", shiftKey: true }),
    "newline");
  assert.equal(d({ key: "Enter", altKey: true }),
    "newline");
  assert.equal(d({ key: "Enter", ctrlKey: true }),
    "send");
  assert.equal(d({ key: "Enter", metaKey: true }),
    "send");
  /* Shift wins even with Ctrl: a new line. */
  assert.equal(d({ key: "Enter", ctrlKey: true,
    shiftKey: true }), "newline");
});

test("decision: IME composition Enter never sends", () => {
  const h = harness();
  for (const mode of ["enter", "ctrl-enter"]) {
    assert.equal(h.sendKeyDecision(mode,
      { key: "Enter", isComposing: true }),
      "ignore", mode);
    assert.equal(h.sendKeyDecision(mode,
      { key: "Enter", ctrlKey: true,
        isComposing: true }), "ignore", mode);
    assert.equal(h.sendKeyDecision(mode,
      { key: "Enter", keyCode: 229 }),
      "ignore", mode);
  }
});

test("status names mode and honest limits", () => {
  const h = harness();
  const enter = h.sendKeyStatusText(
    { mode: "enter" });
  assert.match(enter, /Send key is enter/);
  assert.match(enter, /\(the default\)/);
  assert.match(enter, /exactly as before/);
  assert.match(enter, /Send\/Queue button/);
  assert.match(enter, /never sends/);
  assert.match(enter, /IME composition/);
  assert.match(enter, /terminal, find bar/);
  assert.match(enter, /Composer only/);
  assert.match(enter,
    /Stored locally as boc\.sendKey/);
  const ctrl = h.sendKeyStatusText(
    { mode: "ctrl-enter", demo: true });
  assert.match(ctrl, /is ctrl-enter/);
  assert.match(ctrl, /stray Enter cannot/);
  assert.match(ctrl, /DEMO: nothing persists/);
  assert.match(h.sendKeyStatusText({ mode: "bogus" }),
    /is enter/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.sendKeyStatusText(
    { mode: "ctrl-enter", turnRunning: true,
      queued: 2, permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.sendKeyStatusText(
    { mode: "enter", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "ctrl-enter",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runSendKeySlash("status"), true);
  assert.equal(h.state.sendKey, "ctrl-enter");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Send key is ctrl-enter/);
});

test("runner: ctrl-enter syncs buttons, dataset, hint, storage", () => {
  const h = harness();
  assert.equal(h.runSendKeySlash("ctrl-enter"), true);
  assert.equal(h.state.sendKey, "ctrl-enter");
  assert.equal(h.rootEl.dataset.sendkey, "ctrl-enter");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"],
    "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"],
    "true");
  assert.deepEqual(h.hints, ["ctrl-enter"]);
  assert.deepEqual(h.stored,
    [["boc.sendKey", "ctrl-enter"]]);
  assert.match(h.toasts[0], /Send key: ctrl-enter/);
  assert.match(h.toasts[0],
    /keep their own Enter/);
});

test("runner: toggle flips both ways", () => {
  const h = harness();
  assert.equal(h.runSendKeySlash("toggle"), true);
  assert.equal(h.state.sendKey, "ctrl-enter");
  assert.equal(h.runSendKeySlash("toggle"), true);
  assert.equal(h.state.sendKey, "enter");
  assert.deepEqual(h.stored,
    [["boc.sendKey", "ctrl-enter"],
     ["boc.sendKey", "enter"]]);
  assert.match(h.toasts[1], /exactly as before/);
});

test("runner: already-set named, stores nothing", () => {
  const h = harness({ mode: "ctrl-enter" });
  assert.equal(h.runSendKeySlash("ctrl-enter"), true);
  assert.match(h.toasts[0],
    /Already set: send key is ctrl-enter/);
  assert.equal(h.stored.length, 0);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ mode: "ctrl-enter" });
  assert.equal(h.runSendKeySlash("frobnicate-secret"),
    false);
  assert.equal(h.state.sendKey, "ctrl-enter");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runSendKeySlash("ctrl-enter"),
    true);
  assert.equal(demo.state.sendKey, "ctrl-enter");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0], /DEMO: nothing persists/);
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "sendkey": \{/);
  assert.match(app, /runSendKeySlash\(rest\)/);
  assert.match(app, /sendkey: "Send key/);
  assert.match(app, /"contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Send key: " \+ label/);
  assert.match(app,
    /"Send key status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 191: \/sendkey acts/);
  assert.match(app, /parseSendKeySlash\(sendkeyMatch\[2\]/);
  /* The composer keydown goes through the one
   * decision, IME guard first, menus before it. */
  assert.match(app,
    /sendKeyDecision\(state\.sendKey, e\) === "send"/);
  assert.match(app, /e\.isComposing \|\| e\.keyCode === 229/);
  assert.ok(app.indexOf("isComposing") <
    app.indexOf("Slash menu first"));
  /* Persisted validated, DEMO starts enter;
   * the hint names the key in force. */
  assert.match(app, /sendKey: DEMO \? "enter"/);
  assert.match(app, /storageGet\("boc\.sendKey"\)/);
  assert.match(app, /composerHintCtrl/);
  assert.match(app, /refreshComposerHint\(\)/);
  assert.match(html, /data-sendkey-pref="enter"/);
  assert.match(html, /data-sendkey-pref="ctrl-enter"/);
  assert.match(html,
    /<kbd>\/sendkey \[status\|enter\|ctrl-enter\|toggle\]<\/kbd>/);
  assert.match(i18n, /sendKeyGroup: "Send key"/);
  assert.match(i18n, /sendKeyGroup: "مفتاح الإرسال"/);
  assert.match(i18n, /composerHintCtrl:/);
  assert.match(app, /scene === "sendkey-slash"/);
  assert.match(shots, /"contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=sendkey-slash/);
  assert.match(checks, /sendkey slash verbs did not fail/);
});
