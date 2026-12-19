/* Round 165 undo-stack status mid-turn: /undo
 * [count|all|status] and /redo [count|all|status]
 * existed since round 121, but mid-turn every verb
 * refused to queue, exactly when checking what could
 * be undone beside a long turn matters. Now status
 * (also report) acts immediately mid-turn — it only
 * reads the captured-edit stack via get_undo_state and
 * changes nothing, as a snapshot: the running turn may
 * capture more edits (a new edit clears redo), so
 * depths can change, and queued prompts are
 * unaffected — while bare, a count and all wait with
 * their text kept, because undoing or redoing under a
 * running agent would fight its edits. Parser, status
 * text and runner exercised for real; wiring is static
 * contract; the DEMO scene exercises the real handler
 * in check-ui.mjs. UI-only: no core/CLI/shell change
 * (shell still uncompiled on this VM — missing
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
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function parseUndoSlash"),
  app.indexOf("/* Subagent child activity."));

const STACK = { can_undo: true, can_redo: true,
  undo_depth: 3, redo_depth: 1, last_tool: "edit_file",
  last_path: "src/main.rs", next_redo_path: "src/util.rs" };

function harness(opts = {}) {
  const state = {
    activeSessionId: opts.noSession ? null : "s1",
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    undoBusy: !!opts.undoBusy,
    promptQueue: opts.queue || [],
    caps: {},
  };
  const toasts = [];
  const calls = [];
  const make = new Function("state", "toast", "DEMO",
    "invoke", "isUnknownCommand", "errText",
    "renderUndoState", "doUndoRedo", "showDiff",
    "refreshDiffReview", "refreshUndoState",
    helperSrc +
    "\nreturn { parseUndoSlash, undoStatusText," +
    " runUndoSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo,
    (cmd, args) => {
      calls.push([cmd, args]);
      if (cmd === "get_undo_state") {
        return Promise.resolve({ ...STACK });
      }
      return Promise.reject(new Error("unexpected " + cmd));
    },
    () => false,
    (err) => String((err && err.message) || err),
    () => {}, () => { calls.push(["doUndoRedo"]); },
    () => {}, () => {}, () => {});
  return { ...api, state, toasts, calls };
}

test("report joins status; bare/count/all unchanged", () => {
  const h = harness();
  for (const redo of [false, true]) {
    assert.deepEqual(h.parseUndoSlash("status", redo),
      { status: true });
    assert.deepEqual(h.parseUndoSlash("REPORT", redo),
      { status: true });
    assert.deepEqual(h.parseUndoSlash(" report ", redo),
      { status: true });
    assert.deepEqual(h.parseUndoSlash("", redo),
      { count: 1 });
    assert.deepEqual(h.parseUndoSlash("2", redo),
      { count: 2 });
    assert.deepEqual(h.parseUndoSlash("all", redo),
      { all: true });
  }
  /* Only the exact single words are verbs. */
  for (const bad of ["status please", "report now",
      "sk-secret-looking"]) {
    const err = h.parseUndoSlash(bad, false).error;
    assert.match(err, /does not know that argument/);
    assert.ok(!err.includes("secret"),
      "argument must not be echoed: " + bad);
  }
});

test("status text idle: no snapshot clause", () => {
  const h = harness();
  const text = h.undoStatusText(STACK);
  assert.match(text, /3 edit\(s\) to undo/);
  assert.match(text, /1 to redo, next: src\/util\.rs/);
  assert.ok(!text.includes("Snapshot only"));
  assert.ok(!text.includes("queued prompt"));
});

