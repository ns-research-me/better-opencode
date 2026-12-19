/* Round 186 follow streaming output: round 97
 * made streaming follow only near the bottom
 * (smart) with a New activity pill scrolled up,
 * but that one behaviour was fixed — no lock-on
 * for a long turn, no opt-out while reading at
 * the bottom. Now /follow
 * [status|smart|always|never], palette entries
 * and Settings -> Appearance share one runner,
 * persisted locally as boc.followMode (validated,
 * smart default); DEMO persists nothing and
 * starts smart. Display only, every verb acts
 * mid-turn and beside a permission prompt without
 * answering it; your own acts still jump in
 * every mode and terminal output keeps its own
 * scrolling. Parser, status text, runner and the
 * scroll decision exercised for real; wiring is
 * static contract; the DEMO scene exercises the
 * real handler in check-ui.mjs. UI-only: no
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

const helperSrc = app.slice(
  app.indexOf("const FOLLOW_MODES"),
  app.indexOf("function parseShellSlash"));

function harness(opts = {}) {
  const state = {
    followMode: opts.mode || "smart",
    turnInFlight: !!opts.turnInFlight,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const stored = [];
  const scrolls = [];
  let pillRefreshes = 0;
  const prefBtns = ["smart", "always", "never"].map((pref) => ({
    attrs: {},
    getAttribute: () => pref,
    setAttribute(k, v) { this.attrs[k] = v; },
  }));
  const rootEl = { dataset: {} };
  const document = {
    documentElement: rootEl,
    querySelectorAll: (sel) =>
      sel === "[data-follow-pref]" ? prefBtns : [],
  };
  const make = new Function("state", "toast", "announce",
    "DEMO", "storageSet", "document", "scrollMessages",
    "updateJumpLatest",
    helperSrc +
    "\nreturn { parseFollowSlash, followStatusText," +
    " runFollowSlash, applyFollowMode, validFollowMode };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (k, v) => stored.push([k, v]), document,
    (force) => scrolls.push(force),
    () => { pillRefreshes += 1; });
  return { ...api, state, toasts, stored, rootEl,
    prefBtns, scrolls,
    pillRefreshes: () => pillRefreshes };
}

test("bare/status/report only report", () => {
  const h = harness();
  for (const arg of ["", "status", "REPORT", "check"]) {
    assert.deepEqual(h.parseFollowSlash(arg),
      { action: "status" }, arg);
  }
});

test("smart/always/never parse, case-insensitively", () => {
  const h = harness();
  for (const arg of ["smart", "SMART", "auto", "default"]) {
    assert.deepEqual(h.parseFollowSlash(arg),
      { action: "set", mode: "smart" }, arg);
  }
  assert.deepEqual(h.parseFollowSlash("ALWAYS"),
    { action: "set", mode: "always" });
  assert.deepEqual(h.parseFollowSlash("never"),
    { action: "set", mode: "never" });
});

test("unknown arguments refuse unrepeated", () => {
  const h = harness();
  for (const arg of ["frobnicate-secret", "always please",
      "sometimes", "toggle"]) {
    const parsed = h.parseFollowSlash(arg);
    assert.match(parsed.error, /Usage: \/follow/, arg);
    assert.ok(!parsed.error.includes(arg), arg);
    assert.match(parsed.error, /Nothing was changed/, arg);
  }
});

test("status names mode, scope and honest limits", () => {
  const h = harness();
  const smart = h.followStatusText({ mode: "smart" });
  assert.match(smart, /Follow streaming output is smart/);
  assert.match(smart, /\(the default\)/);
  assert.match(smart, /near the bottom/);
  assert.match(smart, /New activity pill/);
  assert.match(smart, /Your own acts still jump/);
  assert.match(smart, /Terminal output/);
  assert.match(smart, /Display only/);
  assert.match(smart, /Stored locally as boc\.followMode/);
  const always = h.followStatusText(
    { mode: "always", demo: true });
  assert.match(always, /is always/);
  assert.match(always, /even while you are scrolled up/);
  assert.match(always, /DEMO: nothing persists/);
  const never = h.followStatusText({ mode: "never" });
  assert.match(never, /never scroll the transcript/);
  /* A hand-edited stored value falls back to smart. */
  assert.equal(h.validFollowMode("bogus"), "smart");
  assert.match(h.followStatusText({ mode: "bogus" }),
    /is smart/);
});

