/* Round 156 usage status by typing: bare /usage opened
 * the panel and every argument refused — asking what a
 * long turn had cost so far meant opening the panel
 * (which refreshes the summary) and reading the cards
 * by eye, and mid-turn it refused to queue. Now /usage
 * [status|show|hide|close] (alias /cost; bare still
 * opens and refreshes) reports only the summary already
 * loaded, changing nothing; status/hide act immediately
 * mid-turn, bare/show wait. Status opens, closes,
 * refreshes and changes nothing, a never-loaded summary
 * is never dressed as no recorded usage, an older shell
 * is unavailable not empty, unknown pricing is counted
 * never guessed; hide changes no recorded usage.
 * Parser, status text and runner exercised for real
 * (stubbed DOM); wiring is static contract; the DEMO
 * scene exercises the real handler in check-ui.mjs.
 * UI-only: no core/CLI/shell change (shell still
 * uncompiled on this VM — missing webkit2gtk/gtk).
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

/* Formatters + parser + status + runner (the harness
 * stubs openUsage/closeModal and the modal/state the
 * runner reads). */
const fmtSrc = app.slice(app.indexOf("function fmtTokens"),
  app.indexOf("async function refreshUsage"));
const helperSrc = app.slice(
  app.indexOf("/* Round 156: /usage [status"),
  app.indexOf("function sessionActionTitle"));

const SUMMARY = {
  all: { calls: 14, prompt_tokens: 182400,
    completion_tokens: 39100, total_tokens: 221500,
    cost_usd: 0, unknown_cost_calls: 3 },
  session: { calls: 9, prompt_tokens: 121000,
    completion_tokens: 26400, total_tokens: 147400,
    cost_usd: 0, unknown_cost_calls: 0 },
  by_model: [{}, {}],
  recent: [{}, {}],
};

function harness() {
  const modal = { hidden: true };
  const state = { caps: {}, usageSummary: null };
  const toasts = [];
  let opened = 0;
  const make = new Function("$", "toast", "DEMO", "state",
    "openUsage", "closeModal",
    fmtSrc + helperSrc +
    "\nreturn { parseUsageSlash, usageStatusText," +
    " runUsageSlash };");
  const api = make(
    (id) => id === "usage-modal" ? modal : null,
    (msg) => toasts.push(msg), false, state,
    async () => {
      opened++;
      modal.hidden = false;
      /* Opening refreshes the summary (openUsage). */
      if (state.caps.usage !== false) {
        state.usageSummary = SUMMARY;
      }
    },
    () => { modal.hidden = true; });
  return { ...api, modal, state, toasts,
    opened: () => opened };
}

test("bare still opens; status/show/hide/close are verbs", () => {
  const h = harness();
  assert.equal(h.parseUsageSlash("").action, "open");
  assert.equal(h.parseUsageSlash(null).action, "open");
  assert.equal(h.parseUsageSlash("", "cost").action, "open");
  for (const arg of ["status", "STATUS", "report"]) {
    assert.equal(h.parseUsageSlash(arg).action, "status", arg);
  }
  for (const arg of ["show", "open"]) {
    assert.equal(h.parseUsageSlash(arg).action, "show", arg);
  }
  for (const arg of ["hide", "close"]) {
    assert.equal(h.parseUsageSlash(arg).action, "hide", arg);
  }
});

test("unknown word refuses unrepeated, opens nothing", async () => {
  const h = harness();
  for (const arg of ["nope-word", "status please",
                     "<redacted>"]) {
    const err = h.parseUsageSlash(arg).error;
    assert.match(err, /does not filter or change recorded usage/);
    assert.match(err, /never paste a key in the composer/);
    assert.ok(!err.includes(arg),
      "argument must not be echoed: " + arg);
  }
  /* The alias names itself in the refusal. */
  assert.match(h.parseUsageSlash("nope-word", "cost").error,
    /^\/cost takes no arguments/);
  assert.equal(await h.runUsageSlash("nope-word"), false);
  assert.equal(h.modal.hidden, true);
  assert.equal(h.opened(), 0);
});

test("status text: loaded totals, unknown pricing, scope", () => {
  const h = harness();
  const open = h.usageStatusText({ open: true,
    summary: SUMMARY, demo: false });
  assert.match(open,
    /^Usage: open — loaded session totals: 9 calls, 147,400 tokens/);
  assert.match(open, /all sessions 14 calls, 221,500 tokens/);
  assert.match(open, /est\. \$0\.00 \+ 3 unknown-pricing calls/);
  assert.match(open, /2 models in the loaded breakdown/);
  assert.match(open, /2 recent calls listed/);
  assert.match(open,
    /nothing was opened, closed, refreshed or changed/);
  assert.match(open, /unknown pricing is counted, never guessed/);
  const hidden = h.usageStatusText({ open: false,
    summary: SUMMARY, demo: true });
  assert.match(hidden, /^Usage: hidden — loaded session totals/);
  assert.match(hidden, /put away, not changed/);
  assert.match(hidden, /DEMO: mock usage, nothing persists/);
});

