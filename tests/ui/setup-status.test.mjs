/* Round 178 setup status mid-turn: opening the
 * setup wizard existed since round 132, but
 * asking whether it is marked done/open meant
 * opening it, and typed mid-turn every form
 * refused to queue, exactly when checking
 * beside a long turn matters. Now
 * status/report report that state and open
 * nothing, acting immediately mid-turn as a
 * labelled snapshot; opening is unchanged and
 * waits. Parser, status text and runner
 * exercised for real; wiring is static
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

const helperSrc = app.slice(app.indexOf("function parseSetupSlash"),
  app.indexOf("function openOnboarding"));

function harness(opts = {}) {
  const session = opts.noSession ? null : { id: "s1" };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    onboardingStep: opts.currentStep || 0,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const calls = [];
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "openOnboarding", "storageGet", "$",
    helperSrc +
    "\nreturn { parseSetupSlash, setupStatusText," +
    " runSetupSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    (step) => { calls.push(["open", step]); return true; },
    () => (opts.markedDone ? "1" : null),
    () => ({ hidden: !opts.wizardOpen }));
  return { ...api, state, toasts, calls };
}

test("status/report join; steps unchanged", () => {
  const h = harness();
  for (const arg of ["status", "REPORT"]) {
    assert.deepEqual(h.parseSetupSlash(arg),
      { status: true }, arg);
  }
  assert.deepEqual(h.parseSetupSlash(""),
    { step: 0, label: "Welcome" });
  assert.deepEqual(h.parseSetupSlash("key"),
    { step: 1, label: "Model + API key" });
});

test("other words refuse unrepeated, open nothing", () => {
  const h = harness();
  for (const bad of ["status please", "report now",
      "frobnicate-secret", "5"]) {
    const err = h.parseSetupSlash(bad).error;
    assert.match(err,
      /Usage: \/setup \[status\|welcome\|key\|folder\|permissions\]/);
    assert.match(err, /Nothing was opened/);
    assert.ok(!err.includes(bad), bad);
    assert.ok(!err.includes("secret"), bad);
  }
});

test("not marked done, closed: no configured claim", () => {
  const h = harness();
  const text = h.setupStatusText({ status: true },
    { markedDone: false, wizardOpen: false });
  assert.match(text, /4 steps: 1 Welcome/);
  assert.match(text, /not marked done/);
  assert.match(text, /storage is unavailable/);
  assert.match(text, /It is not open now/);
  assert.match(text, /Status opens nothing/);
  assert.match(text,
    /does not say whether a key or folder is actually configured/);
  assert.match(text, /status reads no key/);
  assert.ok(!text.includes("Snapshot only"));
});

test("marked done and open at a step", () => {
  const h = harness();
  const text = h.setupStatusText({ status: true },
    { markedDone: true, wizardOpen: true,
      currentStep: 2, demo: true });
  assert.match(text, /marked done in this browser storage/);
  assert.match(text, /does not auto-open/);
  assert.match(text, /open now at step 3 of 4/);
  assert.match(text, /Project folder \+ tools/);
  assert.match(text, /DEMO: mock wizard state/);
  assert.ok(!text.includes("not marked done"));
});

test("unread state is not claimed", () => {
  const h = harness();
  const text = h.setupStatusText({ status: true }, {});
  assert.match(text, /marked done was not read/);
  assert.match(text, /Whether it is open was not read/);
});

test("opening text unchanged for a step", () => {
  const h = harness();
  const text = h.setupStatusText(
    h.parseSetupSlash("key"), { demo: false });
  assert.match(text, /step 2 of 4: Model \+ API key/);
  assert.match(text, /Opening it changes nothing by itself/);
  assert.ok(!text.includes("Snapshot only"));
});

test("mid-turn snapshot, queue and permission", () => {
  const h = harness();
  const text = h.setupStatusText({ status: true },
    { markedDone: true, wizardOpen: false,
      turnRunning: true, queued: 2,
      permissionWaiting: true });
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /status opened nothing/);
  assert.match(text,
    /opening the wizard waits until the turn finishes/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
});

test("runner: status opens nothing", () => {
  const h = harness();
  assert.equal(h.runSetupSlash("status"), true);
  assert.equal(h.calls.length, 0);
  assert.match(h.toasts[0], /not marked done/);
});

test("runner: status acts mid-turn; opening waits", () => {
  const h = harness({ turnRunning: true,
    markedDone: true,
    queue: [{ sessionId: "s1" }, { sessionId: "other" }] });
  assert.equal(h.runSetupSlash("report"), true);
  assert.match(h.toasts[0], /Snapshot only/);
  assert.match(h.toasts[0], /1 queued prompt is unaffected/);
  assert.equal(h.runSetupSlash("key"), false);
  assert.match(h.toasts[1],
    /Wait for the current turn to finish before \/setup/);
  assert.match(h.toasts[1], /Nothing was opened/);
  assert.equal(h.calls.length, 0);
});

test("runner: opening idle opens once at the step", () => {
  const h = harness();
  assert.equal(h.runSetupSlash("folder"), true);
  assert.deepEqual(h.calls, [["open", 2]]);
  assert.match(h.toasts[0], /step 3 of 4/);
});

test("runner: permission and bad step refuse", () => {
  const perm = harness({ pendingPermission: true });
  assert.equal(perm.runSetupSlash("status"), true);
  assert.match(perm.toasts[0], /does not answer it/);
  assert.equal(perm.runSetupSlash("key"), false);
  assert.match(perm.toasts[1], /permission prompt first/);
  assert.equal(perm.calls.length, 0);
  const bad = harness();
  assert.equal(bad.runSetupSlash("frobnicate-secret"), false);
  assert.ok(!bad.toasts[0].includes("secret"));
  assert.equal(bad.calls.length, 0);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app,
    /case "setup": case "wizard": case "onboarding": \{/);
  assert.match(app, /runSetupSlash\(rest\)/);
  assert.match(app, /setup: "Setup wizard/);
  assert.match(app,
    /status reports it \(works mid-turn, opens nothing\)/);
  assert.match(app, /"Setup wizard status \(opens nothing\)"/);
  assert.match(app, /"\/setup status"/);
  assert.match(app, /"Run setup wizard"/);
  /* Mid-turn path: status acts, opening waits, custom wins. */
  assert.match(app, /Round 178: \/setup status/);
  assert.match(app, /\/setup waits for this turn/);
  assert.match(html,
    /<kbd>\/setup \[status\|welcome\|key\|folder\|permissions\]<\/kbd>/);
  assert.match(html,
    /and \/setup status and \/wizard report and \/search status and searching itself and \/help status and opening help itself and \/plan status, bare \/plan and a \/plan prompt queued under Plan \(same for \/build\) and \/stop status and \/shell status; every other built-in waits/);
  assert.match(app, /scene === "setup-status"/);
  assert.match(shots,
    /"init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=setup-status/);
  assert.match(checks, /setup status verbs did not fail/);
});