test("status mid-turn: queue and permission named", () => {
  const h = harness();
  const text = h.followStatusText({ mode: "always",
    turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /A turn is running/);
  assert.match(text, /does not steer or stop it/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(h.followStatusText(
    { mode: "smart", queued: 1 }),
    /1 queued prompt is unaffected/);
});

test("runner: status changes and stores nothing", () => {
  const h = harness({ mode: "never",
    turnInFlight: true, queue: [{ text: "x" }] });
  assert.equal(h.runFollowSlash("status"), true);
  assert.equal(h.state.followMode, "never");
  assert.equal(h.stored.length, 0);
  assert.equal(h.scrolls.length, 0);
  assert.match(h.toasts[0],
    /Follow streaming output is never/);
});

test("runner: always jumps at once, syncs buttons/storage", () => {
  const h = harness();
  assert.equal(h.runFollowSlash("always"), true);
  assert.equal(h.state.followMode, "always");
  assert.equal(h.rootEl.dataset.followMode, "always");
  assert.deepEqual(h.scrolls, [true]);
  assert.equal(h.prefBtns[0].attrs["aria-pressed"], "false");
  assert.equal(h.prefBtns[1].attrs["aria-pressed"], "true");
  assert.equal(h.prefBtns[2].attrs["aria-pressed"], "false");
  assert.deepEqual(h.stored, [["boc.followMode", "always"]]);
  assert.match(h.toasts[0],
    /Follow streaming output: always/);
});

test("runner: never/smart refresh the pill, never jump", () => {
  const h = harness({ mode: "always" });
  assert.equal(h.runFollowSlash("never"), true);
  assert.equal(h.state.followMode, "never");
  assert.equal(h.scrolls.length, 0);
  assert.equal(h.pillRefreshes(), 1);
  assert.deepEqual(h.stored, [["boc.followMode", "never"]]);
  assert.equal(h.runFollowSlash("smart"), true);
  assert.equal(h.state.followMode, "smart");
  assert.equal(h.scrolls.length, 0);
  assert.equal(h.pillRefreshes(), 2);
});

test("runner: already-set named, stores nothing", () => {
  const h = harness({ mode: "always" });
  assert.equal(h.runFollowSlash("always"), true);
  assert.match(h.toasts[0],
    /Already set: follow streaming output is always/);
  assert.equal(h.stored.length, 0);
  assert.equal(h.scrolls.length, 0);
});

test("runner: refusal changes nothing; DEMO stores nothing", () => {
  const h = harness({ mode: "never" });
  assert.equal(h.runFollowSlash("frobnicate-secret"), false);
  assert.equal(h.state.followMode, "never");
  assert.equal(h.stored.length, 0);
  assert.ok(!h.toasts[0].includes("frobnicate-secret"));
  const demo = harness({ demo: true });
  assert.equal(demo.runFollowSlash("always"), true);
  assert.equal(demo.state.followMode, "always");
  assert.equal(demo.stored.length, 0);
  assert.match(demo.toasts[0], /DEMO: nothing persists/);
});

test("scroll decision: mode gates updates, force always jumps", () => {
  const fn = app.slice(app.indexOf("function scrollMessages"),
    app.indexOf("function jumpToLatest"));
  assert.match(fn, /const follow = state\.followMode \|\| "smart";/);
  assert.match(fn,
    /if \(force \|\| follow === "always" \|\|\n      \(follow === "smart" && nearBottom\(\)\)\) \{/);
  assert.match(fn, /state\.unseenBelow = true;/);
  /* State init: validated storage, DEMO starts smart. */
  assert.match(app, /followMode: DEMO \? "smart"/);
  assert.match(app, /storageGet\("boc\.followMode"\)/);
});

test("slash, palette, Settings, DEMO wiring", () => {
  assert.match(app, /case "follow": \{/);
  assert.match(app, /runFollowSlash\(rest\)/);
  assert.match(app, /follow: "Follow streaming output/);
  assert.match(app, /"shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /"Follow streaming output: " \+/);
  assert.match(app, /"Follow status \(change nothing\)"/);
  /* Mid-turn path: every verb joins immediately,
   * custom wins, an invalid word keeps its text. */
  assert.match(app, /Round 186: \/follow acts/);
  assert.match(app, /parseFollowSlash\(followMatch\[2\]/);
  assert.match(html, /data-follow-pref="smart"/);
  assert.match(html, /data-follow-pref="always"/);
  assert.match(html, /data-follow-pref="never"/);
  assert.match(html, /<kbd>\/follow \[status\|smart\|always\|never\]<\/kbd>/);
  assert.match(app, /scene === "follow-slash"/);
  assert.match(shots, /"wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=follow-slash/);
  assert.match(checks, /follow slash verbs did not fail/);
});
