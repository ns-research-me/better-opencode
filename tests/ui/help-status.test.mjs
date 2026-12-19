/* Round 180 help status mid-turn: opening help
 * existed since round 120, but asking whether
 * the palette is open, what filter is in its
 * box and what it can list meant opening it,
 * and typed mid-turn every form refused to
 * queue, even though Ctrl+P already opened it
 * beside a running turn. Now status/report
 * reports that state opening and running
 * nothing, and opening/filtering itself acts
 * immediately mid-turn too (filtering runs
 * nothing; picking an entry is still the act).
 * Parser, status text and runner exercised for
 * real; wiring is static contract; the DEMO
 * scene exercises the real handler in
 * check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM —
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

const helperSrc = app.slice(app.indexOf("function parseHelpSlash"),
  app.indexOf("/* The one way into the palette"));

function harness(opts = {}) {
  const session = opts.noSession ? null : { id: "s1" };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    palette: { items: Array.from(
      { length: opts.itemCount || 0 }), active: 0 },
    customCommands: Array.from(
      { length: opts.customCount || 0 }),
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const calls = [];
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "openPalette", "$", "BUILTIN_SLASH",
    helperSrc +
    "\nreturn { parseHelpSlash, helpStatusText," +
    " runHelpSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    (filter) => { calls.push(["open", filter]);
      return !opts.openBlocked; },
    (id) => id === "palette-modal"
      ? { hidden: !opts.paletteOpen }
      : { value: opts.filter || "" },
    Array.from({ length: 68 }));
  return { ...api, state, toasts, calls };
}

test("status/report join; filters unchanged", () => {
  const h = harness();
  for (const arg of ["status", "REPORT"]) {
    assert.deepEqual(h.parseHelpSlash(arg),
      { status: true }, arg);
  }
  assert.deepEqual(h.parseHelpSlash(""), { filter: null });
  assert.deepEqual(h.parseHelpSlash("terminal"),
    { filter: "terminal" });
  assert.deepEqual(h.parseHelpSlash("--locked"),
    { filter: "--locked" });
  assert.deepEqual(h.parseHelpSlash("/"), { filter: "/" });
});

test("only exact words are verbs; -- escapes", () => {
  const h = harness();
  assert.deepEqual(h.parseHelpSlash("status please"),
    { filter: "status please" });
  assert.deepEqual(h.parseHelpSlash("-- status"),
    { filter: "status" });
  assert.deepEqual(h.parseHelpSlash("-- report"),
    { filter: "report" });
});

test("punctuation-only and over-100 still refuse", () => {
  const h = harness();
  assert.match(h.parseHelpSlash("!!!").error,
    /needs a word to filter by/);
  assert.match(h.parseHelpSlash("x".repeat(101)).error,
    /101 characters; keep it under 100/);
});

test("closed palette: nothing claimed, opens nothing", () => {
  const h = harness();
  const text = h.helpStatusText({ paletteOpen: false,
    builtinCount: 68, customCount: 2 });
  assert.match(text, /palette is closed/);
  assert.match(text, /68 built-in slash commands/);
  assert.match(text, /2 loaded custom commands/);
  assert.match(text, /loaded list only/);
  assert.match(text, /Status opened and ran nothing/);
  assert.match(text, /contacted no backend/);
  assert.ok(!text.includes("Snapshot only"));
});

test("open palette, filter counted not repeated", () => {
  const h = harness();
  const text = h.helpStatusText({ paletteOpen: true,
    filterLength: 8, itemCount: 3, builtinCount: 68,
    customCount: 1, demo: true });
  assert.match(text, /palette is open/);
  assert.match(text,
    /8-character filter \(counted, not repeated here\)/);
  assert.match(text, /3 entries are shown/);
  assert.match(text, /1 loaded custom command \(/);
  assert.match(text, /\/help -- status/);
  assert.match(text, /DEMO: mock palette state/);
});

test("mid-turn snapshot, queue and permission", () => {
  const h = harness();
  const text = h.helpStatusText({ paletteOpen: false,
    builtinCount: 68, turnRunning: true, queued: 2,
    permissionWaiting: true });
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /status opened and ran nothing/);
  assert.match(text,
    /opening help or filtering it also acts mid-turn/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
});

test("runner: status opens and runs nothing", () => {
  const h = harness({ paletteOpen: true,
    filter: "secretword", itemCount: 4, customCount: 1 });
  assert.equal(h.runHelpSlash("status"), true);
  assert.equal(h.calls.length, 0);
  assert.match(h.toasts[0], /10-character filter/);
  assert.ok(!h.toasts[0].includes("secretword"));
});

test("runner: status and opening act mid-turn", () => {
  const h = harness({ turnRunning: true,
    queue: [{ sessionId: "s1" }, { sessionId: "other" }] });
  assert.equal(h.runHelpSlash("report"), true);
  assert.match(h.toasts[0], /Snapshot only/);
  assert.match(h.toasts[0], /1 queued prompt is unaffected/);
  assert.equal(h.runHelpSlash("reasoning"), true);
  assert.deepEqual(h.calls, [["open", "reasoning"]]);
  assert.match(h.toasts[1], /Nothing has run yet/);
  assert.equal(h.runHelpSlash(""), true);
  assert.deepEqual(h.calls[1], ["open", null]);
});

test("runner: permission waits opening, not status", () => {
  const h = harness({ pendingPermission: true });
  assert.equal(h.runHelpSlash("status"), true);
  assert.match(h.toasts[0], /does not answer it/);
  assert.equal(h.runHelpSlash("terminal"), false);
  assert.match(h.toasts[1], /permission prompt first/);
  assert.match(h.toasts[1], /does not open over it/);
  assert.equal(h.calls.length, 0);
});

test("runner: bad filter refuses, opens nothing", () => {
  const h = harness();
  assert.equal(h.runHelpSlash("!!!"), false);
  assert.match(h.toasts[0], /nothing was opened/);
  assert.equal(h.calls.length, 0);
});

test("runner: blocked open is named, not silent", () => {
  const h = harness({ openBlocked: true });
  assert.equal(h.runHelpSlash("terminal"), false);
  assert.match(h.toasts[0], /does not open over it/);
  assert.deepEqual(h.calls, [["open", "terminal"]]);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "help": \{/);
  assert.match(app, /runHelpSlash\(rest\)/);
  assert.match(app, /help: "Command palette/);
  assert.match(app,
    /status reports it \(works mid-turn, opens nothing\)/);
  assert.match(app, /"Help status \(opens nothing\)"/);
  assert.match(app, /"\/help status"/);
  assert.match(app, /"Find a command\\u2026"/);
  /* Mid-turn path: status + opening act, custom wins. */
  assert.match(app, /Round 180: \/help status/);
  assert.match(app, /help did not open and your text stays/);
  assert.match(html,
    /<kbd>\/help \[status\|filter\]<\/kbd>/);
  assert.match(html,
    /and \/help status and opening help itself and \/plan status, bare \/plan and a \/plan prompt queued under Plan \(same for \/build\) and \/stop status and \/shell status; every other built-in waits/);
  assert.match(app, /scene === "help-status"/);
  assert.match(shots,
    /"setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=help-status/);
  assert.match(checks, /help status verbs did not fail/);
});
