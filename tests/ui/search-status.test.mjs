/* Round 179 search status mid-turn: searching
 * existed since round 113, but asking whether
 * this build can search, what query is in the
 * box and what is shown meant reading the
 * sidebar by eye, and typed mid-turn every form
 * refused to queue, exactly when looking up an
 * earlier session beside a long turn matters.
 * Now status/report reports that state searching
 * and opening nothing, and searching itself acts
 * immediately mid-turn too (read-only; opening a
 * hit still waits). Parser, status text and
 * runner exercised for real; wiring is static
 * contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no
 * core/CLI/shell change (shell still uncompiled
 * on this VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseSearchSlash"),
  app.indexOf("/* Round 124: /project"));

function harness(opts = {}) {
  const session = opts.noSession ? null : { id: "s1" };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    caps: { sessionSearch: opts.cap ?? null },
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const calls = [];
  const box = {
    hidden: !opts.resultsShown,
    querySelectorAll: () =>
      Array.from({ length: opts.hitCount || 0 }),
  };
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "openSessionSearch", "$",
    helperSrc +
    "\nreturn { parseSearchSlash, searchStatusText," +
    " runSearchSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    (query) => { calls.push(["open", query]); },
    (id) => id === "session-search"
      ? { value: opts.query || "" } : box);
  return { ...api, state, toasts, calls };
}

test("status/report join; queries unchanged", () => {
  const h = harness();
  for (const arg of ["status", "REPORT"]) {
    assert.deepEqual(h.parseSearchSlash(arg),
      { status: true }, arg);
  }
  assert.deepEqual(h.parseSearchSlash(""), { query: null });
  assert.deepEqual(h.parseSearchSlash("trailing commas"),
    { query: "trailing commas" });
  assert.deepEqual(h.parseSearchSlash("--locked"),
    { query: "--locked" });
});

test("only exact words are verbs; -- escapes", () => {
  const h = harness();
  assert.deepEqual(h.parseSearchSlash("status please"),
    { query: "status please" });
  assert.deepEqual(h.parseSearchSlash("-- status"),
    { query: "status" });
  assert.deepEqual(h.parseSearchSlash("-- report now"),
    { query: "report now" });
  const err = h.parseSearchSlash("--").error;
  assert.match(err, /needs the text to look for/);
  assert.match(err, /nothing was searched/);
});

test("quotes-only and over-500 still refuse", () => {
  const h = harness();
  assert.match(h.parseSearchSlash('""').error,
    /no searchable term/);
  assert.match(h.parseSearchSlash("x".repeat(501)).error,
    /501 characters; keep it under 500/);
});

test("unprobed, no query: nothing claimed", () => {
  const h = harness();
  const text = h.searchStatusText({ cap: null });
  assert.match(text, /not probed yet/);
  assert.match(text, /status does not claim it/);
  assert.match(text, /holds no query/);
  assert.match(text, /no results are shown/);
  assert.match(text, /Status searched and opened nothing/);
  assert.match(text, /contacted no backend/);
  assert.ok(!text.includes("Snapshot only"));
});

test("answered, query counted not repeated, hits shown", () => {
  const h = harness();
  const text = h.searchStatusText({ cap: true,
    queryLength: 17, resultsShown: true, hitCount: 3,
    demo: true });
  assert.match(text, /has answered before/);
  assert.match(text, /17-character query \(counted, not repeated here\)/);
  assert.match(text, /results are shown with 3 hits/);
  assert.match(text, /at most 50 hits/);
  assert.match(text, /\/search -- status searches that word/);
  assert.match(text, /DEMO: mock transcripts/);
});

test("unavailable build says title-filter only", () => {
  const h = harness();
  const text = h.searchStatusText({ cap: false });
  assert.match(text, /no search_sessions command/);
  assert.match(text, /only filters the loaded titles/);
});

test("mid-turn snapshot, queue and permission", () => {
  const h = harness();
  const text = h.searchStatusText({ cap: true,
    turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /status searched and opened nothing/);
  assert.match(text,
    /opening a hit waits until the turn finishes/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
});

test("runner: status searches and opens nothing", () => {
  const h = harness({ query: "secret query" });
  assert.equal(h.runSearchSlash("status"), true);
  assert.equal(h.calls.length, 0);
  assert.match(h.toasts[0], /12-character query/);
  assert.ok(!h.toasts[0].includes("secret"));
});

test("runner: status and searching act mid-turn", () => {
  const h = harness({ turnRunning: true, cap: true,
    queue: [{ sessionId: "s1" }, { sessionId: "other" }] });
  assert.equal(h.runSearchSlash("report"), true);
  assert.match(h.toasts[0], /Snapshot only/);
  assert.match(h.toasts[0], /1 queued prompt is unaffected/);
  assert.equal(h.runSearchSlash("parser"), true);
  assert.deepEqual(h.calls, [["open", "parser"]]);
  assert.equal(h.runSearchSlash(""), true);
  assert.deepEqual(h.calls[1], ["open", null]);
});

test("runner: permission waits searching, not status", () => {
  const h = harness({ pendingPermission: true });
  assert.equal(h.runSearchSlash("status"), true);
  assert.match(h.toasts[0], /does not answer it/);
  assert.equal(h.runSearchSlash("parser"), false);
  assert.match(h.toasts[1], /permission prompt first/);
  assert.match(h.toasts[1], /search did not open/);
  assert.equal(h.calls.length, 0);
});

test("runner: bad query refuses, opens nothing", () => {
  const h = harness();
  assert.equal(h.runSearchSlash('""'), false);
  assert.match(h.toasts[0], /nothing was searched/);
  assert.equal(h.calls.length, 0);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "search": \{/);
  assert.match(app, /runSearchSlash\(rest\)/);
  assert.match(app, /search: "Search every session/);
  assert.match(app,
    /status reports it \(works mid-turn, searches nothing\)/);
  assert.match(app, /"Search status \(searches nothing\)"/);
  assert.match(app, /"\/search status"/);
  assert.match(app, /"Search all sessions for\\u2026"/);
  /* Mid-turn path: status + searching act, custom wins. */
  assert.match(app, /Round 179: \/search status/);
  assert.match(app, /search did not open and your text stays/);
  assert.match(html,
    /<kbd>\/search \[status\|text\]<\/kbd>/);
  assert.match(html,
    /and \/search status and searching itself and \/help status and opening help itself and \/plan status, bare \/plan and a \/plan prompt queued under Plan \(same for \/build\) and \/stop status and \/shell status; every other built-in waits/);
  assert.match(app, /scene === "search-status"/);
  assert.match(shots,
    /"update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=search-status/);
  assert.match(checks, /search status verbs did not fail/);
});
