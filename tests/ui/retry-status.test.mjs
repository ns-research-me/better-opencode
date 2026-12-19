/* Round 173 retry status mid-turn: retrying
 * existed since round 93, but asking what it
 * would discard (stored messages after the latest
 * prompt, images/mentions, model/mode/variant,
 * whether this build can regenerate at all, what
 * discarding does not undo) meant just doing it,
 * and typed mid-turn every form refused to queue.
 * Now status/report report that and change
 * nothing, acting immediately mid-turn as a
 * labelled snapshot; bare /retry is unchanged and
 * waits, and an open prompt editor refuses it.
 * Parser, status text and runner exercised for
 * real; wiring is static contract; the DEMO scene
 * exercises the real handler in check-ui.mjs.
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

const headerSrc = app.slice(
  app.indexOf("const COMPACTION_SUMMARY_HEADER"),
  app.indexOf("function compactionSummaryBody"));
const compactionSrc = app.slice(
  app.indexOf("function compactionSummaryBody"),
  app.indexOf("/* Round 96: per-session composer drafts"));
const forkStartsSrc = app.slice(
  app.indexOf("function forkPromptStarts"),
  app.indexOf("function forkPromptKeep"));
const helperSrc = app.slice(app.indexOf("function parseRetrySlash"),
  app.indexOf("function startEditMessage(wrap) {"));

function harness(opts = {}) {
  const session = opts.noSession ? null : {
    id: "s1", title: opts.title || "Parser hunt",
  };
  const messages = opts.messages || [
    { role: "user", content: "first prompt-secret" },
    { role: "assistant", content: "first reply" },
    { role: "user", content: "latest prompt-secret",
      images: [{ name: "a.png" }, { name: "b.png" }] },
    { role: "assistant", content: "",
      tool_calls: [{ id: "t1", name: "bash" }] },
    { role: "tool", tool_call_id: "t1", content: "out" },
    { role: "assistant", content: "latest reply" },
  ];
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
    attachments: opts.staged || [],
    activeSessionId: session ? session.id : null,
    mode: opts.mode || "build",
    reasoningEffort: opts.reasoningEffort || null,
    caps: {
      regenerateMessage: opts.retryCap === undefined
        ? null : opts.retryCap,
    },
  };
  const toasts = [];
  const regenerated = [];
  const users = opts.users === undefined
    ? [{ id: "u1" }, { id: "u2" }] : opts.users;
  const $ = () => ({
    querySelector: () => (opts.editorOpen ? {} : null),
    querySelectorAll: () => users,
  });
  const invoke = async (cmd, args) => {
    assert.equal(cmd, "list_messages");
    assert.equal(args.sessionId, "s1");
    if (opts.invokeError) throw new Error(opts.invokeError);
    if (opts.switchDuringRead) state.activeSessionId = "other";
    return messages;
  };
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "invoke", "errText", "selectedModel",
    "$", "regenerateMessage",
    headerSrc + compactionSrc + forkStartsSrc + helperSrc +
    "\nreturn { parseRetrySlash, retryStatusText," +
    " runRetrySlash, COMPACTION_SUMMARY_HEADER };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session, invoke,
    (err) => String(err && err.message || err),
    () => (opts.noModel ? null
      : { id: "preset::model", name: "Chosen Model" }),
    $, async (el) => { regenerated.push(el.id); });
  return { ...api, state, session, messages, toasts,
    regenerated };
}

test("bare retries; status/report join", () => {
  const h = harness();
  assert.deepEqual(h.parseRetrySlash(""),
    { action: "retry" });
  assert.deepEqual(h.parseRetrySlash("   "),
    { action: "retry" });
  assert.deepEqual(h.parseRetrySlash("status"),
    { action: "status" });
  assert.deepEqual(h.parseRetrySlash("REPORT"),
    { action: "status" });
});

test("other words refuse unrepeated, pointing at /edit", () => {
  const h = harness();
  for (const bad of ["status please", "now",
                     "replacement-secret", "-- status"]) {
    const err = h.parseRetrySlash(bad).error;
    assert.match(err, /Usage: \/retry or \/retry status/);
    assert.match(err, /use \/edit/);
    assert.match(err, /nothing was retried/);
    assert.ok(!err.includes("secret"), bad);
    assert.ok(!err.includes("please"), bad);
  }
});

test("status idle: tail by kind, selection, no prompt text", () => {
  const h = harness({ staged: [{}, {}] });
  const text = h.retryStatusText(h.session, h.messages, {
    mode: "plan", modelName: "Chosen Model",
    reasoningEffort: "high", staged: 2,
  });
  assert.match(text, /^Retry status: “Parser hunt”/);
  assert.match(text,
    /discard the 3 stored messages after it \(2 assistant messages, 1 tool result\)/);
  assert.match(text, /re-run prompt 2 of 2/);
  assert.match(text, /20 characters, text not repeated here/);
  assert.ok(!text.includes("secret"));
  assert.match(text, /in Plan mode/);
  assert.match(text, /currently selected model “Chosen Model”/);
  assert.match(text, /variant high \(the UI choice\)/);
  assert.match(text, /selection in force when it runs/);
  assert.match(text, /custom-command prompt re-expands/);
  assert.match(text, /@mentions re-read from disk/);
  assert.match(text, /Its 2 attached images are re-sent as-is/);
  assert.match(text,
    /2 staged images are not part of a retry and stay staged/);
  assert.match(text, /validated before anything is discarded/);
  assert.match(text,
    /provider failure leaves the prompt with the old reply gone/);
  assert.match(text, /undoes no file edit or command/);
  assert.match(text, /erases no recorded usage/);
  assert.match(text, /does not itself reset the task list/);
  assert.match(text, /not probed yet/);
  assert.match(text, /regenerate_message/);
  assert.match(text, /nothing was discarded/);
  assert.match(text, /no model was contacted/);
  assert.ok(!text.includes("Snapshot only"));
  assert.ok(!text.includes("queued prompt"));
});

test("status: no prompt, summary-only, empty tail", () => {
  const h = harness();
  const summary = { role: "user",
    content: h.COMPACTION_SUMMARY_HEADER + "\nsummary" };
  const none = h.retryStatusText(h.session, [summary], {});
  assert.match(none, /has no prompt yet \(1 stored message/);
  assert.match(none,
    /compaction summaries are not prompts/);
  assert.match(none, /nothing to retry and discard nothing/);
  const emptyTail = h.retryStatusText(h.session, [
    { role: "user", content: "only prompt" },
  ], { mode: "build", modelName: "Chosen Model" });
  assert.match(emptyTail,
    /discard nothing after it \(no reply is stored yet\)/);
  assert.match(emptyTail, /re-run prompt 1 of 1/);
  assert.match(emptyTail, /variant Default/);
  assert.match(emptyTail, /status does not read config/);
});

test("status: summary/other tail kinds counted", () => {
  const h = harness();
  const summary = { role: "user",
    content: h.COMPACTION_SUMMARY_HEADER + "\nsummary" };
  const text = h.retryStatusText(h.session, [
    { role: "user", content: "prompt" },
    summary,
    { role: "system", content: "note" },
  ], { modelName: "Chosen Model" });
  assert.match(text,
    /discard the 2 stored messages after it \(1 compaction summary, 1 other stored message\)/);
});

test("status: capable, incapable, demo, blockers, no model", () => {
  const capable = harness();
  assert.ok(!capable.retryStatusText(capable.session,
    capable.messages, { retryCap: true,
      modelName: "Chosen Model" }).includes("not probed"));
  const incapable = harness();
  const text = incapable.retryStatusText(incapable.session,
    incapable.messages, { retryCap: false,
      editorOpen: true, permissionWaiting: true });
  assert.match(text,
    /cannot regenerate yet \(no regenerate_message command\)/);
  assert.match(text, /bare \/retry would refuse/);
  assert.match(text, /A prompt editor is open/);
  assert.match(text,
    /A permission prompt is waiting; status does not answer it/);
  assert.match(text,
    /no model currently selected, so validation would refuse/);
  const demo = harness({ demo: true });
  assert.match(demo.retryStatusText(demo.session,
    demo.messages, { demo: true,
      modelName: "Chosen Model" }),
    /DEMO: retrying here is simulated/);
});

test("status mid-turn: snapshot, queued kept bound", () => {
  const h = harness();
  const one = h.retryStatusText(h.session, h.messages, {
    turnRunning: true, queued: 1,
    modelName: "Chosen Model",
  });
  assert.match(one, /Snapshot only: a turn is running/);
  assert.match(one, /stored history at this moment/);
  assert.match(one, /newer prompt would become the target/);
  assert.match(one, /retrying waits until then/);
  assert.match(one,
    /1 queued prompt is unaffected by status and not in these counts — it stays bound to this session/);
  const two = h.retryStatusText(h.session, h.messages, {
    turnRunning: true, queued: 2,
    modelName: "Chosen Model",
  });
  assert.match(two,
    /2 queued prompts are unaffected by status and not in these counts — they stay bound to this session/);
});

test("runner mid-turn: status reads, discards nothing", async () => {
  const h = harness({ demo: true, turnRunning: true,
    pendingPermission: true,
    queue: [{ sessionId: "s1" }, { sessionId: "other" }] });
  assert.equal(await h.runRetrySlash("status"), true);
  assert.deepEqual(h.regenerated, []);
  assert.equal(h.messages.length, 6);
  assert.match(h.toasts.at(-1), /Snapshot only/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected/);
  assert.ok(!h.toasts.at(-1).includes("secret"));
  assert.equal(h.state.promptQueue.length, 2);
  assert.equal(await h.runRetrySlash("report"), true);
  assert.deepEqual(h.regenerated, []);
});

test("runner bare: idle regenerates latest; guards refuse", async () => {
  const h = harness();
  assert.equal(await h.runRetrySlash(""), true);
  assert.deepEqual(h.regenerated, ["u2"]);
  const busy = harness({ turnRunning: true });
  assert.equal(await busy.runRetrySlash(""), false);
  assert.match(busy.toasts.at(-1),
    /Wait for the current turn to finish before \/retry/);
  assert.match(busy.toasts.at(-1),
    /\/retry status reports what would go now/);
  assert.deepEqual(busy.regenerated, []);
  const editing = harness({ editorOpen: true });
  assert.equal(await editing.runRetrySlash(""), false);
  assert.match(editing.toasts.at(-1),
    /Save or cancel the open prompt editor first/);
  assert.deepEqual(editing.regenerated, []);
  /* Status still reports beside an open editor. */
  assert.equal(await editing.runRetrySlash("status"), true);
  assert.match(editing.toasts.at(-1),
    /A prompt editor is open/);
});

