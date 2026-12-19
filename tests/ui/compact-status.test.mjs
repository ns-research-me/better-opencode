/* Round 168 compact preview mid-turn: /compact
 * preview existed since round 144, but mid-turn every
 * form refused to queue, exactly when checking how
 * much history a compaction would fold away beside a
 * long turn matters. Now preview (also status/report)
 * acts immediately mid-turn — it is the backend's dry
 * run and changes nothing — as a labelled snapshot of
 * the stored history at that moment: the running turn
 * may add messages (or auto-compact) before it
 * finishes, applying waits until then, and queued
 * prompts are not in the counts. Bare and keep-only
 * forms still wait, because applying rewrites stored
 * history under the running agent. Parser, preview
 * text and runner exercised for real; wiring is
 * static contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM — missing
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

const helperSrc = app.slice(app.indexOf("const COMPACT_DEFAULT_KEEP"),
  app.indexOf("// ---------------------------------------------------------------- built-in slash commands"));

const PREVIEW = { would_compact: true, removed_count: 20,
  kept_recent: 2, keep_recent: 2, messages_before: 22,
  candidate_messages: 3, tokens_before: 900,
  candidate_tokens_after: 200 };

function harness(opts = {}) {
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
    activeSessionId: opts.noSession ? null : "s1",
  };
  const toasts = [];
  const calls = [];
  const confirms = [];
  const make = new Function("state", "toast", "DEMO",
    "invoke", "confirmDialog", "selectSession",
    helperSrc +
    "\nreturn { parseCompactSlash, compactPreviewText," +
    " compactSessionHistory, runCompactSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo,
    async (cmd, args) => { calls.push([cmd, args]);
      return { ...PREVIEW,
        keep_recent: args.keepRecent == null
          ? 6 : args.keepRecent }; },
    async (...args) => { confirms.push(args); return false; },
    async () => {});
  return { ...api, state, toasts, calls, confirms };
}

test("preview/status/report join; applying forms unchanged", () => {
  const h = harness();
  for (const arg of ["preview", "STATUS", "report",
                     "dry-run", "preview keep 2",
                     "status keep 0", "keep 2 report"]) {
    assert.equal(h.parseCompactSlash(arg).previewOnly,
      true, arg);
  }
  assert.equal(h.parseCompactSlash("REPORT keep 2")
    .keepRecent, 2);
  assert.deepEqual(h.parseCompactSlash(""),
    { previewOnly: false, keepRecent: 6,
      keepExplicit: false });
  assert.equal(h.parseCompactSlash("keep 2").previewOnly,
    false);
  assert.equal(h.parseCompactSlash("2").previewOnly,
    false);
  const err = h.parseCompactSlash("frobnicate-secret").error;
  assert.match(err, /Usage: \/compact \[preview\]/);
  assert.ok(!err.includes("secret"));
});

test("preview text idle: counts, no snapshot claim", () => {
  const h = harness();
  const text = h.compactPreviewText(PREVIEW, false);
  assert.match(text, /^Preview: 20 older message\(s\)/);
  assert.match(text, /Nothing was changed/);
  assert.ok(!text.includes("Snapshot only"));
  assert.ok(!text.includes("a turn is running"));
});

test("preview text mid-turn: snapshot, queued uncounted", () => {
  const h = harness();
  const text = h.compactPreviewText(PREVIEW, true,
    { turnRunning: true, queued: 1 });
  assert.match(text, /^DEMO preview \(simulated\):/);
  assert.match(text, /Snapshot only/);
  assert.match(text, /a turn is running/);
  assert.match(text, /stored history at this moment/);
  assert.match(text, /auto-compact/);
  assert.match(text,
    /applying \/compact waits until then/);
  assert.match(text,
    /1 queued prompt is unaffected and not in these counts — it has not been sent or stored yet\./);
  const two = h.compactPreviewText(PREVIEW, false,
    { turnRunning: true, queued: 2 });
  assert.match(two,
    /2 queued prompts are unaffected and not in these counts — they have not been sent or stored yet\./);
  const none = h.compactPreviewText(PREVIEW, false,
    { turnRunning: true, queued: 0 });
  assert.match(none, /Snapshot only/);
  assert.ok(!none.includes("queued prompt"));
});

test("preview text mid-turn: nothing-to-compact snapshot", () => {
  const h = harness();
  const text = h.compactPreviewText(
    { would_compact: false,
      skip_reason: "nothing_to_summarize",
      messages_before: 4, keep_recent: 6,
      candidate_tokens_after: 0, tokens_before: 0 },
    false, { turnRunning: true, queued: 1 });
  assert.match(text, /nothing to compact yet/);
  assert.match(text, /Nothing was changed\. Snapshot only/);
});

test("runner mid-turn: preview is a dry run only", async () => {
  const h = harness({ demo: true, turnRunning: true,
    queue: [{}] });
  assert.equal(await h.runCompactSlash("preview keep 2"),
    true);
  assert.deepEqual(h.calls,
    [["compact_session_history",
      { sessionId: "s1", dryRun: true, keepRecent: 2 }]]);
  assert.deepEqual(h.confirms, []);
  assert.match(h.toasts.at(-1), /Snapshot only/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected/);
  assert.equal(h.state.promptQueue.length, 1);
  assert.equal(await h.runCompactSlash("report"), true);
  assert.equal(h.calls.length, 2);
  assert.equal(h.calls[1][1].dryRun, true);
});

test("runner mid-turn: applying forms wait, invoke nothing", async () => {
  const h = harness({ turnRunning: true });
  assert.equal(await h.runCompactSlash(""), false);
  assert.match(h.toasts.at(-1),
    /Wait for the current turn to finish before applying \/compact/);
  assert.match(h.toasts.at(-1),
    /\/compact preview only reports the counts and works now/);
  assert.equal(await h.runCompactSlash("keep 2"), false);
  assert.deepEqual(h.calls, []);
  assert.deepEqual(h.confirms, []);
});

test("runner: preview beside a permission prompt; no session", async () => {
  const h = harness({ turnRunning: true,
    pendingPermission: true });
  assert.equal(await h.runCompactSlash("status"), true);
  assert.equal(h.calls[0][1].dryRun, true);
  assert.deepEqual(h.confirms, []);
  const none = harness({ turnRunning: true,
    noSession: true });
  assert.equal(await none.runCompactSlash("preview"),
    false);
  assert.match(none.toasts.at(-1), /Open a session first/);
  assert.deepEqual(none.calls, []);
});

test("runner idle: preview unchanged, unknown refused", async () => {
  const h = harness();
  assert.equal(await h.runCompactSlash("preview keep 2"),
    true);
  assert.ok(!h.toasts.at(-1).includes("Snapshot only"));
  assert.equal(
    await h.runCompactSlash("frobnicate-secret"), false);
  assert.ok(!h.toasts.at(-1).includes("secret"));
  assert.equal(h.calls.length, 1);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app,
    /Round 168: \/compact preview \(also status\/report\)/);
  assert.match(app, /const compactMatch =/);
  assert.match(app,
    /case "compact": \{[\s\S]*?runCompactSlash\(rest\)/);
  assert.match(app,
    /compact: "Summarize older history \\u2014 preview\/status\/report/);
  assert.match(app,
    /"Compact preview \(change nothing\)",\s*"\/compact preview"/);
  assert.match(html,
    /<kbd>\/compact \[preview\] \[keep &lt;n&gt;\]<\/kbd>/);
  assert.match(html,
    /Preview \(also <kbd>status<\/kbd>\/<kbd>report<\/kbd>\) acts <strong>immediately mid-turn<\/strong>/);
  assert.match(html, /and \/compact preview and \/fork status and \/delete status and \/pin status/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "compact-status"/);
  assert.match(app,
    /queueSubmit\("\/compact preview keep 2"\)/);
  assert.match(app,
    /queueSubmit\("\/compact status keep 2"\)/);
  assert.match(app,
    /queueSubmit\("\/compact report keep 2"\)/);
  assert.match(app, /queueSubmit\("\/compact keep 2"\)/);
  assert.match(checks, /scene=compact-status/);
  assert.match(shots,
    /"export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
