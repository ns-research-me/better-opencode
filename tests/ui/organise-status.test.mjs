/* Round 171 organise status mid-turn: organising
 * existed since round 101, but asking what state
 * this session is in and what the bare verb would
 * do — pinning unarchives, archiving unpins and
 * switches to the next active session, whether
 * this build can organise at all — meant reading
 * the sidebar badges by eye or just doing it, and
 * typed mid-turn every form refused to queue, even
 * pin/unpin/unarchive, which switch nothing. Now
 * the exact single words status/report report that
 * and change nothing, acting immediately mid-turn
 * as a labelled snapshot of the loaded state; bare
 * pin/unpin/unarchive act mid-turn too, bare
 * /archive still waits. Parser, status text and
 * runner exercised for real; wiring is static
 * contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no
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

const helperSrc = app.slice(app.indexOf("function parseOrganiseSlash"),
  app.indexOf("function renameForm(s) {"));

function harness(opts = {}) {
  const session = opts.noSession ? null : {
    id: "s1", title: "Parser hunt",
    pinned: !!opts.pinned, archived: !!opts.archived,
  };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
    activeSessionId: session ? session.id : null,
    renamingSessionId: opts.renaming ? "s1" : null,
    showArchived: !!opts.showArchived,
    sessions: session
      ? [session, ...(opts.others || [])] : (opts.others || []),
    caps: {
      pinSession: opts.pinCap === undefined ? null : opts.pinCap,
      archiveSession: opts.archiveCap === undefined
        ? null : opts.archiveCap,
    },
  };
  const toasts = [];
  const pins = [];
  const archives = [];
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "setPinSession", "setArchiveSession",
    helperSrc +
    "\nreturn { parseOrganiseSlash, organiseStatusText," +
    " runOrganiseSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    async (s, pinned) => { pins.push([s.id, pinned]); },
    async (s, archived) => { archives.push([s.id, archived]); });
  return { ...api, state, session, toasts, pins, archives };
}

test("status/report join all four; bare unchanged, words refuse", () => {
  const h = harness();
  for (const verb of ["pin", "unpin", "archive", "unarchive"]) {
    assert.deepEqual(h.parseOrganiseSlash(verb, "status"),
      { action: "status" }, verb);
    assert.deepEqual(h.parseOrganiseSlash(verb, "REPORT"),
      { action: "status" }, verb);
    assert.deepEqual(h.parseOrganiseSlash(verb, ""),
      { action: "apply" }, verb);
    for (const bad of ["status please", "-- status",
                       "frobnicate-secret", "s1"]) {
      const err = h.parseOrganiseSlash(verb, bad).error;
      assert.match(err,
        new RegExp("Usage: /" + verb + " or /" + verb + " status"));
      assert.match(err, /nothing was changed/);
      assert.ok(!err.includes("secret"));
    }
  }
});

test("status text idle: archive effect, counts, unprobed cap", () => {
  const h = harness();
  const text = h.organiseStatusText("archive", h.session,
    { loadedCount: 5, pinnedCount: 2, archivedCount: 1,
      nextTitle: "Add MCP connect" });
  assert.match(text, /^Archive status: “Parser hunt”/);
  assert.match(text, /currently neither pinned nor archived/);
  assert.match(text,
    /bare \/archive would archive it and switch to “Add MCP connect”/);
  assert.match(text, /nothing is deleted/);
  assert.match(text, /that section is currently hidden/);
  assert.match(text,
    /Loaded list: 2 pinned, 1 archived of 5 loaded/);
  assert.match(text, /status fetched nothing/);
  assert.match(text, /not probed yet/);
  assert.match(text, /set_session_archived/);
  assert.match(text,
    /nothing was pinned, unpinned, archived or unarchived/);
  assert.ok(!text.includes("Snapshot only"));
  assert.ok(!text.includes("queued prompt"));
});

test("status text: pin/unpin/unarchive effects by state", () => {
  const archived = harness({ archived: true });
  const pin = archived.organiseStatusText("pin",
    archived.session, {});
  assert.match(pin, /currently archived \(not pinned\)/);
  assert.match(pin,
    /pin it to the top of the\s+sidebar and unarchive it \(never both\)/);
  assert.match(pin, /set_session_pinned/);
  const unarchive = archived.organiseStatusText("unarchive",
    archived.session, { archiveCap: true });
  assert.match(unarchive,
    /return it to the\s+active list, keeping it open/);
  assert.match(unarchive, /would\s+not pin it/);
  assert.ok(!unarchive.includes("not probed"));
  const pinned = harness({ pinned: true });
  const unpin = pinned.organiseStatusText("unpin",
    pinned.session, {});
  assert.match(unpin, /currently pinned \(not archived\)/);
  assert.match(unpin, /remove the pin/);
  assert.match(unpin, /would\s+not archive it/);
  const archivePinned = pinned.organiseStatusText("archive",
    pinned.session, { nextTitle: null, showArchived: true });
  assert.match(archivePinned,
    /archive it and unpin it \(never both\)/);
  assert.match(archivePinned, /leave the empty state/);
  assert.match(archivePinned, /currently shown/);
});

test("status text: already in that state says bare calls nothing", () => {
  const pinned = harness({ pinned: true });
  assert.match(pinned.organiseStatusText("pin",
    pinned.session, {}),
    /already pinned\s+and call nothing/);
  const plain = harness();
  assert.match(plain.organiseStatusText("unpin",
    plain.session, {}), /not pinned and\s+call nothing/);
  assert.match(plain.organiseStatusText("unarchive",
    plain.session, {}), /not\s+archived and call nothing/);
  const archived = harness({ archived: true });
  assert.match(archived.organiseStatusText("archive",
    archived.session, {}),
    /already\s+archived and call nothing/);
});

test("status text mid-turn: snapshot, queued kept, verb split", () => {
  const h = harness();
  const archive = h.organiseStatusText("archive", h.session,
    { demo: true, turnRunning: true, queued: 1,
      permissionWaiting: true });
  assert.match(archive, /DEMO: organising here is simulated/);
  assert.match(archive, /Snapshot only: a turn is running/);
  assert.match(archive,
    /pin\/archive state as loaded at this\s+moment/);
  assert.match(archive,
    /archiving waits until it finishes, because\s+it switches/);
  assert.match(archive,
    /1 queued prompt is unaffected by status and stays bound to this session; organising does not drop it\./);
  assert.match(archive,
    /A permission prompt is waiting; status\s+does not answer it/);
  const pin = h.organiseStatusText("pin", h.session,
    { turnRunning: true, queued: 2 });
  assert.match(pin, /bare \/pin still works now/);
  assert.match(pin,
    /2 queued prompts are unaffected by status and stay bound to this session; organising does not drop them\./);
  const none = h.organiseStatusText("pin", h.session,
    { turnRunning: true, queued: 0 });
  assert.match(none, /Snapshot only/);
  assert.ok(!none.includes("queued prompt"));
});

test("status text: no session, incapable, renaming", () => {
  const h = harness();
  assert.match(h.organiseStatusText("pin", null, {}),
    /no session is open, so\s+there is nothing to pin/);
  const incapable = h.organiseStatusText("archive", h.session,
    { archiveCap: false, renaming: true });
  assert.match(incapable,
    /cannot archive sessions\s+yet \(no set_session_archived command\)/);
  assert.match(incapable, /would refuse and change nothing/);
  assert.match(incapable,
    /A sidebar rename is open, so bare \/archive\s+would refuse/);
  const capable = h.organiseStatusText("pin", h.session,
    { pinCap: true });
  assert.ok(!capable.includes("not probed"));
  assert.ok(!capable.includes("cannot pin"));
});

test("runner mid-turn: status reads loaded state, applies nothing", async () => {
  const h = harness({ demo: true, turnRunning: true,
    pendingPermission: true,
    queue: [{ sessionId: "s1" }],
    others: [{ id: "s2", title: "Next one", pinned: true },
             { id: "s3", title: "Old one", archived: true }] });
  assert.equal(await h.runOrganiseSlash("archive", "status"), true);
  assert.deepEqual(h.pins, []);
  assert.deepEqual(h.archives, []);
  assert.match(h.toasts.at(-1), /Snapshot only/);
  assert.match(h.toasts.at(-1),
    /switch to “Next one”/);
  assert.match(h.toasts.at(-1),
    /Loaded list: 1 pinned, 1 archived of 3 loaded/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected by status/);
  assert.equal(h.state.promptQueue.length, 1);
  assert.equal(await h.runOrganiseSlash("pin", "report"), true);
  assert.deepEqual(h.pins, []);
  assert.deepEqual(h.archives, []);
});

test("runner mid-turn: bare pin/unpin/unarchive act, archive waits", async () => {
  const h = harness({ turnRunning: true });
  assert.equal(await h.runOrganiseSlash("pin", ""), true);
  assert.deepEqual(h.pins, [["s1", true]]);
  assert.equal(await h.runOrganiseSlash("archive", ""), false);
  assert.deepEqual(h.archives, []);
  assert.match(h.toasts.at(-1),
    /Wait for the current turn to finish before \/archive/);
  assert.match(h.toasts.at(-1), /\/archive status reports/);
  const archived = harness({ archived: true, turnRunning: true });
  assert.equal(
    await archived.runOrganiseSlash("unarchive", ""), true);
  assert.deepEqual(archived.archives, [["s1", false]]);
  const pinned = harness({ pinned: true, turnRunning: true });
  assert.equal(await pinned.runOrganiseSlash("unpin", ""), true);
  assert.deepEqual(pinned.pins, [["s1", false]]);
});

test("runner: bad words and already-state refuse, apply nothing", async () => {
  const h = harness({ pinned: true, turnRunning: true });
  for (const arg of ["status please", "-- status",
                     "frobnicate-secret"]) {
    assert.equal(await h.runOrganiseSlash("pin", arg), false, arg);
    assert.match(h.toasts.at(-1), /Usage: \/pin or \/pin status/);
    assert.ok(!h.toasts.at(-1).includes("secret"));
  }
  assert.equal(await h.runOrganiseSlash("pin", ""), false);
  assert.match(h.toasts.at(-1), /already pinned/);
  assert.equal(await h.runOrganiseSlash("unarchive", ""), false);
  assert.match(h.toasts.at(-1), /not archived/);
  assert.deepEqual(h.pins, []);
  assert.deepEqual(h.archives, []);
});

test("runner idle: status, no session, rename, bare archive", async () => {
  const h = harness();
  assert.equal(await h.runOrganiseSlash("archive", "status"), true);
  assert.ok(!h.toasts.at(-1).includes("Snapshot only"));
  assert.deepEqual(h.archives, []);
  assert.equal(await h.runOrganiseSlash("archive", ""), true);
  assert.deepEqual(h.archives, [["s1", true]]);
  const none = harness({ noSession: true });
  assert.equal(await none.runOrganiseSlash("pin", "status"), false);
  assert.match(none.toasts.at(-1), /nothing to pin yet/);
  assert.equal(await none.runOrganiseSlash("pin", ""), false);
  assert.match(none.toasts.at(-1), /No session to pin yet/);
  const renaming = harness({ renaming: true });
  assert.equal(await renaming.runOrganiseSlash("pin", ""), false);
  assert.match(renaming.toasts.at(-1),
    /Finish or cancel the sidebar rename first/);
  assert.deepEqual(renaming.pins, []);
  /* Status still reports beside an open rename. */
  assert.equal(
    await renaming.runOrganiseSlash("pin", "status"), true);
  assert.match(renaming.toasts.at(-1),
    /A sidebar rename is open/);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app, /Round 171: \/pin\|unpin\|archive\|unarchive status/);
  assert.match(app, /const organiseMatch =/);
  assert.match(app,
    /case "pin": case "unpin": case "archive": case "unarchive": \{[\s\S]*?runOrganiseSlash\(name, rest, busy\)/);
  assert.match(app, /pin: "Pin this session to the top/);
  assert.match(app,
    /archive: "Archive this session \(nothing is deleted\)/);
  assert.match(app, /status reports the pin\/archive state \(works mid-turn; archiving waits\)/);
  assert.match(app,
    /"Pin\/archive status \(change nothing\)",\s*"\/pin status"/);
  assert.match(html, /<kbd>\/pin · \/archive<\/kbd>/);
  assert.match(html, /<kbd>\/archive status<\/kbd>/);
  assert.match(html,
    /acts <strong>immediately mid-turn<\/strong> like <kbd>\/delete status<\/kbd>/);
  assert.match(html, /and \/archive status and \/unarchive status/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "organise-status"/);
  assert.match(app, /queueSubmit\("\/archive status"\)/);
  assert.match(app, /queueSubmit\("\/pin report"\)/);
  assert.match(app, /queueSubmit\("\/pin"\)/);
  assert.match(app, /queueSubmit\("\/archive"\)/);
  assert.match(checks, /scene=organise-status/);
  assert.match(shots,
    /"fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
