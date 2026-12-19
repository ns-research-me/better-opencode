/* Round 166 export status mid-turn: /export
 * [markdown|json] existed since round 114, but asking
 * what an export would write meant exporting and
 * reading the toast, and mid-turn every form refused
 * to queue, exactly when checking beside a long turn
 * matters. Now status (also report) reports the open
 * session and the route already known here, writes
 * nothing, fetches no messages and claims no message
 * count, and acts immediately mid-turn — while bare,
 * markdown and json wait with their text kept,
 * because exporting then would capture the stored
 * transcript while the reply is still streaming, and
 * queued prompts are not in any export. Parser,
 * status text and runner exercised for real; wiring
 * is static contract; the DEMO scene exercises the
 * real handler in check-ui.mjs. UI-only: no core/CLI/
 * shell change (shell still uncompiled on this VM —
 * missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseExportSlash"),
  app.indexOf("function mdFence"));

function harness(opts = {}) {
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    promptQueue: opts.queue || [],
    caps: { exportSession: opts.nativeCap },
  };
  const session = opts.noSession ? null
    : { id: "s1", title: "Parser fix",
        pinned: !!opts.pinned,
        archived: !!opts.archived };
  const toasts = [];
  const exported = [];
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "exportSession", "sessionProjectPath",
    helperSrc +
    "\nreturn { parseExportSlash, exportStatusText," +
    " runExportSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    (format) => exported.push(format),
    (s) => (s && s.project_path) || null);
  return { ...api, state, toasts, exported };
}

test("status/report join the formats; formats unchanged", () => {
  const h = harness();
  assert.deepEqual(h.parseExportSlash("status"),
    { status: true });
  assert.deepEqual(h.parseExportSlash("REPORT"),
    { status: true });
  assert.deepEqual(h.parseExportSlash(" report "),
    { status: true });
  assert.deepEqual(h.parseExportSlash(""),
    { format: "markdown" });
  assert.deepEqual(h.parseExportSlash(".md"),
    { format: "markdown" });
  assert.deepEqual(h.parseExportSlash("JSON"),
    { format: "json" });
  /* Only the exact single words are verbs. */
  for (const bad of ["status please", "report now",
      "sk-secret-looking"]) {
    const err = h.parseExportSlash(bad).error;
    assert.match(err, /takes status, markdown/);
    assert.match(err, /nothing was exported/);
    assert.ok(!err.includes("secret"),
      "argument must not be echoed: " + bad);
  }
});

test("status text idle: route known, no count claimed", () => {
  const h = harness();
  const text = h.exportStatusText(
    { title: "Parser fix" }, { nativeCap: true });
  assert.match(text, /^Export status: “Parser fix”/);
  assert.match(text, /native save dialog/);
  assert.match(text, /cancelling writes nothing/);
  assert.match(text, /claims no message count/);
  assert.ok(!text.includes("A turn is running"));
  assert.ok(!text.includes("queued prompt"));
});

test("status text: unprobed and fallback routes honest", () => {
  const h = harness();
  const unprobed = h.exportStatusText(
    { title: "T" }, {});
  assert.match(unprobed, /not probed yet/);
  assert.match(unprobed,
    /does not claim it; without it, a labelled/);
  const fallback = h.exportStatusText(
    { title: "T", pinned: true },
    { nativeCap: false });
  assert.match(fallback, /browser download built in the UI/);
  assert.match(fallback, /This session is pinned/);
  assert.match(fallback,
    /fallback JSON cannot carry pin\/archive state/);
  const demo = h.exportStatusText(
    { title: "T", archived: true }, { demo: true });
  assert.match(demo,
    /DEMO: a browser download of the mock transcript/);
  assert.match(demo, /This session is archived/);
});

test("status text mid-turn: waits, queued not exported", () => {
  const h = harness();
  const text = h.exportStatusText({ title: "T" }, {
    nativeCap: true, turnRunning: true, queued: 2 });
  assert.match(text, /A turn is running/);
  assert.match(text,
    /bare, markdown, json and --sanitize forms wait until it finishes/);
  assert.match(text,
    /while the reply is still streaming, missing the turn in progress/);
  assert.match(text,
    /2 queued prompts are unaffected and not in any export — they have not been sent or stored yet\./);
  const one = h.exportStatusText({ title: "T" }, {
    turnRunning: true, queued: 1 });
  assert.match(one,
    /1 queued prompt is unaffected and not in any export — it has not been sent or stored yet\./);
});

test("runner mid-turn: status/report write nothing", () => {
  const h = harness({ demo: true, turnRunning: true,
    queue: [{}], pinned: true });
  h.runExportSlash("status");
  assert.match(h.toasts.at(-1), /^Export status:/);
  assert.match(h.toasts.at(-1), /A turn is running/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected/);
  h.runExportSlash("report");
  assert.match(h.toasts.at(-1), /^Export status:/);
  assert.deepEqual(h.exported, []);
  assert.equal(h.state.promptQueue.length, 1);
});

test("runner mid-turn: bare/markdown/json still wait", () => {
  const h = harness({ turnRunning: true });
  for (const rest of ["", "markdown", "json"]) {
    h.runExportSlash(rest);
    assert.match(h.toasts.at(-1),
      /Wait for the current turn to finish/);
    assert.match(h.toasts.at(-1),
      /\/export status reports/);
  }
  assert.deepEqual(h.exported, []);
});

test("runner idle: formats export; no session reported", () => {
  const h = harness();
  h.runExportSlash("");
  h.runExportSlash("json");
  assert.deepEqual(h.exported, ["markdown", "json"]);
  const none = harness({ noSession: true,
    turnRunning: true });
  none.runExportSlash("status");
  assert.match(none.toasts.at(-1),
    /no session is open, so there is nothing to export/);
  assert.match(none.toasts.at(-1), /A turn is running/);
  assert.deepEqual(none.exported, []);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app,
    /Round 166: \/export status acts immediately/);
  assert.match(app, /const exportMatch =/);
  assert.match(app,
    /case "export": \{[\s\S]*?runExportSlash\(rest\)/);
  assert.match(app,
    /export: "Export this session — status, markdown \(default\) or json \(restorable\), --sanitize redacts via core \(native only; status works mid-turn, exporting waits\)"/);
  assert.match(app, /"Export status", "\/export status"/);
  assert.match(html,
    /<kbd>\/export \[status\|markdown\|json\] \[--sanitize\]<\/kbd>/);
  assert.match(html,
    /status<\/kbd> acts <strong>immediately mid-turn<\/strong>/);
  assert.match(html,
    /\/undo status and \/redo status and \/export status/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "export-status"/);
  assert.match(app, /queueSubmit\("\/export status"\)/);
  assert.match(app, /queueSubmit\("\/export report"\)/);
  assert.match(app, /queueSubmit\("\/export json"\)/);
  assert.match(checks, /scene=export-status/);
  assert.match(shots,
    /"attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
