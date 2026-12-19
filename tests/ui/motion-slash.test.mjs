/* Round 189 motion: width (round 188)
 * resized the column and density (round
 * 187) respaced it, but animation was not
 * a preference at all — prefers-reduced-
 * motion was read once at load, so it
 * could neither be stilled in this app
 * nor restored in this app alone. Now
 * /motion [status|system|reduced|full|
 * toggle], palette entries and Settings
 * -> Appearance share one runner,
 * persisted locally as boc.motion
 * (validated, system default, resolved
 * before first paint); DEMO persists
 * nothing and starts system. Display
 * only, every verb acts mid-turn and
 * beside a permission prompt without
 * answering it; live deltas, /follow and
 * terminal/diff never move. Parser,
 * status text, resolution and runner
 * exercised for real; wiring and the CSS
 * data-motion gate are static contract;
 * the DEMO scene exercises the real
 * handler and a spinner's computed
 * animation in check-ui.mjs. UI-only: no
 * core/CLI/shell change (shell still
 * uncompiled on this VM — missing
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
const css = read("ui/styles.css");
const themeInit = read("ui/theme-init.js");
const i18n = read("ui/i18n.js");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("const MOTION_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    motionPref: opts.mode || "system",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const prefBtns = ["system", "reduced",
    "full"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-motion-pref]" ? prefBtns : [],
  };
  const window = {
    matchMedia: () => ({
      matches: !!opts.systemReduced }),
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document", "window",
    helperSrc +
    "\nreturn { parseMotionSlash, motionStatusText," +
    " runMotionSlash, applyMotionPref," +
    " validMotionPref, motionIsReduced," +
    " reducedMotion };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document, window);
  return { ...api, state, toasts, stored, rootEl,
    prefBtns };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseMotionSlash(arg),
      { action: "status" }, arg);
  }
});

test("system/reduced/full parse, case-insensitively", () => {
  const h = harness();
  for (const arg of ["system", "SYSTEM",
      "default", "os"]) {
    assert.deepEqual(h.parseMotionSlash(arg),
      { action: "set", mode: "system" }, arg);
  }
  for (const arg of ["reduced", "REDUCED",
      "reduce", "off"]) {
    assert.deepEqual(h.parseMotionSlash(arg),
      { action: "set", mode: "reduced" }, arg);
  }
  for (const arg of ["full", "on"]) {
    assert.deepEqual(h.parseMotionSlash(arg),
      { action: "set", mode: "full" }, arg);
  }
  assert.deepEqual(h.parseMotionSlash("toggle"),
    { action: "toggle" });
  assert.deepEqual(h.parseMotionSlash("cycle"),
    { action: "toggle" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret",
      "reduced please", "half", "none"]) {
    const parsed = h.parseMotionSlash(arg);
    assert.match(parsed.error, /Usage: \/motion/, arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/, arg);
  }
});

test("resolution: reduced/full override, system follows OS", () => {
  const h = harness();
  assert.equal(h.motionIsReduced("reduced", false), true);
  assert.equal(h.motionIsReduced("reduced", true), true);
  assert.equal(h.motionIsReduced("full", true), false);
  assert.equal(h.motionIsReduced("full", false), false);
  assert.equal(h.motionIsReduced("system", true), true);
  assert.equal(h.motionIsReduced("system", false), false);
  /* A hand-edited stored value falls back. */
  assert.equal(h.validMotionPref("bogus"), "system");
  assert.equal(h.motionIsReduced("bogus", true), true);
  /* reducedMotion reads pref + OS live. */
  const osReduced = harness({ systemReduced: true });
  assert.equal(osReduced.reducedMotion(), true);
  osReduced.state.motionPref = "full";
  assert.equal(osReduced.reducedMotion(), false);
  const osFull = harness({ systemReduced: false });
  assert.equal(osFull.reducedMotion(), false);
  osFull.state.motionPref = "reduced";
  assert.equal(osFull.reducedMotion(), true);
});

