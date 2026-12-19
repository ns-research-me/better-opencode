/* Round 172 rename status mid-turn: renaming
 * existed since round 93, but asking what this
 * session is titled, whether this build can rename
 * at all, and what a rename would (not) touch meant
 * reading the sidebar by eye or just doing it, and
 * typed mid-turn every form refused to queue, even
 * though renaming is organisation only (core: no
 * updated_at bump, so no sidebar reorder and no
 * stale-session inactivity clock reset) and this session stays
 * open. Now the exact single words status/report
 * report that and change nothing, acting
 * immediately mid-turn as a labelled snapshot of
 * the loaded title, and a title renames mid-turn
 * too; -- status titles it "status", validation
 * mirrors core validate_session_title. Parser,
 * status text and runner exercised for real;
 * wiring is static contract; the DEMO scene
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

const helperSrc = app.slice(app.indexOf("function parseRenameSlash"),
  app.indexOf("function renameForm(s) {"));

function harness(opts = {}) {
  const session = opts.noSession ? null : {
    id: "s1", title: opts.title || "Parser hunt",
    pinned: !!opts.pinned, archived: !!opts.archived,
  };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
    activeSessionId: session ? session.id : null,
    renamingSessionId: opts.renaming ? "s1" : null,
    sessions: session ? [session] : [],
    caps: {
      renameSession: opts.renameCap === undefined
        ? null : opts.renameCap,
    },
  };
  const toasts = [];
  const renames = [];
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "renameSession",
    helperSrc +
    "\nreturn { parseRenameSlash, renameStatusText," +
    " runRenameSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    async (s, title) => {
      renames.push([s.id, title]);
      s.title = title;
    });
  return { ...api, state, session, toasts, renames };
}

test("status/report join; titles and -- status unchanged", () => {
  const h = harness();
  assert.deepEqual(h.parseRenameSlash("status"),
    { action: "status" });
  assert.deepEqual(h.parseRenameSlash("REPORT"),
    { action: "status" });
  assert.deepEqual(h.parseRenameSlash("status please"),
    { action: "rename", title: "status please" });
  assert.deepEqual(h.parseRenameSlash("-- status"),
    { action: "rename", title: "status" });
  assert.deepEqual(h.parseRenameSlash("-- report please"),
    { action: "rename", title: "report please" });
  assert.deepEqual(h.parseRenameSlash("  Parser hunt  "),
    { action: "rename", title: "Parser hunt" });
  assert.deepEqual(h.parseRenameSlash("-- -- status"),
    { action: "rename", title: "-- status" });
});

test("bare, control and over-long refuse unrepeated", () => {
  const h = harness();
  for (const bad of ["", "   ", "--"]) {
    const err = h.parseRenameSlash(bad).error;
    assert.match(err, /Usage: \/rename <new title> or \/rename status/);
    assert.match(err, /nothing was renamed/);
  }
  const ctrl = h.parseRenameSlash("bad\u0007title-secret").error;
  assert.match(ctrl, /one line/);
  assert.match(ctrl, /title is unchanged/);
  assert.ok(!ctrl.includes("secret"));
  const long = h.parseRenameSlash("x".repeat(201)).error;
  assert.match(long, /201 characters; the limit is 200/);
  assert.match(long, /refused, not truncated/);
  /* Counted as characters, like core: 200 astral
   * characters are 400 UTF-16 units and still fit. */
  assert.equal(
    h.parseRenameSlash("\u{1F600}".repeat(200)).title.length, 400);
  assert.match(
    h.parseRenameSlash("\u{1F600}".repeat(201)).error,
    /201 characters/);
});

test("status text idle: title, rules, unprobed cap", () => {
  const h = harness();
  const text = h.renameStatusText(h.session, {});
  assert.match(text, /^Rename status: this session is titled “Parser hunt”/);
  assert.match(text, /\(11 of 200 characters; neither pinned nor archived\)/);
  assert.match(text, /organisation, not activity/);
  assert.match(text, /would not reorder the sidebar list/);
  assert.match(text, /reset the stale-session inactivity clock/);
  assert.match(text, /messages, the task list, recorded usage/);
  assert.match(text, /this session stays open/);
  assert.match(text, /\/rename -- status titles it “status”/);
  assert.match(text, /another session is a sidebar job/);
  assert.match(text, /not probed yet/);
  assert.match(text, /rename_session/);
  assert.match(text, /nothing was renamed/);
  assert.ok(!text.includes("Snapshot only"));
  assert.ok(!text.includes("queued prompt"));
});

test("status text: pinned/archived, capable, incapable, demo", () => {
  const pinned = harness({ pinned: true });
  assert.match(pinned.renameStatusText(pinned.session,
    { renameCap: true }), /pinned \(not archived\)/);
  assert.ok(!pinned.renameStatusText(pinned.session,
    { renameCap: true }).includes("not probed"));
  const archived = harness({ archived: true });
  const incapable = archived.renameStatusText(archived.session,
    { renameCap: false, renaming: true,
      permissionWaiting: true });
  assert.match(incapable, /archived \(not pinned\)/);
  assert.match(incapable,
    /cannot rename sessions yet \(no rename_session command\)/);
  assert.match(incapable, /title would stay unchanged/);
  assert.match(incapable, /A sidebar rename is open/);
  assert.match(incapable,
    /A permission prompt is waiting; status does not answer it/);
  const demo = harness({ demo: true });
  assert.match(demo.renameStatusText(demo.session,
    { demo: true }), /DEMO: renaming here is simulated/);
});

