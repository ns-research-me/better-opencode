/* Round 169 fork status mid-turn: forking existed
 * since round 93 and branching from a prompt since
 * round 141, but asking what a fork would copy — how
 * many stored messages/prompts, whether the task list
 * and pin/archive state carry, whether this build can
 * fork at all — meant forking and reading the toast,
 * and mid-turn every form refused to queue. Now the
 * exact single words status/report report that and
 * change nothing, acting immediately mid-turn as a
 * labelled snapshot of the stored history; forking
 * itself still waits, because it opens the branch.
 * Parser, status text and runner exercised for real;
 * wiring is static contract; the DEMO scene exercises
 * the real handler in check-ui.mjs. UI-only: no
 * core/CLI/shell change (shell still uncompiled on
 * this VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseForkSlash"),
  app.indexOf("/* Fork = branch this conversation"));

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
    caps: { forkSession: opts.forkCap === undefined
      ? null : opts.forkCap },
  };
  const toasts = [];
  const calls = [];
  const forks = [];
  const make = new Function("compactionSummaryBody",
    "state", "toast", "DEMO", "invoke", "errText",
    "activeSession", "forkSession",
    helperSrc +
    "\nreturn { parseForkSlash, forkStatusText," +
    " runForkSlash };");
  const api = make(
    (m) => m && m.role === "user" &&
      String(m.content || "").startsWith("[Context summary")
      ? "summary" : null,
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
    async (...args) => { forks.push(args); });
  return { ...api, state, session, toasts, calls, forks };
}

test("status/report join; title forms unchanged", () => {
  const h = harness();
  assert.deepEqual(h.parseForkSlash("status"),
    { action: "status", title: null });
  assert.deepEqual(h.parseForkSlash("REPORT"),
    { action: "status", title: null });
  assert.deepEqual(h.parseForkSlash("status please"),
    { action: "full", title: "status please" });
  assert.deepEqual(h.parseForkSlash("-- status"),
    { action: "full", title: "status" });
  assert.deepEqual(h.parseForkSlash(""),
    { action: "full", title: null });
  assert.deepEqual(h.parseForkSlash("prompt 2 Branch"),
    { action: "prompt", prompt: 2, title: "Branch" });
  const err = h.parseForkSlash("prompt frobnicate-secret").error;
  assert.match(err, /Usage: \/fork \[title\] or \/fork prompt/);
  assert.match(err, /\/fork status/);
  assert.ok(!err.includes("secret"));
});

test("status text idle: counts, rules, unprobed cap", () => {
  const h = harness({ pinned: true,
    worktree: "boc/parser-experiment" });
  const text = h.forkStatusText(h.session, MESSAGES, {});
  assert.match(text, /^Fork status: “Parser hunt”/);
  /* The compaction summary is a stored message but
   * not a prompt: 5 messages, 2 prompts. */
  assert.match(text,
    /would copy 5 stored messages across 2 prompts/);
  assert.match(text, /the task list copies on a full fork/);
  assert.match(text, /recorded usage never copies/);
  assert.match(text, /This session is pinned, but a fork/);
  assert.match(text, /inherits neither state/);
  assert.match(text, /share this session's worktree checkout/);
  assert.match(text, /prompt 2 is the full history/);
  assert.match(text, /not probed yet/);
  assert.match(text, /no fork was created/);
  assert.ok(!text.includes("Snapshot only"));
  assert.ok(!text.includes("queued prompt"));
});

test("status text mid-turn: snapshot, queued uncopied", () => {
  const h = harness();
  const text = h.forkStatusText(h.session, MESSAGES,
    { demo: true, turnRunning: true, queued: 1 });
  assert.match(text, /DEMO: forking here is simulated/);
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /stored history at this moment/);
  assert.match(text, /forking waits until then/);
  assert.match(text,
    /1 queued prompt is unaffected and not copied — it stays bound to this session and has not been sent or stored yet\./);
  const two = h.forkStatusText(h.session, MESSAGES,
    { turnRunning: true, queued: 2 });
  assert.match(two,
    /2 queued prompts are unaffected and not copied — they stay bound to this session and have not been sent or stored yet\./);
  const none = h.forkStatusText(h.session, MESSAGES,
    { turnRunning: true, queued: 0 });
  assert.match(none, /Snapshot only/);
  assert.ok(!none.includes("queued prompt"));
});

