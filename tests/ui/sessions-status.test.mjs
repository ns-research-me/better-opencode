/* Round 163 session library status by typing: bare
 * /sessions opened search and a name switched (round
 * 116), but the library itself was not reportable and
 * mid-turn every form refused to queue, exactly when
 * checking it beside a long turn matters. Now
 * /sessions [status|title-or-id] (alias /resume):
 * status/report report only the sessions already
 * loaded in the sidebar list (counts as loaded, an
 * empty list not proof none are stored), fetching
 * nothing, searching no message bodies and switching
 * nothing, and act immediately mid-turn; bare and a
 * title/id are unchanged and wait with text kept.
 * Resolver, status text and runner exercised for
 * real; wiring is static contract; the DEMO scene
 * exercises the real handler in check-ui.mjs. UI-only:
 * no core/CLI/shell change (shell still uncompiled on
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

const helperSrc = app.slice(app.indexOf("function resolveResumeSlash"),
  app.indexOf("/* The one resume switch"));

const SESSIONS = [
  { id: "11111111-aaaa", title: "Fix the failing parser test",
    project_path: "~/projects/parser", pinned: true },
  { id: "22222222-bbbb", title: "Add MCP one-click connect",
    project_path: "~/projects/parser" },
  { id: "33333333-cccc", title: "parser experiment",
    project_path: "~/projects/parser.boc-worktrees/parser-experiment",
    worktree_branch: "boc/parser-experiment", archived: true },
];

function harness(opts = {}) {
  const state = {
    sessions: opts.sessions === undefined
      ? SESSIONS.map((x) => ({ ...x })) : opts.sessions,
    activeSessionId: opts.activeId === undefined
      ? "11111111-aaaa" : opts.activeId,
    showArchived: !!opts.showArchived,
    turnInFlight: !!opts.turnRunning,
    sending: !!opts.turnRunning,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const announced = [];
  let pickers = 0;
  const resumed = [];
  const make = new Function("state", "toast", "announce",
    "DEMO", "openSessionSearch", "resumeSession", "errText",
    helperSrc +
    "\nreturn { resolveResumeSlash, sessionsStatusText," +
    " runSessionsSlash };");
  const api = make(state,
    (msg) => toasts.push(msg),
    (msg) => announced.push(msg), !!opts.demo,
    () => { pickers += 1; },
    (session) => { resumed.push(session.id); return true; },
    (err) => String(err));
  return { ...api, state, toasts, announced, resumed,
    pickers: () => pickers };
}

test("status/report are verbs; bare and names unchanged", () => {
  const h = harness();
  for (const arg of ["status", "STATUS", " report "]) {
    assert.deepEqual(h.resolveResumeSlash(arg, SESSIONS),
      { action: "status" }, arg);
  }
  assert.deepEqual(h.resolveResumeSlash("", SESSIONS),
    { picker: true });
  assert.equal(h.resolveResumeSlash("demo-x", SESSIONS).error
    .includes("No listed session matches"), true);
  assert.equal(
    h.resolveResumeSlash("22222222-bbbb", SESSIONS).session.id,
    "22222222-bbbb");
  /* Only the exact single words are verbs: a longer
   * phrase is still a title query, refused unrepeated. */
  const err = h.resolveResumeSlash("status please",
    SESSIONS).error;
  assert.match(err, /No listed session matches/);
  assert.ok(!err.includes("status please"),
    "argument must not be echoed");
  /* Status works with nothing loaded, too. */
  assert.deepEqual(h.resolveResumeSlash("status", []),
    { action: "status" });
});

test("a session titled status is reached by its exact id", () => {
  const h = harness();
  const rows = [
    { id: "aaaaaaaa-1", title: "status" },
    { id: "bbbbbbbb-2", title: "report" },
  ];
  assert.deepEqual(h.resolveResumeSlash("status", rows),
    { action: "status" });
  assert.equal(
    h.resolveResumeSlash("aaaaaaaa-1", rows).session.id,
    "aaaaaaaa-1");
  assert.equal(
    h.resolveResumeSlash("bbbbbbbb", rows).session.id,
    "bbbbbbbb-2");
});

test("status text: counts, open session, visible position", () => {
  const h = harness();
  const text = h.sessionsStatusText(SESSIONS, {
    activeId: "11111111-aaaa", demo: true });
  assert.match(text,
    /^Sessions: 3 loaded \(2 active, 1 pinned, 1 archived, archived section hidden, 1 worktree-bound\); 2 visible in the sidebar;/);
  assert.match(text,
    /open is “Fix the failing parser test” \[11111111\] \(pinned\), 1 of 2 visible in sidebar order\./);
  assert.match(text,
    /Status only reports the sessions already loaded/);
  assert.match(text, /fetches nothing, searches no message bodies/);
  assert.match(text, /counts are as loaded/);
  assert.match(text, /DEMO: mock sessions/);
  assert.ok(!text.includes("queued prompt"));
  assert.ok(!text.includes("wait until"));
});