test("status text mid-turn: snapshot, queued kept bound", () => {
  const h = harness();
  const one = h.renameStatusText(h.session,
    { turnRunning: true, queued: 1 });
  assert.match(one, /Snapshot only: a turn is running/);
  assert.match(one, /title as loaded at this moment/);
  assert.match(one, /\/rename <title> still works now/);
  assert.match(one,
    /running turn, its prompt, model and mode are untouched/);
  assert.match(one,
    /1 queued prompt is unaffected and stays bound to this session; renaming does not drop or retarget it\./);
  const two = h.renameStatusText(h.session,
    { turnRunning: true, queued: 2 });
  assert.match(two,
    /2 queued prompts are unaffected and stay bound to this session; renaming does not drop or retarget them\./);
  const none = h.renameStatusText(h.session,
    { turnRunning: true, queued: 0 });
  assert.match(none, /Snapshot only/);
  assert.ok(!none.includes("queued prompt"));
});

test("status text: no session", () => {
  const h = harness({ noSession: true });
  assert.match(h.renameStatusText(null, {}),
    /no session is open, so there is nothing to rename/);
  assert.match(h.renameStatusText(null,
    { turnRunning: true, queued: 1 }),
    /Snapshot only/);
});

test("runner mid-turn: status reads loaded title, renames nothing", async () => {
  const h = harness({ demo: true, turnRunning: true,
    pendingPermission: true,
    queue: [{ sessionId: "s1" }, { sessionId: "other" }] });
  assert.equal(await h.runRenameSlash("status"), true);
  assert.deepEqual(h.renames, []);
  assert.equal(h.session.title, "Parser hunt");
  assert.match(h.toasts.at(-1), /Snapshot only/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected/);
  assert.equal(h.state.promptQueue.length, 2);
  assert.equal(await h.runRenameSlash("report"), true);
  assert.deepEqual(h.renames, []);
});

test("runner mid-turn: a title and -- status rename now", async () => {
  const h = harness({ turnRunning: true,
    pendingPermission: true,
    queue: [{ sessionId: "s1" }] });
  assert.equal(await h.runRenameSlash("New name"), true);
  assert.deepEqual(h.renames, [["s1", "New name"]]);
  assert.equal(h.session.title, "New name");
  assert.equal(h.state.promptQueue.length, 1);
  assert.equal(await h.runRenameSlash("-- status"), true);
  assert.equal(h.session.title, "status");
  assert.equal(await h.runRenameSlash("status please"), true);
  assert.equal(h.session.title, "status please");
});

test("runner: same title, bad forms refuse, rename nothing", async () => {
  const h = harness({ turnRunning: true });
  assert.equal(await h.runRenameSlash("Parser hunt"), false);
  assert.match(h.toasts.at(-1), /already titled “Parser hunt”/);
  for (const bad of ["", "--", "bad\u0007title-secret",
                     "x".repeat(201)]) {
    assert.equal(await h.runRenameSlash(bad), false, bad);
    assert.ok(!h.toasts.at(-1).includes("secret"));
  }
  assert.deepEqual(h.renames, []);
  assert.equal(h.session.title, "Parser hunt");
});

test("runner idle: status, no session, open sidebar rename", async () => {
  const h = harness();
  assert.equal(await h.runRenameSlash("status"), true);
  assert.ok(!h.toasts.at(-1).includes("Snapshot only"));
  assert.deepEqual(h.renames, []);
  assert.equal(await h.runRenameSlash("Idle name"), true);
  assert.deepEqual(h.renames, [["s1", "Idle name"]]);
  const none = harness({ noSession: true });
  assert.equal(await none.runRenameSlash("status"), false);
  assert.match(none.toasts.at(-1), /nothing to rename yet/);
  assert.equal(await none.runRenameSlash("Name"), false);
  assert.match(none.toasts.at(-1), /No session to rename yet/);
  const renaming = harness({ renaming: true, turnRunning: true });
  assert.equal(await renaming.runRenameSlash("Name"), false);
  assert.match(renaming.toasts.at(-1),
    /Finish or cancel the sidebar rename first/);
  assert.deepEqual(renaming.renames, []);
  /* Status still reports beside an open rename. */
  assert.equal(await renaming.runRenameSlash("status"), true);
  assert.match(renaming.toasts.at(-1),
    /A sidebar rename is open/);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app, /Round 172: \/rename \[status\|<title>\] acts/);
  assert.match(app, /const renameMatch =/);
  assert.match(app,
    /case "rename": \{[\s\S]*?runRenameSlash\(rest\)/);
  assert.match(app,
    /rename: "Rename this session \\u2014 status, or a new title follows \(works mid-turn; -- status titles it status\)"/);
  assert.match(app,
    /"Rename status \(change nothing\)",\s*"\/rename status"/);
  assert.match(html, /<kbd>\/rename \[status\|&lt;title&gt;\]<\/kbd>/);
  assert.match(html,
    /both status and a title act <strong>immediately mid-turn<\/strong> like <kbd>\/pin<\/kbd>/);
  assert.match(html, /and \/rename status and \/rename &lt;title&gt;/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "rename-status"/);
  assert.match(app, /queueSubmit\("\/rename status"\)/);
  assert.match(app, /queueSubmit\("\/rename report"\)/);
  assert.match(app, /queueSubmit\("\/rename Parser hunt"\)/);
  assert.match(app, /queueSubmit\("\/rename -- status"\)/);
  assert.match(checks, /scene=rename-status/);
  assert.match(shots,
    /"delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
