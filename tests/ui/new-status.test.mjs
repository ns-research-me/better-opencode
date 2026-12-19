/* Round 175 new session status mid-turn: starting
 * a named session existed since round 115, but
 * asking what a new session would start with and
 * leave behind (folder, model/mode/variant,
 * nothing copied, draft/staged/queued staying
 * here, whether this build can create at all)
 * meant just doing it, and typed mid-turn every
 * form refused to queue. Now status/report (also
 * /clear status) report that and create/switch
 * nothing, acting immediately mid-turn as a
 * labelled snapshot; creating is unchanged and
 * waits. Parser, status text and runner exercised
 * for real; wiring is static contract; the DEMO
 * scene exercises the real handler in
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

const helperSrc = app.slice(app.indexOf("function parseNewSlash"),
  app.indexOf("async function newSession"));

function harness(opts = {}) {
  const session = opts.noSession ? null : {
    id: "s1", title: opts.title || "Parser hunt",
  };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    renamingSessionId: opts.renaming ? "s1" : null,
    pendingProjectPath: opts.pendingPath || null,
    promptQueue: opts.queue || [],
    attachments: opts.staged || [],
    mode: opts.mode || "build",
    reasoningEffort: opts.reasoningEffort || null,
    caps: {
      createSession: opts.createCap === undefined
        ? null : opts.createCap,
    },
  };
  const toasts = [];
  const created = [];
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "selectedModel", "newSession",
    helperSrc +
    "\nreturn { parseNewSlash, newStatusText," +
    " runNewSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    () => (opts.noModel ? null
      : { id: "preset::model", name: "Chosen Model" }),
    async (title) => { created.push(title); });
  return { ...api, state, session, toasts, created };
}

test("bare/title forms unchanged; status/report join", () => {
  const h = harness();
  assert.deepEqual(h.parseNewSlash(""), { title: null });
  assert.deepEqual(h.parseNewSlash("Parser hunt"),
    { title: "Parser hunt" });
  assert.deepEqual(h.parseNewSlash("status"),
    { status: true, title: null });
  assert.deepEqual(h.parseNewSlash("REPORT"),
    { status: true, title: null });
  /* Only the exact single words are verbs. */
  assert.deepEqual(h.parseNewSlash("status please"),
    { title: "status please" });
  assert.deepEqual(h.parseNewSlash("-- status"),
    { title: "status" });
  assert.deepEqual(h.parseNewSlash("--locked notes"),
    { title: "--locked notes" });
  assert.deepEqual(h.parseNewSlash("--"), { title: "--" });
});

test("bad titles refuse, never truncate, unrepeated", () => {
  const h = harness();
  const err = h.parseNewSlash("x".repeat(195) + "secret").error;
  assert.match(err, /201 characters; the limit is 200/);
  assert.match(err, /no session was started/);
  assert.ok(!err.includes("secret"));
  assert.match(h.parseNewSlash("two\nlines").error,
    /must be one line/);
  assert.match(h.parseNewSlash("-- " + "x".repeat(201)).error,
    /201 characters/);
});

test("status names what would start and stay behind", () => {
  const h = harness({ pendingPath: "/tmp/picked",
    staged: [{ name: "a.png" }] });
  const text = h.newStatusText(h.session, {
    pendingPath: "/tmp/picked", mode: "build",
    modelName: "Chosen Model", staged: 1,
  });
  assert.match(text, /New session status: this session is “Parser hunt”/);
  assert.match(text, /empty session titled “New session”/);
  assert.match(text, /picked folder \/tmp\/picked/);
  assert.match(text, /waiting for the next session/);
  assert.match(text, /currently selected model “Chosen Model”/);
  assert.match(text, /Build mode/);
  assert.match(text, /variant Default/);
  assert.match(text, /Nothing is copied/);
  assert.match(text, /no transcript, task list, recorded usage/);
  assert.match(text, /stays in the sidebar untouched/);
  assert.match(text, /1 staged image stays with this session/);
  assert.match(text, /\/new -- status titles it “status”/);
  assert.match(text, /no model is contacted/);
  assert.match(text, /created and switched nothing/);
  assert.ok(!text.includes("Snapshot only"));
});