test("status text: no session, empty, incapable build", () => {
  const h = harness();
  assert.match(h.forkStatusText(null, [], {}),
    /no session is open, so there is nothing to fork/);
  const empty = h.forkStatusText(h.session, [],
    { forkCap: false });
  assert.match(empty, /would copy 0 stored messages/);
  assert.match(empty, /across 0 prompts/);
  assert.match(empty, /no branch point/);
  assert.match(empty,
    /cannot fork sessions yet \(no fork_session command\)/);
  assert.match(empty, /would refuse and copy nothing/);
  const capable = h.forkStatusText(h.session, MESSAGES,
    { forkCap: true });
  assert.ok(!capable.includes("not probed"));
  assert.ok(!capable.includes("cannot fork"));
});

test("runner mid-turn: status only reads, forks nothing", async () => {
  const h = harness({ demo: true, turnRunning: true,
    pendingPermission: true, queue: [{}] });
  assert.equal(await h.runForkSlash("status"), true);
  assert.deepEqual(h.calls,
    [["list_messages", { sessionId: "s1" }]]);
  assert.deepEqual(h.forks, []);
  assert.match(h.toasts.at(-1), /Snapshot only/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected and not copied/);
  assert.equal(h.state.promptQueue.length, 1);
  assert.equal(await h.runForkSlash("report"), true);
  assert.equal(h.calls.length, 2);
  assert.deepEqual(h.forks, []);
});

test("runner mid-turn: forking forms wait, invoke nothing", async () => {
  const h = harness({ turnRunning: true });
  for (const arg of ["", "Try the other fix", "prompt 1",
                     "-- status"]) {
    assert.equal(await h.runForkSlash(arg), false, arg);
    assert.match(h.toasts.at(-1),
      /Wait for the current turn to finish before \/fork/);
    assert.match(h.toasts.at(-1),
      /\/fork status reports what would be copied now/);
  }
  assert.deepEqual(h.calls, []);
  assert.deepEqual(h.forks, []);
});

test("runner idle: status, no session, read failure, switch", async () => {
  const h = harness();
  assert.equal(await h.runForkSlash("status"), true);
  assert.ok(!h.toasts.at(-1).includes("Snapshot only"));
  assert.deepEqual(h.forks, []);
  const none = harness({ noSession: true });
  assert.equal(await none.runForkSlash("status"), false);
  assert.match(none.toasts.at(-1), /nothing to fork yet/);
  assert.deepEqual(none.calls, []);
  const broken = harness({ readFails: true });
  assert.equal(await broken.runForkSlash("status"), false);
  assert.match(broken.toasts.at(-1),
    /nothing was forked or changed/);
  const switched = harness({ switchDuringRead: true });
  assert.equal(await switched.runForkSlash("status"), false);
  assert.match(switched.toasts.at(-1),
    /The session changed while \/fork status was reading it/);
  assert.deepEqual(switched.forks, []);
});

test("runner idle: forking forms unchanged", async () => {
  const h = harness();
  assert.equal(await h.runForkSlash("Branch title"), true);
  assert.equal(h.forks.length, 1);
  assert.equal(h.forks[0][1], "Branch title");
  assert.equal(await h.runForkSlash("prompt 1"), true);
  assert.equal(h.forks.length, 2);
  assert.equal(h.forks[1][2].prompt, 1);
  assert.equal(
    await h.runForkSlash("prompt frobnicate-secret"), false);
  assert.ok(!h.toasts.at(-1).includes("secret"));
  assert.equal(h.forks.length, 2);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app, /Round 169: \/fork status \(also report\)/);
  assert.match(app, /const forkMatch =/);
  assert.match(app,
    /case "fork": \{[\s\S]*?runForkSlash\(rest\)/);
  assert.match(app,
    /fork: "Fork this session — optional title, or prompt <n>/);
  assert.match(app, /status reports what would be copied/);
  assert.match(app,
    /"Fork status \(change nothing\)", "\/fork status"/);
  assert.match(html, /<kbd>\/fork status<\/kbd>/);
  assert.match(html,
    /acts <strong>immediately mid-turn<\/strong> like <kbd>\/compact preview<\/kbd>/);
  assert.match(html, /and \/fork status and \/delete status and \/pin status/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "fork-status"/);
  assert.match(app, /queueSubmit\("\/fork status"\)/);
  assert.match(app, /queueSubmit\("\/fork report"\)/);
  assert.match(app, /queueSubmit\("\/fork prompt 1"\)/);
  assert.match(app, /queueSubmit\("\/fork -- status"\)/);
  assert.match(checks, /scene=fork-status/);
  assert.match(shots,
    /"export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
