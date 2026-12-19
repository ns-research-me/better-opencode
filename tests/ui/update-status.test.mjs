/* Round 177 update status mid-turn: reporting
 * the last update verdict existed since round
 * 131, but typed mid-turn every form refused to
 * queue, exactly when checking beside a long
 * turn matters. Now status/report/show/bare
 * report that cached verdict and contact
 * nothing, acting immediately mid-turn as a
 * labelled snapshot; check is unchanged and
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

const helperSrc = app.slice(app.indexOf("function parseUpdateSlash"),
  app.indexOf("/* Check-only update stub:"));

function harness(opts = {}) {
  const session = opts.noSession ? null : { id: "s1" };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    activeSessionId: session ? session.id : null,
    promptQueue: opts.queue || [],
    updateLastCheck: opts.last === undefined ? null : opts.last,
    updateChecking: !!opts.checking,
    caps: { updateCheck: opts.updateCap === undefined
      ? null : opts.updateCap },
  };
  const toasts = [];
  const calls = [];
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "openSettings", "$", "checkForUpdates",
    helperSrc +
    "\nreturn { parseUpdateSlash, updateStatusText," +
    " runUpdateSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    async () => { calls.push("openSettings"); },
    () => ({ scrollIntoView: () => calls.push("scroll") }),
    async (o) => { calls.push(["check", o]); });
  return { ...api, state, toasts, calls };
}

test("bare/status/report/show unchanged; check joins", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "show"]) {
    assert.deepEqual(h.parseUpdateSlash(arg),
      { action: "status" }, arg);
  }
  assert.deepEqual(h.parseUpdateSlash("check"),
    { action: "check" });
});

test("other verbs refuse unrepeated, check nothing", () => {
  const h = harness();
  for (const bad of ["status please", "check now",
      "install", "frobnicate-secret"]) {
    const err = h.parseUpdateSlash(bad).error;
    assert.match(err, /Usage: \/update \[status\|report\|check\]/);
    assert.match(err, /Nothing was checked/);
    assert.match(err, /nothing downloads or installs/);
    if (bad !== "install") {
      assert.ok(!err.includes(bad), bad);
    }
    assert.ok(!err.includes("secret"), bad);
  }
});

test("not checked yet: not up to date, cap unprobed", () => {
  const h = harness();
  const text = h.updateStatusText(null, {});
  assert.match(text, /Not checked yet this session/);
  assert.match(text, /nothing about whether a newer version exists/);
  assert.match(text, /none while no endpoint is configured/);
  assert.match(text, /not probed yet/);
  assert.match(text, /status does not claim it/);
  assert.ok(!text.includes("Snapshot only"));
  assert.ok(!text.includes("up to date per"));
});

test("cap: demo, absent and present never overclaimed", () => {
  const h = harness();
  assert.match(h.updateStatusText(null, { demo: true }),
    /DEMO: simulated, nothing is contacted/);
  assert.ok(!h.updateStatusText(null, { demo: true })
    .includes("not probed yet"));
  assert.match(h.updateStatusText(null, { updateCap: false }),
    /no check_for_updates command/);
  assert.ok(!h.updateStatusText(null, { updateCap: true })
    .includes("check_for_updates"));
});

test("cached verdicts stay per-manifest, url/notes hidden", () => {
  const h = harness();
  const avail = h.updateStatusText({
    status: "update_available", current_version: "0.1.0",
    latest_version: "0.2.0", published_at: "2026-12-01",
    url: "https://example.invalid/secret-page",
    notes: "secret notes",
  }, {});
  assert.match(avail, /an update is available per the manifest/);
  assert.match(avail, /nothing was downloaded or installed/);
  assert.ok(!avail.includes("example.invalid"));
  assert.ok(!avail.includes("secret notes"));
  const none = h.updateStatusText({
    status: "not_configured", current_version: "0.1.0",
  }, {});
  assert.match(none, /nothing was checked/);
  assert.match(none, /does not say it is the latest version/);
});

test("checking, unavailable and failed stated plainly", () => {
  const h = harness();
  assert.match(h.updateStatusText(null, { checking: true }),
    /already running/);
  assert.match(h.updateStatusText(null, { checking: true }),
    /no second check was started/);
  assert.match(h.updateStatusText(
    { status: "unavailable" }, {}),
    /no check_for_updates command, so no check was made/);
  assert.match(h.updateStatusText(
    { status: "check_failed", message: "timed out" }, {}),
    /Update check failed: timed out/);
});

test("mid-turn snapshot, queue and permission", () => {
  const h = harness();
  const text = h.updateStatusText(
    { status: "not_configured", current_version: "0.1.0" },
    { turnRunning: true, queued: 2,
      permissionWaiting: true });
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /status contacted nothing/);
  assert.match(text, /\/update check waits until the turn finishes/);
  assert.match(text, /may contact the configured manifest/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
});

test("runner: status contacts nothing", async () => {
  const h = harness();
  assert.equal(await h.runUpdateSlash("status"), true);
  assert.equal(h.calls.length, 0);
  assert.match(h.toasts[0], /Not checked yet this session/);
});

test("runner: status acts mid-turn; check waits", async () => {
  const h = harness({ turnRunning: true,
    last: { status: "not_configured",
      current_version: "0.1.0" },
    queue: [{ sessionId: "s1" }, { sessionId: "other" }] });
  assert.equal(await h.runUpdateSlash("report"), true);
  assert.match(h.toasts[0], /Snapshot only/);
  assert.match(h.toasts[0], /1 queued prompt is unaffected/);
  assert.equal(await h.runUpdateSlash(""), true);
  assert.match(h.toasts[1], /Snapshot only/);
  assert.equal(await h.runUpdateSlash("check"), false);
  assert.match(h.toasts[2],
    /Wait for the current turn to finish before \/update check/);
  assert.match(h.toasts[2], /Nothing was checked/);
  assert.equal(h.calls.length, 0);
});

test("runner: check idle opens Settings and checks once", async () => {
  const h = harness();
  assert.equal(await h.runUpdateSlash("check"), true);
  assert.deepEqual(h.calls,
    ["openSettings", "scroll", ["check", { announce: true }]]);
});

test("runner: second check and bad verb refuse", async () => {
  const busy = harness({ checking: true });
  assert.equal(await busy.runUpdateSlash("check"), false);
  assert.match(busy.toasts[0], /already running/);
  assert.equal(busy.calls.length, 0);
  const bad = harness();
  assert.equal(
    await bad.runUpdateSlash("frobnicate-secret"), false);
  assert.ok(!bad.toasts[0].includes("secret"));
  assert.equal(bad.calls.length, 0);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "update": case "updates": \{/);
  assert.match(app, /runUpdateSlash\(rest\)/);
  assert.match(app, /update: "Updates/);
  assert.match(app, /status\/report reports the last check \(works mid-turn/);
  assert.match(app, /"Update status \(change nothing\)"/);
  assert.match(app, /"\/update status"/);
  /* Mid-turn path: status acts, check waits, custom wins. */
  assert.match(app, /Round 177: \/update status/);
  assert.match(app, /\/update check waits for this turn/);
  assert.match(html,
    /<kbd>\/update \[status\|report\|check\]<\/kbd>/);
  assert.match(html,
    /and \/update status and \/updates report and bare \/update and \/setup status and \/wizard report and \/search status and searching itself and \/help status and opening help itself and \/plan status, bare \/plan and a \/plan prompt queued under Plan \(same for \/build\) and \/stop status and \/shell status; every other built-in waits/);
  assert.match(app, /scene === "update-status"/);
  assert.match(shots,
    /"new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=update-status/);
  assert.match(checks, /update status verbs did not fail/);
});