test("runner: bad word, no prompt, no session, read failure", async () => {
  const h = harness();
  assert.equal(await h.runRetrySlash("replacement-secret"),
    false);
  assert.ok(!h.toasts.at(-1).includes("secret"));
  assert.deepEqual(h.regenerated, []);
  const none = harness({ users: [] });
  assert.equal(await none.runRetrySlash(""), false);
  assert.match(none.toasts.at(-1), /Nothing to retry/);
  const noSession = harness({ noSession: true });
  assert.equal(await noSession.runRetrySlash("status"), false);
  assert.match(noSession.toasts.at(-1),
    /nothing to retry yet/);
  const failing = harness({ invokeError: "db gone" });
  assert.equal(await failing.runRetrySlash("status"), false);
  assert.match(failing.toasts.at(-1),
    /Retry status failed: could not read/);
  assert.match(failing.toasts.at(-1),
    /nothing was discarded or changed/);
  const switched = harness({ switchDuringRead: true });
  assert.equal(await switched.runRetrySlash("status"), false);
  assert.match(switched.toasts.at(-1),
    /session changed while \/retry status was reading/);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app, /Round 173: \/retry status \(also report\) acts/);
  assert.match(app, /const retryMatch =/);
  assert.match(app,
    /case "retry": \{[\s\S]*?runRetrySlash\(rest\)/);
  assert.match(app,
    /retry: "Retry latest prompt \\u2014 bare discards the reply and re-runs it \(waits mid-turn\); status reports what would go \(works mid-turn\)"/);
  assert.match(app,
    /"Retry status \(change nothing\)",\s*"\/retry status"/);
  assert.match(html, /<kbd>\/retry \[status\]<\/kbd>/);
  assert.match(html,
    /acts\s*<strong>immediately mid-turn<\/strong> like <kbd>\/delete status<\/kbd>/);
  assert.match(html, /and \/edit status and \/new status and \/clear status and \/init status and \/update status and \/updates report and bare \/update and \/setup status and \/wizard report and \/search status and searching itself and \/help status and opening help itself and \/plan status, bare \/plan and a \/plan prompt queued under Plan \(same for \/build\) and \/stop status and \/shell status;/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "retry-status"/);
  assert.match(app, /queueSubmit\("\/retry status"\)/);
  assert.match(app, /queueSubmit\("\/retry report"\)/);
  assert.match(app, /queueSubmit\("\/retry"\)/);
  assert.match(checks, /scene=retry-status/);
  assert.match(shots,
    /"organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
