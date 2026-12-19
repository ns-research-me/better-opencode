/* Round 174 edit status mid-turn: editing existed
 * since round 142, but asking what saving would
 * discard (stored messages after the prompt, later
 * prompts included, images, model/mode/variant,
 * whether this build can edit at all, what
 * discarding does not undo) meant opening the
 * editor and counting by eye, and typed mid-turn
 * every form refused to queue. Now status/report
 * (optionally naming a prompt) report that and
 * open/change nothing, acting immediately mid-turn
 * as a labelled snapshot; opening the editor is
 * unchanged and waits. Parser, status text and
 * runner exercised for real; wiring is static
 * contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/
 * shell change (shell still uncompiled on this VM
 * — missing webkit2gtk/gtk).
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
const helperSrc = app.slice(app.indexOf("function parseEditSlash"),
  app.indexOf("/* Drop `el` (inclusive"));

function harness(opts = {}) {
  const session = opts.noSession ? null : {
    id: "s1", title: opts.title || "Parser hunt",
  };
  const messages = opts.messages || [
    { role: "user", content: "first prompt-secret",
      images: [{ name: "a.png" }] },
    { role: "assistant", content: "",
      tool_calls: [{ id: "t1", name: "bash" }] },
    { role: "tool", tool_call_id: "t1", content: "out" },
    { role: "assistant", content: "first reply" },
    { role: "user", content: "latest prompt-secret" },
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
      editMessage: opts.editCap === undefined
        ? null : opts.editCap,
    },
  };
  const toasts = [];
  const opened = [];
  const landed = [];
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
    "$", "landOnPrompt", "startEditMessage",
    headerSrc + compactionSrc + forkStartsSrc + helperSrc +
    "\nreturn { parseEditSlash, editStatusText," +
    " runEditSlash, COMPACTION_SUMMARY_HEADER };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session, invoke,
    (err) => String(err && err.message || err),
    () => (opts.noModel ? null
      : { id: "preset::model", name: "Chosen Model" }),
    $, (prompts, idx) => landed.push(idx),
    (el) => { opened.push(el.id); return true; });
  return { ...api, state, session, messages, toasts,
    opened, landed };
}

test("bare/prompt forms unchanged; status/report join", () => {
  const h = harness();
  assert.deepEqual(h.parseEditSlash(""), { action: "last" });
  assert.deepEqual(h.parseEditSlash("prompt 2"),
    { action: "prompt", prompt: 2 });
  assert.deepEqual(h.parseEditSlash("status"),
    { action: "status", prompt: null });
  assert.deepEqual(h.parseEditSlash("REPORT"),
    { action: "status", prompt: null });
  assert.deepEqual(h.parseEditSlash("status prompt 1"),
    { action: "status", prompt: 1 });
  assert.deepEqual(h.parseEditSlash("status 2"),
    { action: "status", prompt: 2 });
  assert.deepEqual(h.parseEditSlash("prompt 1 status"),
    { action: "status", prompt: 1 });
  assert.deepEqual(h.parseEditSlash("status first"),
    { action: "status", prompt: 1 });
  assert.deepEqual(h.parseEditSlash("status latest"),
    { action: "status", prompt: null });
});

test("other words refuse unrepeated, pointing at the editor", () => {
  const h = harness();
  for (const bad of ["status please", "status prompt 0",
                     "replacement-secret", "-- status",
                     "prompt two status"]) {
    const err = h.parseEditSlash(bad).error;
    assert.match(err, /Usage: \/edit \[prompt <n>\] or \/edit status/);
    assert.match(err, /replacement text goes in the editor/);
    assert.ok(!err.includes("secret"), bad);
    assert.ok(!err.includes("please"), bad);
  }
});

test("status prompt 1 counts the tail, later prompts included", () => {
  const h = harness();
  const text = h.editStatusText(h.session, h.messages,
    { prompt: 1, mode: "build", modelName: "Chosen Model" });
  assert.match(text, /Edit status: “Parser hunt”/);
  assert.match(text, /open prompt 1 of 2/);
  assert.match(text, /discard the 5 stored messages after it/);
  assert.match(text,
    /3 assistant messages, 1 tool result, 1 later prompt/);
  assert.match(text, /19 characters, text not repeated here/);
  assert.ok(!text.includes("prompt-secret"));
  assert.match(text, /opening it changes nothing/);
  assert.match(text, /Cancel or Esc keeps the transcript/);
  assert.match(text, /1 attached image is kept as-is/);
  assert.match(text, /empty replacement text is allowed/);
  assert.match(text, /Build mode with the currently selected model “Chosen Model”/);
  assert.match(text, /validated before anything is discarded/);
  assert.match(text, /undoes no file edit or command/);
  assert.match(text, /opened and changed nothing/);
  assert.ok(!text.includes("Snapshot only"));
});

test("bare status targets the latest; empty text refuses", () => {
  const h = harness();
  const text = h.editStatusText(h.session, h.messages,
    { prompt: null, mode: "plan", modelName: "Chosen Model",
      reasoningEffort: "high" });
  assert.match(text, /\/edit would open prompt 2 of 2/);
  assert.match(text,
    /discard the 1 stored message after it \(1 assistant message\)/);
  assert.match(text, /Empty replacement text would refuse/);
  assert.match(text, /Plan mode/);
  assert.match(text, /variant high \(the UI choice\)/);
});

test("no session, no prompt and past-end report honestly", () => {
  const h = harness();
  assert.match(h.editStatusText(null, [], {}),
    /no session is open/);
  assert.match(h.editStatusText(h.session,
    [{ role: "assistant", content: "hi" }], {}),
    /has no prompt yet \(1 stored message/);
  const past = h.editStatusText(h.session, h.messages,
    { prompt: 9 });
  assert.match(past, /no prompt number 9/);
  assert.match(past, /has 2 prompts/);
  assert.match(past, /would open nothing/);
});

test("cap: demo, absent and unprobed never claimed", () => {
  const h = harness();
  assert.match(h.editStatusText(h.session, h.messages,
    { demo: true }), /DEMO: editing here is simulated/);
  assert.match(h.editStatusText(h.session, h.messages,
    { editCap: false }),
    /cannot edit yet \(no edit_message command\)/);
  assert.match(h.editStatusText(h.session, h.messages,
    { editCap: null }),
    /not probed yet, so status does not claim/);
  assert.ok(!h.editStatusText(h.session, h.messages,
    { editCap: true }).includes("edit_message"));
});

test("mid-turn snapshot, queue, editor, permission, staged", () => {
  const h = harness();
  const text = h.editStatusText(h.session, h.messages, {
    prompt: 1, turnRunning: true, queued: 2,
    editorOpen: true, permissionWaiting: true, staged: 1,
    modelName: null,
  });
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /opening the editor waits until then/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /not in these counts/);
  assert.match(text, /bound to this session/);
  assert.match(text, /A prompt editor is already open/);
  assert.match(text, /does not answer it/);
  assert.match(text, /1 staged image is not part of an edit/);
  assert.match(text, /no model currently selected/);
});

test("runner: status reads only, opens nothing", async () => {
  const h = harness();
  assert.equal(await h.runEditSlash("status prompt 1"), true);
  assert.equal(h.opened.length, 0);
  assert.match(h.toasts[0], /Edit status:/);
  assert.match(h.toasts[0], /discard the 5 stored messages/);
});

test("runner: status acts mid-turn; opening waits", async () => {
  const h = harness({ turnRunning: true,
    queue: [{ sessionId: "s1" }, { sessionId: "other" }] });
  assert.equal(await h.runEditSlash("status"), true);
  assert.match(h.toasts[0], /Snapshot only/);
  assert.match(h.toasts[0], /1 queued prompt is unaffected/);
  assert.equal(await h.runEditSlash(""), false);
  assert.match(h.toasts[1], /Wait for the current turn/);
  assert.match(h.toasts[1], /\/edit status reports/);
  assert.equal(h.opened.length, 0);
});

test("runner: opening still lands and opens the editor", async () => {
  const h = harness();
  assert.equal(await h.runEditSlash("prompt 1"), true);
  assert.deepEqual(h.landed, [0]);
  assert.deepEqual(h.opened, ["u1"]);
  assert.match(h.toasts[0], /Editing prompt 1 of 2/);
  assert.equal(await h.runEditSlash("prompt 9"), false);
  assert.match(h.toasts[1], /No prompt number 9/);
});

test("runner: read failure and session switch change nothing", async () => {
  const bad = harness({ invokeError: "disk gone" });
  assert.equal(await bad.runEditSlash("status"), false);
  assert.match(bad.toasts[0], /Edit status failed/);
  assert.match(bad.toasts[0], /nothing was opened or changed/);
  const moved = harness({ switchDuringRead: true });
  assert.equal(await moved.runEditSlash("status"), false);
  assert.match(moved.toasts[0], /session changed while \/edit status/);
  const none = harness({ noSession: true });
  assert.equal(await none.runEditSlash("status"), false);
  assert.match(none.toasts[0], /no session is open/);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "edit": \{/);
  assert.match(app, /runEditSlash\(rest\)/);
  assert.match(app, /edit: "Edit a prompt/);
  assert.match(app, /status \[prompt <n>\] reports what saving would discard \(works mid-turn\)/);
  assert.match(app, /"Edit status \(change nothing\)"/);
  assert.match(app, /"\/edit status"/);
  /* Mid-turn path: status acts, opening waits, custom wins. */
  assert.match(app, /Round 174: \/edit status/);
  assert.match(app, /Editing waits for this turn/);
  assert.match(html, /<kbd>\/edit status \[prompt &lt;n&gt;\]<\/kbd>/);
  assert.match(html, /and \/new status and \/clear status and \/init status and \/update status and \/updates report and bare \/update and \/setup status and \/wizard report and \/search status and searching itself and \/help status and opening help itself and \/plan status, bare \/plan and a \/plan prompt queued under Plan \(same for \/build\) and \/stop status and \/shell status; every other built-in waits/);
  assert.match(app, /scene === "edit-status"/);
  assert.match(shots, /"rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=edit-status/);
  assert.match(checks, /edit status verbs did not fail/);
});