test("status text mid-turn: snapshot, waits, queued", () => {
  const h = harness();
  const text = h.undoStatusText(STACK, {
    turnRunning: true, queued: 2 });
  assert.match(text, /Snapshot only: the running turn may capture more edits/);
  assert.match(text, /a new edit also clears the redo stack/);
  assert.match(text,
    /Bare, a count and all wait until the turn finishes/);
  assert.match(text,
    /undoing or redoing under a running agent would fight its edits; status changes nothing\./);
  assert.match(text,
    /2 queued prompts are unaffected — they send after this turn and may capture edits of their own\./);
  const one = h.undoStatusText(
    { undo_depth: 0, redo_depth: 0 },
    { turnRunning: true, queued: 1 });
  assert.match(one, /nothing to undo; nothing to redo/);
  assert.match(one,
    /1 queued prompt is unaffected — it sends after this turn and may capture edits of its own\./);
  const none = h.undoStatusText(STACK,
    { turnRunning: true });
  assert.ok(!none.includes("unaffected"));
});

test("runner mid-turn: status/report read only", async () => {
  const h = harness({ demo: true, turnRunning: true,
    queue: [{}] });
  await h.runUndoSlash(false, "status");
  assert.match(h.toasts.at(-1), /^Undo stack: 3 edit\(s\)/);
  assert.match(h.toasts.at(-1), /Snapshot only/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected/);
  assert.match(h.toasts.at(-1),
    /DEMO: simulated stack, no file was touched\./);
  await h.runUndoSlash(true, "report");
  assert.match(h.toasts.at(-1), /Snapshot only/);
  /* Only the read-only state query ran — no edit moved. */
  assert.deepEqual(h.calls.map((c) => c[0]),
    ["get_undo_state", "get_undo_state"]);
  assert.equal(h.state.promptQueue.length, 1);
});

test("runner mid-turn: bare/count/all still wait", async () => {
  const h = harness({ turnRunning: true });
  for (const [redo, rest] of [[false, ""], [false, "2"],
      [true, "all"]]) {
    await h.runUndoSlash(redo, rest);
    assert.match(h.toasts.at(-1),
      /Wait for the current turn to finish/);
    assert.match(h.toasts.at(-1), /status reports it now/);
  }
  assert.deepEqual(h.calls, []);
});

test("runner: status while a multi undo runs; no session", async () => {
  const busy = harness({ undoBusy: true });
  await busy.runUndoSlash(false, "status");
  assert.match(busy.toasts.at(-1), /^Undo stack:/);
  await busy.runUndoSlash(false, "2");
  assert.match(busy.toasts.at(-1),
    /already running/);
  const none = harness({ noSession: true,
    turnRunning: true });
  await none.runUndoSlash(true, "status");
  assert.match(none.toasts.at(-1),
    /Open a session first/);
  assert.deepEqual(none.calls, []);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app,
    /Round 165: \/undo status and \/redo status act/);
  assert.match(app, /const undoMatch =/);
  assert.match(app,
    /wait for this turn \\u2014 " \+/);
  assert.match(app,
    /case "undo": case "redo": \{[\s\S]*?runUndoSlash\(name === "redo", rest\)/);
  assert.match(app,
    /undo: "Undo agent file edits \\u2014 count, all or status follows \(status works mid-turn; undoing waits\)"/);
  assert.match(app,
    /redo: "Redo undone edits \\u2014 count, all or status follows \(status works mid-turn; redoing waits\)"/);
  assert.match(app, /"Undo stack status", "\/undo status"/);
  assert.match(app, /"Redo stack status", "\/redo status"/);
  assert.match(html,
    /<kbd>\/undo \[count\|all\|status\]<\/kbd>/);
  assert.match(html,
    /status<\/kbd> acts <strong>immediately mid-turn<\/strong>/);
  assert.match(html,
    /as a <strong>snapshot<\/strong>: the running turn may capture more edits/);
  assert.match(html,
    /\/attach status\/remove\/clear management and \/undo status and \/redo status/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "undo-status"/);
  assert.match(app, /queueSubmit\("\/undo status"\)/);
  assert.match(app, /queueSubmit\("\/redo report"\)/);
  assert.match(app, /queueSubmit\("\/redo all"\)/);
  assert.match(checks, /scene=undo-status/);
  assert.match(shots,
    /"sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
