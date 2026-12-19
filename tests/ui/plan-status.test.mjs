/* Round 181 plan/build status mid-turn: /plan and
 * /build were the last built-ins with no status verb
 * and no mid-turn path — asking which mode the next
 * turn would use meant /mode or the footer, `/plan
 * status` sent that word as a billed prompt, and
 * typed mid-turn every form refused to queue. Now
 * status/report reports the target against the mode
 * in force changing and sending nothing, bare
 * switches the next turn immediately mid-turn, and
 * a prompt queues under its mode mid-turn (composer
 * selection untouched) while still
 * switching-and-sending idle. Parser, status text
 * and runner exercised for real; wiring is static
 * contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/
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

const helperSrc = app.slice(app.indexOf("function parsePlanBuildSlash"),
  app.indexOf("/* Round 136: /context"));

function harness(opts = {}) {
  const session = opts.noSession ? null : { id: "s1" };
  const state = {
    mode: opts.mode || "build",
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const calls = [];
  const make = new Function("state", "toast", "announce",
    "DEMO", "activeSession", "setMode", "sendMessage",
    "queuePrompt",
    helperSrc +
    "\nreturn { parsePlanBuildSlash, planBuildStatusText," +
    " runPlanBuildSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo, () => session,
    (mode) => { calls.push(["setMode", mode]);
      state.mode = mode; },
    (text) => { calls.push(["send", text]); },
    (text, mode) => {
      if (opts.queueFull) return false;
      calls.push(["queue", text, mode]);
      state.promptQueue.push(
        { text, sessionId: "s1", mode });
      return true;
    });
  return { ...api, state, toasts, calls };
}

test("status/report join; bare and prompt unchanged", () => {
  const h = harness();
  for (const arg of ["status", "REPORT"]) {
    assert.deepEqual(h.parsePlanBuildSlash("plan", arg),
      { action: "status", mode: "plan" }, arg);
  }
  assert.deepEqual(h.parsePlanBuildSlash("build", ""),
    { action: "set", mode: "build" });
  assert.deepEqual(
    h.parsePlanBuildSlash("plan", "investigate this"),
    { action: "prompt", mode: "plan",
      prompt: "investigate this" });
});

test("only exact words are verbs; -- escapes, lone refuses", () => {
  const h = harness();
  assert.equal(h.parsePlanBuildSlash("plan",
    "status please").prompt, "status please");
  assert.equal(h.parsePlanBuildSlash("plan",
    "-- status").prompt, "status");
  assert.equal(h.parsePlanBuildSlash("build",
    "-- report").prompt, "report");
  assert.match(h.parsePlanBuildSlash("plan", "--").error,
    /needs a prompt after it/);
  assert.match(h.parsePlanBuildSlash("plan", "--").error,
    /nothing was changed or sent/);
});

test("not in force: target named, nothing claimed sent", () => {
  const h = harness();
  const text = h.planBuildStatusText(
    { target: "plan", mode: "build" });
  assert.match(text, /Plan is not in force/);
  assert.match(text, /Build is, for the next turn/);
  assert.match(text, /read-only/);
  assert.match(text, /no MCP tools are offered/);
  assert.match(text, /Status changed and sent nothing/);
  assert.match(text, /contacted no model/);
  assert.match(text, /\/plan -- status sends that word/);
  assert.ok(!text.includes("Snapshot only"));
});

test("in force, build target, demo labelled", () => {
  const h = harness();
  const text = h.planBuildStatusText(
    { target: "build", mode: "build", demo: true });
  assert.match(text, /Build is the mode in force/);
  assert.match(text, /full toolset, gated by/);
  assert.match(text, /already there/);
  assert.match(text, /DEMO: simulated mode/);
});

test("mid-turn snapshot, queue and permission", () => {
  const h = harness();
  const text = h.planBuildStatusText({ target: "plan",
    mode: "build", turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /keeps the mode it started with/);
  assert.match(text, /2 already-queued prompts keep/);
  assert.match(text, /does not answer it/);
  assert.match(text, /a \/plan prompt waits beside it/);
});

test("runner: status changes and sends nothing", () => {
  const h = harness();
  assert.equal(h.runPlanBuildSlash("plan", "status"), true);
  assert.equal(h.state.mode, "build");
  assert.equal(h.calls.length, 0);
  assert.match(h.toasts[0], /Plan is not in force/);
});

test("runner: bare switches idle and mid-turn, already says so", () => {
  const h = harness();
  assert.equal(h.runPlanBuildSlash("plan", ""), true);
  assert.equal(h.state.mode, "plan");
  assert.match(h.toasts[0], /Now in Plan mode/);
  assert.equal(h.runPlanBuildSlash("plan", ""), true);
  assert.match(h.toasts[1], /Already in Plan mode/);
  const mid = harness({ turnRunning: true });
  assert.equal(mid.runPlanBuildSlash("plan", ""), true);
  assert.equal(mid.state.mode, "plan");
  assert.match(mid.toasts[0], /Next turn will use Plan/);
  assert.match(mid.toasts[0], /Snapshot only/);
});

test("runner: prompt switches-and-sends idle", () => {
  const h = harness();
  assert.equal(h.runPlanBuildSlash("plan",
    "investigate the parser"), true);
  assert.equal(h.state.mode, "plan");
  assert.deepEqual(h.calls,
    [["setMode", "plan"], ["send", "investigate the parser"]]);
});

test("runner: prompt queues under its mode mid-turn only", () => {
  const h = harness({ turnRunning: true,
    queue: [{ sessionId: "other", mode: "build" }] });
  assert.equal(h.runPlanBuildSlash("plan",
    "-- status"), true);
  /* Composer selection untouched; entry carries Plan. */
  assert.equal(h.state.mode, "build");
  assert.deepEqual(h.calls, [["queue", "status", "plan"]]);
  assert.equal(h.runPlanBuildSlash("plan", "status"), true);
  assert.match(h.toasts[0], /Snapshot only/);
  assert.match(h.toasts[0],
    /1 already-queued prompt keeps/);
});