test("no session, no picked folder, no model: unnamed", () => {
  const h = harness({ noSession: true });
  const text = h.newStatusText(null, {
    mode: "plan", modelName: null,
    reasoningEffort: "high",
  });
  assert.match(text, /no session is open/);
  assert.match(text, /shell's current project folder/);
  assert.match(text, /status does not read it, so it does not name it/);
  assert.match(text, /no model currently selected/);
  assert.match(text, /Plan mode/);
  assert.match(text, /variant high \(the UI choice\)/);
});

test("cap: demo, absent and unprobed never claimed", () => {
  const h = harness();
  assert.match(h.newStatusText(h.session, { demo: true }),
    /DEMO: creating here is simulated/);
  assert.match(h.newStatusText(h.session,
    { createCap: false }),
    /cannot start sessions yet \(no create_session command\)/);
  assert.match(h.newStatusText(h.session,
    { createCap: null }),
    /not probed yet, so status does not claim/);
  assert.ok(!h.newStatusText(h.session,
    { createCap: true }).includes("create_session"));
});

test("mid-turn snapshot, queue, permission, rename", () => {
  const h = harness();
  const text = h.newStatusText(h.session, {
    turnRunning: true, queued: 2,
    permissionWaiting: true, renaming: true,
  });
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /creating waits until then/);
  assert.match(text, /switches away from the running turn/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /not sent into the new session/);
  assert.match(text, /bound to this session/);
  assert.match(text, /does not answer it/);
  assert.match(text, /sidebar rename is open/);
});

test("runner: status creates and switches nothing", async () => {
  const h = harness();
  assert.equal(await h.runNewSlash("status"), true);
  assert.equal(h.created.length, 0);
  assert.match(h.toasts[0], /New session status:/);
  assert.match(h.toasts[0], /created and switched nothing/);
});

test("runner: status acts mid-turn; creating waits", async () => {
  const h = harness({ turnRunning: true,
    queue: [{ sessionId: "s1" }, { sessionId: "other" }] });
  assert.equal(await h.runNewSlash("report"), true);
  assert.match(h.toasts[0], /Snapshot only/);
  assert.match(h.toasts[0], /1 queued prompt is unaffected/);
  assert.equal(await h.runNewSlash(""), false);
  assert.match(h.toasts[1], /Wait for the current turn/);
  assert.match(h.toasts[1], /\/new status reports/);
  assert.equal(await h.runNewSlash("Parser hunt"), false);
  assert.equal(h.created.length, 0);
});

test("runner: creating still creates, title and bare", async () => {
  const h = harness();
  assert.equal(await h.runNewSlash("Parser hunt"), true);
  assert.equal(await h.runNewSlash(""), true);
  assert.equal(await h.runNewSlash("-- status"), true);
  assert.deepEqual(h.created, ["Parser hunt", null, "status"]);
});

test("runner: rename open and bad title refuse", async () => {
  const h = harness({ renaming: true });
  assert.equal(await h.runNewSlash(""), false);
  assert.match(h.toasts[0], /sidebar rename first/);
  assert.equal(await h.runNewSlash("status"), true);
  assert.match(h.toasts[1], /sidebar rename is open/);
  const bad = harness();
  assert.equal(
    await bad.runNewSlash("x".repeat(195) + "secret"), false);
  assert.match(bad.toasts[0], /201 characters/);
  assert.ok(!bad.toasts[0].includes("secret"));
  assert.equal(h.created.length + bad.created.length, 0);
});

test("create_session probe is recorded, failure propagates", () => {
  assert.match(app, /createSession: null/);
  assert.match(app, /state\.caps\.createSession = true;/);
  assert.match(app,
    /isUnknownCommand\(err, "create_session"\)/);
  assert.match(app, /state\.caps\.createSession = false;/);
  assert.match(app, /throw new Error\("This build cannot start "/);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "new": case "clear": \{/);
  assert.match(app, /runNewSlash\(rest\)/);
  assert.match(app, /new: "New session \\u2014 status reports/);
  assert.match(app, /clear: "New session \(alias of \/new\)/);
  assert.match(app, /"New session status \(change nothing\)"/);
  assert.match(app, /"\/new status"/);
  /* Mid-turn path: status acts, creating waits, custom wins. */
  assert.match(app, /Round 175: \/new status/);
  assert.match(app, /Starting a new session waits for this /);
  assert.match(html, /<kbd>\/new \[status\|title\]<\/kbd>/);
  assert.match(html, /and \/new status and \/clear status and \/init status and \/update status and \/updates report and bare \/update and \/setup status and \/wizard report and \/search status and searching itself and \/help status and opening help itself and \/plan status, bare \/plan and a \/plan prompt queued under Plan \(same for \/build\) and \/stop status and \/shell status;/);
  assert.match(app, /scene === "new-status"/);
  assert.match(shots,
    /"rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=new-status/);
  assert.match(checks, /new status verbs did not fail/);
});
