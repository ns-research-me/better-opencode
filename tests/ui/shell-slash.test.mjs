/* Round 183 shell slash: !command ran locally
 * since round 86, but typing the slash form by
 * reflex (/shell git status) went to the model as
 * a billed prompt, and there was no typed way to
 * ask whether a command can run now or what its
 * limits are. Now /shell <command> is the same
 * local runner as !<command> and status/report
 * only reports that state and those limits,
 * running, sending and contacting nothing; bare
 * refuses. Parser, status text and runner
 * exercised for real; wiring is static contract;
 * the DEMO scene exercises the real handler in
 * check-ui.mjs. UI-only: no core/CLI/shell change
 * (shell still uncompiled on this VM — missing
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

const helperSrc = app.slice(app.indexOf("function parseShellSlash"),
  app.indexOf("// ---------------------------------------------------------------- !shell escape"));

function harness(opts = {}) {
  const state = {
    turnInFlight: !!opts.turnInFlight,
    sending: !!opts.sending,
    pendingPermission: !!opts.pendingPermission,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const calls = [];
  const make = new Function("state", "toast", "announce",
    "DEMO", "runShellEscape",
    helperSrc +
    "\nreturn { parseShellSlash, shellStatusText," +
    " runShellSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    () => {}, !!opts.demo,
    (command) => { calls.push(command); });
  return { ...api, state, toasts, calls };
}

test("status/report join; command form runs", () => {
  const h = harness();
  for (const arg of ["status", "REPORT"]) {
    assert.deepEqual(h.parseShellSlash(arg),
      { action: "status" }, arg);
  }
  assert.deepEqual(h.parseShellSlash("git status"),
    { action: "run", command: "git status" });
  assert.deepEqual(h.parseShellSlash("  ls -la  "),
    { action: "run", command: "ls -la" });
});

test("only exact words are verbs; -- escapes", () => {
  const h = harness();
  assert.deepEqual(h.parseShellSlash("status --help"),
    { action: "run", command: "status --help" });
  assert.deepEqual(h.parseShellSlash("-- status"),
    { action: "run", command: "status" });
  assert.deepEqual(h.parseShellSlash("-- report now"),
    { action: "run", command: "report now" });
});

test("bare and lone -- refuse, run nothing", () => {
  const h = harness();
  for (const arg of ["", "  ", "--"]) {
    const parsed = h.parseShellSlash(arg);
    assert.match(parsed.error,
      /Usage: \/shell \[status\|<command>\]/, arg);
    assert.match(parsed.error,
      /Nothing was run or sent/, arg);
  }
});

test("idle: can run now, limits named, no snapshot", () => {
  const h = harness();
  const text = h.shellStatusText({});
  assert.match(text, /can run now/);
  assert.match(text, /same runner as !<command>/);
  assert.match(text, /no permission prompt/);
  assert.match(text, /stdin closed/);
  assert.match(text, /killed after 120s/);
  assert.match(text, /20000/);
  assert.match(text, /not\s+sandboxed/);
  assert.match(text, /Status ran and sent nothing/);
  assert.ok(!text.includes("Snapshot only"));
});

test("running turn: waits, snapshot labelled", () => {
  const h = harness();
  const text = h.shellStatusText({ turnInFlight: true });
  assert.match(text, /a model turn is running/);
  assert.match(text, /does not queue/);
  assert.match(text, /Snapshot only/);
});

test("shell busy and permission named distinctly", () => {
  const h = harness();
  const shell = h.shellStatusText({ sending: true });
  assert.match(shell, /already running/);
  assert.match(shell, /no backend stop/);
  assert.ok(!shell.includes("Snapshot only"));
  const perm = h.shellStatusText(
    { permissionWaiting: true });
  assert.match(perm, /permission prompt is/);
  assert.match(perm, /does not answer it/);
});

test("queue and demo reported", () => {
  const h = harness();
  const text = h.shellStatusText({ turnInFlight: true,
    queued: 2, permissionWaiting: true, demo: true });
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
  assert.match(text, /DEMO: simulated state/);
  const one = h.shellStatusText({ queued: 1 });
  assert.match(one, /1 queued prompt is unaffected/);
});

test("runner: status runs and sends nothing", () => {
  const h = harness({ turnInFlight: true, sending: true,
    queue: [{ text: "x" }] });
  assert.equal(h.runShellSlash("status"), true);
  assert.equal(h.calls.length, 0);
  assert.match(h.toasts[0], /a model turn is running/);
});

test("runner: command goes to the same runner", () => {
  const h = harness();
  assert.equal(h.runShellSlash("git status"), true);
  assert.deepEqual(h.calls, ["git status"]);
  assert.equal(h.runShellSlash("-- status"), true);
  assert.deepEqual(h.calls, ["git status", "status"]);
});

test("runner: busy command waits, unrepeated", () => {
  const h = harness({ sending: true });
  assert.equal(h.runShellSlash("echo sekritword"), false);
  assert.equal(h.calls.length, 0);
  assert.ok(!h.toasts[0].includes("sekritword"));
  assert.match(h.toasts[0], /does\s+not queue/);
  const perm = harness({ pendingPermission: true });
  assert.equal(perm.runShellSlash("ls"), false);
  assert.equal(perm.calls.length, 0);
});

test("runner: bare refuses; permission not answered", () => {
  const h = harness({ pendingPermission: true });
  assert.equal(h.runShellSlash(""), false);
  assert.equal(h.calls.length, 0);
  assert.match(h.toasts[0], /Usage: \/shell/);
  assert.equal(h.runShellSlash("report"), true);
  assert.equal(h.state.pendingPermission, true);
  assert.match(h.toasts[1], /does not answer it/);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "shell": \{/);
  assert.match(app, /runShellSlash\(rest\)/);
  assert.match(app, /shell: "Run your own command locally/);
  assert.match(app,
    /status\/report reports whether one can run/);
  assert.match(app, /"Shell status \(runs nothing\)"/);
  assert.match(app, /"\/shell status"/);
  assert.match(app, /"Run a shell command/);
  /* Mid-turn path: status joins immediately,
   * custom wins, a command keeps its text. */
  assert.match(app, /Round 183: \/shell status acts/);
  assert.match(app, /parseShellSlash\(shellMatch\[2\]/);
  assert.match(app,
    /parsed\.action !== "status"/);
  assert.match(html,
    /<kbd>\/shell \[status\|&lt;command&gt;\]<\/kbd>/);
  assert.match(html,
    /and \/shell status; every other built-in waits/);
  assert.match(app, /scene === "shell-slash"/);
  assert.match(shots,
    /"stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=shell-slash/);
  assert.match(checks, /shell slash verbs did not fail/);
});
