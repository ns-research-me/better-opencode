/* Round 131 update by typing (round 177: status
 * mid-turn, see update-status.test.mjs): checking for updates was a
 * Settings button and a palette entry only, so typing
 * /update went to the model as a prompt. Now /update
 * [status|check] (alias /updates) reports the last verdict
 * bare, contacting nothing, and check runs the one shared
 * checkForUpdates. Check only — there is no install verb.
 * Parser and status text exercised for real; wiring is
 * static contract; the DEMO scene exercises the real
 * handlers in check-ui.mjs. UI-only: no core/CLI/shell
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

const helperSrc = app.slice(app.indexOf("function parseUpdateSlash"),
  app.indexOf("async function runUpdateSlash"));
const make = new Function(helperSrc +
  "\nreturn { parseUpdateSlash, updateStatusText };");
const n = make();

test("bare/status reports, check verb", () => {
  for (const arg of ["", "   ", null, "status", "STATUS", "show", "report", "REPORT"]) {
    assert.deepEqual(n.parseUpdateSlash(arg),
      { action: "status" }, String(arg));
  }
  assert.deepEqual(n.parseUpdateSlash("check"), { action: "check" });
  assert.deepEqual(n.parseUpdateSlash(" CHECK "), { action: "check" });
});

test("extra words refuse, checking nothing", () => {
  for (const arg of ["check now", "status quo", "check please"]) {
    const err = n.parseUpdateSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/update \[status\|report\|check\]/);
    assert.match(err, /Nothing was checked/);
  }
});

test("unknown verb refuses with usage, unrepeated — no install verb", () => {
  for (const arg of ["frobnicate-secret", "install", "download",
                     "upgrade", "yes", "<redacted>"]) {
    const err = n.parseUpdateSlash(arg).error;
    assert.match(err, /does not know that verb/);
    assert.match(err, /Usage: \/update/);
    assert.match(err, /nothing downloads or installs/);
    /* install/download appear in the usage itself ("nothing
     * downloads or installs"), so only the secret-shaped
     * arguments are checked for echoing. */
    if (!["install", "download"].includes(arg)) {
      assert.ok(!err.includes(arg), "argument must not be echoed");
    }
    assert.ok(!err.includes("secret"), "verb must not be echoed");
  }
});

test("status text: not checked yet is not up to date", () => {
  const text = n.updateStatusText(null, { demo: false });
  assert.match(text, /Not checked yet this session/);
  assert.match(text, /nothing about whether a newer version exists/);
  assert.match(text, /\/update check runs the check/);
  assert.match(text, /none while no endpoint is configured/);
  assert.match(text, /nothing downloads or installs/);
  assert.ok(!text.includes("up to date per"));
  assert.ok(!text.includes("DEMO"));
});

test("status text: not_configured checked nothing", () => {
  const text = n.updateStatusText(
    { status: "not_configured", current_version: "0.1.0",
      latest_version: null, published_at: null },
    { demo: false });
  assert.match(text, /Update check: not configured/);
  assert.match(text, /running 0\.1\.0/);
  assert.match(text, /nothing was checked/);
  assert.match(text, /does not say it is the latest version/);
  assert.match(text, /Bare \/update reports this without contacting/);
});

test("status text: up-to-date and update-available are per-manifest", () => {
  const up = n.updateStatusText(
    { status: "up_to_date", current_version: "0.1.0",
      latest_version: "0.1.0", published_at: "2026-12-01" },
    { demo: false });
  assert.match(up, /up to date per the manifest/);
  assert.match(up, /manifest lists 0\.1\.0/);
  assert.match(up, /published 2026-12-01/);
  const avail = n.updateStatusText(
    { status: "update_available", current_version: "0.1.0",
      latest_version: "0.2.0", published_at: null },
    { demo: false });
  assert.match(avail, /an update is available per the manifest/);
  assert.match(avail, /nothing was downloaded or installed/);
  assert.match(avail, /Settings → Updates has the release page/);
});

test("status text: failed, unavailable, checking, DEMO", () => {
  const failed = n.updateStatusText(
    { status: "check_failed", message: "manifest timed out" },
    { demo: false });
  assert.match(failed, /Update check failed: manifest timed out/);
  const unavailable = n.updateStatusText(
    { status: "unavailable" }, { demo: false });
  assert.match(unavailable, /Update check unavailable/);
  assert.match(unavailable, /no check was made/);
  const checking = n.updateStatusText(null,
    { demo: false, checking: true });
  assert.match(checking, /already running/);
  assert.match(checking, /no second check was started/);
  const demo = n.updateStatusText(
    { status: "not_configured", current_version: "0.1.0" },
    { demo: true });
  assert.match(demo, /DEMO: simulated verdict, nothing was contacted/);
});

test("one shared check, cached verdict, built-ins, palette, Settings, DEMO", () => {
  assert.match(app, /async function checkForUpdates\(opts\)/);
  assert.match(app, /async function runUpdateSlash\(rest\)/);
  assert.match(app, /state\.updateLastCheck = res/);
  assert.match(app, /if \(state\.updateChecking\)/);
  assert.match(app, /demoDesktopState\.updateChecks \+= 1/);
  /* Button, palette and slash share it; announce toasts. */
  assert.match(app,
    /\$\("check-updates"\)\.addEventListener\("click", checkForUpdates\)/);
  assert.match(app,
    /add\("action", "Check for updates \(check only\)", "\/update check",\s*\(\) => runUpdateSlash\("check"\)\)/);
  assert.match(app,
    /add\("action", "Update status \(change nothing\)", "\/update status",\s*\(\) => runUpdateSlash\("status"\)\)/);
  assert.match(app, /"history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /update: "Updates/);
  assert.match(app, /case "update": case "updates": \{/);
  assert.match(html,
    /<kbd>\/update \[status\|report\|check\]<\/kbd>/);
  assert.match(html, /there is deliberately no install verb/);
  assert.match(html, /\/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "update-slash"/);
  assert.match(shots,
    /"notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
  /* Round 177: queueSubmit runs status/report/bare
   * immediately mid-turn; check waits there and in
   * the runner. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.ok(queue.includes("runUpdateSlash"));
  assert.match(queue, /\/update check waits for this turn/);
});
