/* Round 132 setup by typing: re-running the setup wizard was
 * a Settings button and a palette entry only, so typing
 * /setup went to the model as a prompt. Now /setup [step]
 * (aliases /wizard /onboarding) opens the same wizard,
 * optionally at welcome/key/folder/permissions (1-4).
 * Opening it changes nothing by itself. Parser and status
 * text exercised for real; wiring is static contract; the
 * DEMO scene exercises the real handlers in check-ui.mjs.
 * UI-only: no core/CLI/shell change (shell still uncompiled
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

const helperSrc = app.slice(app.indexOf("function parseSetupSlash"),
  app.indexOf("function runSetupSlash"));
const make = new Function(helperSrc +
  "\nreturn { parseSetupSlash, setupStatusText };");
const n = make();

test("bare opens at Welcome", () => {
  for (const arg of ["", "   ", null, "welcome", "WELCOME",
                     "language", "theme", "1"]) {
    assert.deepEqual(n.parseSetupSlash(arg),
      { step: 0, label: "Welcome" }, String(arg));
  }
});

test("step names and numbers land on their steps", () => {
  for (const arg of ["key", "model", "provider", "api-key",
                     "API key", "2"]) {
    assert.equal(n.parseSetupSlash(arg).step, 1, arg);
    assert.equal(n.parseSetupSlash(arg).label, "Model + API key", arg);
  }
  for (const arg of ["folder", "project", "tools", "3"]) {
    assert.equal(n.parseSetupSlash(arg).step, 2, arg);
  }
  for (const arg of ["permissions", "plan", "build", "4"]) {
    assert.equal(n.parseSetupSlash(arg).step, 3, arg);
  }
});

test("extra words refuse, opening nothing", () => {
  for (const arg of ["key please", "folder now", "welcome back"]) {
    const err = n.parseSetupSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/setup \[status\|welcome\|key\|folder\|permissions\]/);
    assert.match(err, /Nothing was opened/);
  }
});

test("unknown step refuses with usage, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "0", "5", "mcp",
                     "<redacted>"]) {
    const err = n.parseSetupSlash(arg).error;
    assert.match(err, /does not know that step/);
    assert.match(err, /never paste a key in the composer/);
    assert.match(err, /Opening it changes nothing by itself/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
    assert.ok(!err.includes("secret"), "step must not be echoed");
  }
});

test("status text: opening changes nothing, keyring not storage", () => {
  const text = n.setupStatusText(n.parseSetupSlash("key"),
    { demo: false });
  assert.match(text, /step 2 of 4: Model \+ API key/);
  assert.match(text, /Opening it changes nothing by itself/);
  assert.match(text, /only what you pick, save or choose/);
  assert.match(text, /Skip\/Esc\/finish mark it done/);
  assert.match(text, /OS keyring, never browser storage/);
  assert.ok(!text.includes("DEMO"));
});

test("status text: DEMO discards keys, folder needs backend", () => {
  const text = n.setupStatusText(n.parseSetupSlash("folder"),
    { demo: true });
  assert.match(text, /step 3 of 4: Project folder \+ tools/);
  assert.match(text, /DEMO: keys typed here are discarded/);
  assert.match(text, /folder picking needs the desktop backend/);
});

test("guards: permission prompt and running turn refuse first", () => {
  const run = app.slice(app.indexOf("function runSetupSlash"),
    app.indexOf("function openOnboarding"));
  assert.match(run, /state\.pendingPermission/);
  assert.match(run, /permission prompt first/);
  assert.match(run, /state\.turnInFlight \|\| state\.sending/);
  assert.match(run, /Wait for the current turn to finish before \/setup/);
  /* Guards run before the wizard opens. */
  assert.ok(run.indexOf("pendingPermission") <
    run.indexOf("openOnboarding(parsed.step)"));
  assert.ok(run.indexOf("turnInFlight") <
    run.indexOf("openOnboarding(parsed.step)"));
});

test("one shared wizard, built-ins, palette, Settings, DEMO", () => {
  assert.match(app, /function openOnboarding\(step\)/);
  assert.match(app, /alreadyOpen/);
  assert.match(app,
    /add\("action", "Run setup wizard", "\/setup", \(\) => runSetupSlash\(""\)\)/);
  assert.match(app, /"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /setup: "Setup wizard/);
  assert.match(app, /case "setup": case "wizard": case "onboarding": \{/);
  assert.match(html,
    /<kbd>\/setup \[status\|welcome\|key\|folder\|permissions\]<\/kbd>/);
  assert.match(html, /Opening it changes nothing by itself/);
  assert.match(html,
    /\/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "setup-slash"/);
  assert.match(shots, /"tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
  /* Round 178: status/report act mid-turn in
   * queueSubmit; opening still waits there. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /Round 178: \/setup status/);
  assert.match(queue, /\/setup waits for this turn/);
});