test("runner: permission waits prompt, not status/bare", () => {
  const h = harness({ pendingPermission: true });
  assert.equal(h.runPlanBuildSlash("plan", "status"), true);
  assert.match(h.toasts[0], /does not answer it/);
  assert.equal(h.runPlanBuildSlash("plan",
    "investigate"), false);
  assert.match(h.toasts[1], /permission prompt first/);
  assert.equal(h.calls.length, 0);
  assert.equal(h.runPlanBuildSlash("plan", ""), true);
  assert.equal(h.state.mode, "plan");
});

test("runner: lone -- and full queue refuse, change nothing", () => {
  const h = harness();
  assert.equal(h.runPlanBuildSlash("build", "--"), false);
  assert.match(h.toasts[0], /needs a prompt after it/);
  assert.equal(h.calls.length, 0);
  const full = harness({ turnRunning: true, queueFull: true });
  assert.equal(full.runPlanBuildSlash("plan",
    "investigate"), false);
  assert.equal(full.state.mode, "build");
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "plan": case "build": \{/);
  assert.match(app, /runPlanBuildSlash\(name, rest\)/);
  assert.match(app, /plan: "Plan mode \(read-only\)/);
  assert.match(app,
    /status reports it \(works mid-turn, changes nothing\)/);
  assert.match(app, /"Plan mode status \(changes nothing\)"/);
  assert.match(app, /"Build mode status \(changes nothing\)"/);
  assert.match(app, /"\/plan status"/);
  assert.match(app, /"\/build status"/);
  /* Mid-turn path: all forms act, custom wins, full
   * queue keeps the text. */
  assert.match(app, /Round 181: \/plan and \/build act/);
  assert.match(app, /did not queue and your text/);
  assert.match(app, /full queue: text stays put/);
  assert.match(app,
    /mode: mode === "plan" \|\| mode === "build" \? mode : state\.mode,/);
  assert.match(html,
    /<kbd>\/plan \[status\|&lt;prompt&gt;\]<\/kbd>/);
  assert.match(html,
    /and \/plan status, bare \/plan and a \/plan prompt queued under Plan \(same for \/build\) and \/stop status and \/shell status; every other built-in waits/);
  assert.match(app, /scene === "plan-status"/);
  assert.match(shots,
    /"search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=plan-status/);
  assert.match(checks, /plan status verbs did not fail/);
});