test("never-loaded and unavailable are not empty", () => {
  const h = harness();
  const none = h.usageStatusText({ open: false,
    summary: null, demo: false });
  assert.match(none, /no usage summary has loaded yet/);
  assert.match(none, /not proof no usage is recorded/);
  const zero = h.usageStatusText({ open: false, demo: false,
    summary: { all: { calls: 0, total_tokens: 0 },
      session: null, by_model: [], recent: [] } });
  assert.match(zero, /no provider-reported calls yet/);
  assert.match(zero, /not proof nothing ran/);
  const unavailable = h.usageStatusText({ open: false,
    unavailable: true, summary: null, demo: false });
  assert.match(unavailable, /no get_usage_summary command/);
  assert.match(unavailable, /recorded usage is unaffected/);
  assert.match(unavailable, /`boc usage`/);
});

test("runner: status changes nothing, hide/show/bare", async () => {
  const h = harness();
  assert.equal(await h.runUsageSlash("status"), true);
  assert.equal(h.modal.hidden, true);
  assert.equal(h.opened(), 0);
  assert.match(h.toasts.at(-1), /no usage summary has loaded yet/);
  assert.equal(await h.runUsageSlash("hide"), true);
  assert.match(h.toasts.at(-1), /already hidden/);
  assert.match(h.toasts.at(-1),
    /No recorded usage was changed/);
  assert.equal(await h.runUsageSlash("show"), true);
  assert.equal(h.modal.hidden, false);
  assert.match(h.toasts.at(-1), /^Usage shown/);
  assert.equal(await h.runUsageSlash("show"), true);
  assert.match(h.toasts.at(-1), /already open/);
  assert.equal(await h.runUsageSlash("status", "cost"), true);
  assert.match(h.toasts.at(-1), /^Usage: open — loaded session/);
  assert.equal(await h.runUsageSlash("close"), true);
  assert.equal(h.modal.hidden, true);
  assert.match(h.toasts.at(-1),
    /changes no recorded usage/);
  /* Status after the load reports without reopening. */
  const before = h.opened();
  assert.equal(await h.runUsageSlash("status"), true);
  assert.equal(h.opened(), before);
  assert.match(h.toasts.at(-1), /^Usage: hidden/);
  /* Bare keeps the plain open-and-refresh, no toast. */
  const toastsBefore = h.toasts.length;
  assert.equal(await h.runUsageSlash(""), true);
  assert.equal(h.modal.hidden, false);
  assert.equal(h.toasts.length, toastsBefore);
});

test("mid-turn queue path: status/hide now, open forms wait", () => {
  assert.match(app,
    /Round 156: \/usage \(alias \/cost\) status and hide act/);
  assert.match(app, /const usageMatch =/);
  assert.match(app,
    /runUsageSlash\(usageMatch\[2\] \|\| "", usageMatch\[1\]\)/);
  /* Custom Markdown /usage or /cost wins for its own name. */
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === usageMatch\[1\]\)\) \{/);
  /* Bare/show keep their text; invalid too. */
  assert.match(app, /opens the usage panel — wait for this turn/);
  assert.match(app,
    /parsed\.error \+ " Your text stays in the composer\."/);
});

test("palette, autocomplete, shortcuts and DEMO scene wiring", () => {
  assert.match(app, /usage: "Token usage & cost/);
  assert.match(app,
    /status, show, hide or close \(status\/hide work mid-turn\)/);
  assert.match(app,
    /add\("action", "Token usage & cost", "\/usage show",\s*\(\) => runUsageSlash\("show"\)/);
  assert.match(app,
    /add\("action", "Usage status \(loaded summary\)",\s*"\/usage status", \(\) => runUsageSlash\("status"\)/);
  assert.match(app, /case "usage": case "cost": \{/);
  assert.match(app, /runUsageSlash\(rest, name\)/);
  assert.match(html,
    /<kbd>\/usage \[status\|show\|hide\|close\]<\/kbd>/);
  assert.match(html, /already loaded<\/strong>/);
  assert.match(html, /change no recorded usage<\/strong>/);
  assert.match(html,
    /immediately mid-turn<\/strong> like <kbd>\/settings status<\/kbd>/);
  assert.match(html, /\/usage status\/hide, \/connect status, \/model status\/switch and \/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
  assert.match(app, /scene === "usage-status"/);
  assert.match(app, /queueSubmit\("\/usage status"\)/);
  assert.match(app, /queueSubmit\("\/cost"\)/);
  assert.match(shots,
    /"permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
