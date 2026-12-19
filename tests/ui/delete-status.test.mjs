/* Round 170 delete status mid-turn: deleting
 * existed since round 102, but asking what a
 * delete would remove — how many stored
 * messages/prompts, whether the task list,
 * recorded usage, draft and queued prompts go,
 * what stays on disk, whether this build can
 * delete at all — meant opening the confirm and
 * reading it, and mid-turn every form refused to
 * queue. Now the exact single words status/report
 * report that and change nothing, acting
 * immediately mid-turn as a labelled snapshot of
 * the stored history; bare /delete still asks
 * first and waits. Parser, status text and runner
 * exercised for real; wiring is static contract;
 * the DEMO scene exercises the real handler in
 * check-ui.mjs. UI-only: no core/CLI/shell change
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

const helperSrc = app.slice(app.indexOf("function parseDeleteSlash"),
  app.indexOf("async function deleteSession(s) {"));

const MESSAGES = [
  { role: "user", content: "[Context summary — compacted]" },
  { role: "user", content: "one" },
  { role: "assistant", content: "reply" },
  { role: "user", content: "two" },
  { role: "assistant", content: "reply" },
];

function harness(opts = {}) {
  const session = opts.noSession ? null : {
    id: "s1", title: "Parser hunt",
    pinned: !!opts.pinned, archived: !!opts.archived,
    worktree_branch: opts.worktree || null,
  };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
    activeSessionId: session ? session.id : null,
    renamingSessionId: opts.renaming ? "s1" : null,
    todos: opts.todos || [],
    sessions: session
      ? [session, ...(opts.others || [])] : (opts.others || []),
    caps: { deleteSession: opts.deleteCap === undefined
      ? null : opts.deleteCap },
  };
  const toasts = [];
  const calls = [];
  const deletes = [];
  const make = new Function("compactionSummaryBody",
    "forkPromptStarts",
    "state", "toast", "DEMO", "invoke", "errText",
    "activeSession", "deleteSession",
    helperSrc +
    "\nreturn { parseDeleteSlash, deleteStatusText," +
    " runDeleteSlash };");
  const api = make(
    (m) => m && m.role === "user" &&
      String(m.content || "").startsWith("[Context summary")
      ? "summary" : null,
    (messages) => (Array.isArray(messages) ? messages : [])
      .map((m, i) => [m, i])
      .filter(([m]) => m.role === "user" &&
        !String(m.content || "")
          .startsWith("[Context summary"))
      .map(([, i]) => i),
    state, (msg) => toasts.push(msg), !!opts.demo,
    async (cmd, args) => {
      calls.push([cmd, args]);
      if (opts.readFails) throw new Error("read broke");
      if (opts.switchDuringRead) {
        state.activeSessionId = "other";
      }
      return MESSAGES;
    },
    (err) => String(err && err.message || err),
    () => session,
    async (...args) => { deletes.push(args); });
  return { ...api, state, session, toasts, calls, deletes };
}

test("status/report join; bare unchanged, words refuse", () => {
  const h = harness();
  assert.deepEqual(h.parseDeleteSlash("status"),
    { action: "status" });
  assert.deepEqual(h.parseDeleteSlash("REPORT"),
    { action: "status" });
  assert.deepEqual(h.parseDeleteSlash(""),
    { action: "delete" });
  for (const bad of ["status please", "-- status",
                     "frobnicate-secret", "s1"]) {
    const err = h.parseDeleteSlash(bad).error;
    assert.match(err, /Usage: \/delete or \/delete status/);
    assert.match(err, /nothing was deleted/);
    assert.ok(!err.includes("secret"));
  }
});

test("status text idle: counts, rules, unprobed cap", () => {
  const h = harness({ pinned: true,
    worktree: "boc/parser-experiment" });
  const text = h.deleteStatusText(h.session, MESSAGES,
    { tasks: 3, nextTitle: "Add MCP connect" });
  assert.match(text, /^Delete status: “Parser hunt”/);
  assert.match(text, /bare \/delete would ask first/);
  assert.match(text, /Cancel\s+focused/);
  /* The compaction summary is a stored message but
   * not a prompt: 5 messages, 2 prompts. */
  assert.match(text,
    /with its 5 stored messages across 2 prompts/);
  assert.match(text,
    /its task list \(3 loaded\) and recorded usage go too/);
  assert.match(text, /status does not count usage records/);
  assert.match(text,
    /composer draft and\s+staged images are dropped/);
  assert.match(text, /Project files are not touched/);
  assert.match(text, /cannot be undone/);
  assert.match(text, /\/archive is the reversible way/);
  assert.match(text, /This session is pinned/);
  assert.match(text, /worktree checkout and branch/);
  assert.match(text, /would stay on disk/);
  assert.match(text,
    /The next session to open would be “Add MCP connect”/);
  assert.match(text, /not probed yet/);
  assert.match(text, /no confirm was opened/);
  assert.match(text, /nothing was deleted/);
  assert.ok(!text.includes("Snapshot only"));
  assert.ok(!text.includes("queued prompt"));
});