test("status names mode, OS ask and honest limits", () => {
  const h = harness();
  const system = h.motionStatusText(
    { mode: "system", systemReduced: false });
  assert.match(system, /Motion is system/);
  assert.match(system, /\(the default\)/);
  assert.match(system, /asks for no reduction/);
  assert.match(system, /exactly as before/);
  assert.match(system, /currently full/);
  assert.match(system, /never slows or batches/);
  assert.match(system, /gain no animation/);
  assert.match(system, /Display only/);
  assert.match(system,
    /Stored locally as boc\.motion/);
  const systemReduced = h.motionStatusText(
    { mode: "system", systemReduced: true });
  assert.match(systemReduced,
    /asks for reduced motion/);
  assert.match(systemReduced, /currently reduced/);
  const reduced = h.motionStatusText(
    { mode: "reduced", demo: true });
  assert.match(reduced, /is reduced/);
  assert.match(reduced, /whatever the OS/);
  assert.match(reduced, /DEMO: nothing persists/);
  const full = h.motionStatusText(
    { mode: "full", systemReduced: true });
  assert.match(full, /even if the OS asks/);
  assert.match(full, /OS setting itself is unchanged/);
  assert.match(full, /currently full/);
  assert.match(h.motionStatusText({ mode: "bogus" }),
    /is system/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.motionStatusText({ mode: "reduced",
    turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.motionStatusText(
    { mode: "full", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "reduced",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runMotionSlash("status"), true);
  assert.equal(h.state.motionPref, "reduced");
  assert.equal(h.stored.length, 0);
  assert.match(h.toasts[0], /Motion is reduced/);
});

test("runner: reduced syncs buttons, dataset, storage", () => {
  const h = harness();
  assert.equal(h.runMotionSlash("reduced"), true);
  assert.equal(h.state.motionPref, "reduced");
  assert.equal(h.rootEl.dataset.motion, "reduced");
  assert.equal(h.prefBtns[0].attrs["aria-pressed"], "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"], "true");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"], "false");
  assert.deepEqual(h.stored,
    [["boc.motion", "reduced"]]);
  assert.match(h.toasts[0], /Motion: reduced/);
  assert.match(h.toasts[0],
    /Live replies still arrive as sent/);
});

test("runner: toggle cycles system, reduced, full", () => {
  const h = harness();
  assert.equal(h.runMotionSlash("toggle"), true);
  assert.equal(h.state.motionPref, "reduced");
  assert.equal(h.runMotionSlash("toggle"), true);
  assert.equal(h.state.motionPref, "full");
  assert.equal(h.runMotionSlash("toggle"), true);
  assert.equal(h.state.motionPref, "system");
  assert.deepEqual(h.stored,
    [["boc.motion", "reduced"],
     ["boc.motion", "full"],
     ["boc.motion", "system"]]);
  /* System toast names what the OS asks. */
  assert.match(h.toasts[2], /OS/);
});

test("runner: already-set named, stores nothing", () => {
  const h = harness({ mode: "full",
    systemReduced: true });
  assert.equal(h.runMotionSlash("full"), true);
  assert.match(h.toasts[0],
    /Already set: motion is full/);
  assert.equal(h.stored.length, 0);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ mode: "full" });
  assert.equal(h.runMotionSlash("frobnicate-secret"),
    false);
  assert.equal(h.state.motionPref, "full");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runMotionSlash("reduced"), true);
  assert.equal(demo.state.motionPref, "reduced");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0], /DEMO: nothing persists/);
});

test("CSS: data-motion gates, system keeps the OS rule", () => {
  /* Reduced stills everything outright;
   * the OS media query still applies
   * unless full overrides it in-app. */
  assert.match(css,
    /html\[data-motion="reduced"\] \.spinner/);
  assert.match(css,
    /html\[data-motion="reduced"\] \*,/);
  assert.match(css,
    /animation: none !important; transition: none !important;/);
  assert.match(css, /@media \(prefers-reduced-motion: reduce\)/);
  assert.match(css,
    /html:not\(\[data-motion="full"\]\) \.spinner/);
  assert.match(css,
    /html:not\(\[data-motion="full"\]\) \*,/);
  /* No unscoped OS block left to defeat full. */
  assert.ok(!/^\s+\*, \*::before/m.test(css));
  /* Resolved before first paint, validated. */
  assert.match(themeInit, /boc\.motion/);
  assert.match(themeInit, /dataset\.motion = motion/);
  /* State init: validated storage, DEMO system. */
  assert.match(app, /motionPref: DEMO \? "system"/);
  assert.match(app, /storageGet\("boc\.motion"\)/);
  /* The two JS motion decisions go through
   * the one resolver, not a load-time flag. */
  assert.match(app, /reducedMotion\(\) \? "auto" : "smooth"/);
  assert.match(app, /!text \|\| reducedMotion\(\) \|\| SCENE/);
  assert.ok(!app.includes("REDUCED_MOTION ?"));
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "motion": \{/);
  assert.match(app, /runMotionSlash\(rest\)/);
  assert.match(app, /motion: "Motion/);
  assert.match(app, /"width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Motion: " \+/);
  assert.match(app, /"Motion status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 189: \/motion acts/);
  assert.match(app, /parseMotionSlash\(motionMatch\[2\]/);
  assert.match(html, /data-motion-pref="system"/);
  assert.match(html, /data-motion-pref="reduced"/);
  assert.match(html, /data-motion-pref="full"/);
  assert.match(html,
    /<kbd>\/motion \[status\|system\|reduced\|full\|toggle\]<\/kbd>/);
  assert.match(i18n, /motionGroup: "Motion"/);
  assert.match(i18n, /motionGroup: "الحركة"/);
  assert.match(app, /scene === "motion-slash"/);
  assert.match(shots, /"width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=motion-slash/);
  assert.match(checks, /motion slash verbs did not fail/);
});