test("status text: shown section, archived open, no open", () => {
  const h = harness();
  const shown = h.sessionsStatusText(SESSIONS, {
    activeId: "33333333-cccc", showArchived: true });
  assert.match(shown, /archived section shown/);
  assert.match(shown, /3 visible in the sidebar/);
  assert.match(shown,
    /open is “parser experiment” \[33333333\] \(archived\), 3 of 3 visible/);
  /* Archived open stays visible with the section hidden. */
  const hidden = h.sessionsStatusText(SESSIONS, {
    activeId: "33333333-cccc" });
  assert.match(hidden, /3 visible in the sidebar/);
  assert.match(h.sessionsStatusText(SESSIONS, {}),
    /no session open yet/);
  assert.match(
    h.sessionsStatusText(SESSIONS, { activeId: "gone" }),
    /the open session is not in the loaded list/);
});

test("status text: empty is not proof none are stored", () => {
  const h = harness();
  const text = h.sessionsStatusText([], {});
  assert.match(text,
    /no sessions are loaded in the sidebar list — that is not proof none are stored/);
  assert.match(text, /may not have loaded yet/);
  assert.match(h.sessionsStatusText(null, {}),
    /no sessions are loaded/);
});

test("status text: mid-turn waits named, queued unaffected", () => {
  const h = harness();
  const text = h.sessionsStatusText(SESSIONS, {
    activeId: "11111111-aaaa", turnRunning: true,
    queued: 2 });
  assert.match(text,
    /Bare \/sessions and a title\/id wait until this turn finishes\./);
  assert.match(text,
    /2 queued prompts are unaffected — they send in the session they were queued under\./);
  const one = h.sessionsStatusText(SESSIONS,
    { turnRunning: true, queued: 1 });
  assert.match(one,
    /1 queued prompt is unaffected — it sends in the session it was queued under\./);
});

test("status text does not reorder the loaded list", () => {
  const h = harness();
  const rows = [
    { id: "archived-1", title: "Old", archived: true },
    { id: "pinned-1", title: "Top", pinned: true },
    { id: "plain-1", title: "Mid" },
  ];
  const text = h.sessionsStatusText(rows, {
    activeId: "plain-1", showArchived: true });
  assert.match(text, /2 of 3 visible in sidebar order/);
  assert.deepEqual(rows.map((x) => x.id),
    ["archived-1", "pinned-1", "plain-1"]);
});

test("runner: status switches/opens nothing, announces", () => {
  const h = harness({ demo: true });
  assert.equal(h.runSessionsSlash("status"), true);
  assert.match(h.toasts.at(-1), /^Sessions: 3 loaded/);
  assert.equal(h.announced.at(-1), h.toasts.at(-1));
  assert.equal(h.pickers(), 0);
  assert.deepEqual(h.resumed, []);
  assert.equal(h.state.activeSessionId, "11111111-aaaa");
  assert.equal(h.runSessionsSlash("report"), true);
  assert.equal(h.runSessionsSlash("frobnicate-secret"),
    false);
  assert.ok(!h.toasts.at(-1).includes("frobnicate"));
  assert.deepEqual(h.resumed, []);
});

test("runner: bare opens search, a name still resumes", () => {
  const h = harness();
  assert.equal(h.runSessionsSlash(""), true);
  assert.equal(h.pickers(), 1);
  assert.equal(h.runSessionsSlash("mcp connect"), true);
  assert.deepEqual(h.resumed, ["22222222-bbbb"]);
});

test("runner: mid-turn state reaches the report", () => {
  const h = harness({ turnRunning: true, queue: [{}] });
  assert.equal(h.runSessionsSlash("status"), true);
  assert.match(h.toasts.at(-1), /wait until this turn finishes/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected/);
  assert.deepEqual(h.resumed, []);
  assert.equal(h.pickers(), 0);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app,
    /Round 163: \/sessions \(alias \/resume\) status/);
  assert.match(app, /const sessionsMatch =/);
  assert.match(app,
    /case "sessions": case "resume": \{[\s\S]*?runSessionsSlash\(rest\)/);
  assert.match(app,
    /add\("action", "Session library status", "\/sessions status"/);
  assert.match(app,
    /sessions: "Sessions \\u2014 status reports the loaded list \(works mid-turn\)/);
  assert.match(app,
    /resume: "Resume a session \\u2014 status reports the loaded list \(works mid-turn\)/);
  assert.match(html,
    /<kbd>\/sessions \[status\|title-or-id\]<\/kbd>/);
  assert.match(html,
    /an empty loaded list is not proof none are stored/);
  assert.match(html,
    /\/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "sessions-status"/);
  assert.match(app, /queueSubmit\("\/sessions status"\)/);
  assert.match(app, /queueSubmit\("\/resume report"\)/);
  assert.match(checks, /scene=sessions-status/);
  assert.match(shots,
    /"project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