test("status text mid-turn: snapshot, queued kept", () => {
  const h = harness();
  const text = h.deleteStatusText(h.session, MESSAGES,
    { demo: true, turnRunning: true, queued: 1,
      permissionWaiting: true, nextTitle: null });
  assert.match(text, /DEMO: deleting here is simulated/);
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /stored history at this moment/);
  assert.match(text, /deleting waits until then/);
  assert.match(text,
    /1 queued prompt is unaffected by status and not in these counts — it stays bound to this session, and only a confirmed delete would drop it\./);
  assert.match(text,
    /A permission prompt is waiting; status does not answer it/);
  assert.match(text, /No other session is loaded/);
  const two = h.deleteStatusText(h.session, MESSAGES,
    { turnRunning: true, queued: 2 });
  assert.match(two,
    /2 queued prompts are unaffected by status and not in these counts — they stay bound to this session, and only a confirmed delete would drop them\./);
  const none = h.deleteStatusText(h.session, MESSAGES,
    { turnRunning: true, queued: 0 });
  assert.match(none, /Snapshot only/);
  assert.ok(!none.includes("queued prompt"));
});

test("status text: no session, empty, incapable, renaming", () => {
  const h = harness();
  assert.match(h.deleteStatusText(null, [], {}),
    /no session is open, so\s+there is nothing to delete/);
  const empty = h.deleteStatusText(h.session, [],
    { deleteCap: false, renaming: true });
  assert.match(empty, /with its 0 stored messages/);
  assert.match(empty, /across 0 prompts/);
  assert.match(empty, /task list \(0 loaded\)/);
  assert.match(empty,
    /cannot delete sessions yet \(no\s+delete_session command\)/);
  assert.match(empty, /would\s+refuse and remove nothing/);
  assert.match(empty,
    /A sidebar rename of this session is open/);
  const capable = h.deleteStatusText(h.session, MESSAGES,
    { deleteCap: true });
  assert.ok(!capable.includes("not probed"));
  assert.ok(!capable.includes("cannot delete"));
});

test("runner mid-turn: status only reads, deletes nothing", async () => {
  const h = harness({ demo: true, turnRunning: true,
    pendingPermission: true,
    queue: [{ sessionId: "s1" }],
    todos: [{}, {}],
    others: [{ id: "s2", title: "Next one" }] });
  assert.equal(await h.runDeleteSlash("status"), true);
  assert.deepEqual(h.calls,
    [["list_messages", { sessionId: "s1" }]]);
  assert.deepEqual(h.deletes, []);
  assert.match(h.toasts.at(-1), /Snapshot only/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected by status/);
  assert.match(h.toasts.at(-1), /task list \(2 loaded\)/);
  assert.match(h.toasts.at(-1),
    /The next session to open would be “Next one”/);
  assert.equal(h.state.promptQueue.length, 1);
  assert.equal(await h.runDeleteSlash("report"), true);
  assert.equal(h.calls.length, 2);
  assert.deepEqual(h.deletes, []);
});

test("runner: bad words refuse unrepeated, delete nothing", async () => {
  const h = harness({ turnRunning: true });
  for (const arg of ["status please", "-- status",
                     "frobnicate-secret"]) {
    assert.equal(await h.runDeleteSlash(arg), false, arg);
    assert.match(h.toasts.at(-1),
      /Usage: \/delete or \/delete status/);
    assert.ok(!h.toasts.at(-1).includes("secret"));
  }
  assert.deepEqual(h.calls, []);
  assert.deepEqual(h.deletes, []);
});

test("runner idle: status, no session, read failure, switch", async () => {
  const h = harness();
  assert.equal(await h.runDeleteSlash("status"), true);
  assert.ok(!h.toasts.at(-1).includes("Snapshot only"));
  assert.deepEqual(h.deletes, []);
  const none = harness({ noSession: true });
  assert.equal(await none.runDeleteSlash("status"), false);
  assert.match(none.toasts.at(-1), /nothing to delete yet/);
  assert.deepEqual(none.calls, []);
  const broken = harness({ readFails: true });
  assert.equal(await broken.runDeleteSlash("status"), false);
  assert.match(broken.toasts.at(-1),
    /nothing was deleted or changed/);
  const switched = harness({ switchDuringRead: true });
  assert.equal(await switched.runDeleteSlash("status"), false);
  assert.match(switched.toasts.at(-1),
    /The session changed while \/delete status was reading it/);
  assert.deepEqual(switched.deletes, []);
});

test("runner idle: bare still goes to shared deleteSession", async () => {
  const h = harness();
  assert.equal(await h.runDeleteSlash(""), true);
  assert.equal(h.deletes.length, 1);
  assert.equal(h.deletes[0][0].id, "s1");
  assert.deepEqual(h.calls, []);
  const none = harness({ noSession: true });
  assert.equal(await none.runDeleteSlash(""), false);
  assert.match(none.toasts.at(-1),
    /No session to delete yet/);
  assert.deepEqual(none.deletes, []);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app, /Round 170: \/delete status \(also report\)/);
  assert.match(app, /const deleteMatch =/);
  assert.match(app,
    /case "delete": \{[\s\S]*?runDeleteSlash\(rest\)/);
  assert.match(app,
    /delete: "Delete this session/);
  assert.match(app,
    /status reports what would go \(works mid-turn\)/);
  assert.match(app,
    /"Delete status \(change nothing\)",\s*"\/delete status"/);
  assert.match(html, /<kbd>\/delete status<\/kbd>/);
  assert.match(html,
    /acts <strong>immediately mid-turn<\/strong> like <kbd>\/fork status<\/kbd>/);
  assert.match(html, /and \/delete status and \/pin status/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "delete-status"/);
  assert.match(app, /queueSubmit\("\/delete status"\)/);
  assert.match(app, /queueSubmit\("\/delete report"\)/);
  assert.match(app, /queueSubmit\("\/delete"\)/);
  assert.match(checks, /scene=delete-status/);
  assert.match(shots,
    /"compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
