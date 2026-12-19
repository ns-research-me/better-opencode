/* Round 108 reasoning variant picker: core/CLI/config had
 * reasoning_effort since round 66 (Experiential Labs guard
 * round 83: low/high/max only, never medium/minimal, and
 * parallel_tool_calls is never sent to that preset), but the
 * app had no control — changing variant meant editing
 * config.json or boc chat --reasoning-effort. Now a Reasoning
 * picker beside the model + /variant [level|default] (alias
 * /effort) send the choice per turn (send/edit/regenerate);
 * Default sends no UI choice, so config/provider default
 * applies. Minimal/medium are disabled for Experiential Labs,
 * refused by name, never mapped; switching to it with one
 * chosen resets to Default with a toast. Parser exercised for
 * real by extracting it; wiring is static contract (the Tauri
 * shell cannot compile on the dev VM — missing
 * webkit2gtk/gtk); the DEMO scene exercises the real handlers
 * in check-ui.mjs.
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
const shell = read("src-tauri/src/main.rs");
const core = read("crates/core/src/provider.rs");
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("const REASONING_EFFORTS"),
  app.indexOf("// ---------------------------------------------------------------- state + dom"));
const { parse, allowed, efforts, experiential } = new Function(
  helperSrc + "\nreturn { parse: parseVariantSlash, " +
  "allowed: reasoningEffortAllowed, efforts: REASONING_EFFORTS, " +
  "experiential: EXPERIENTIAL_REASONING_EFFORTS };")();

test("levels parse; no argument reports; default clears the UI choice", () => {
  for (const level of ["minimal", "low", "medium", "high", "max"]) {
    assert.deepEqual(parse(level, "inferway"), { effort: level });
    assert.deepEqual(parse(" " + level.toUpperCase() + " ", null),
      { effort: level });
  }
  assert.deepEqual(parse("", "inferway"), { report: true });
  assert.deepEqual(parse("   ", null), { report: true });
  assert.deepEqual(parse("default", "experiential-labs"), { effort: null });
  assert.deepEqual(parse("config", null), { effort: null });
});

test("Experiential Labs: low/high/max only, never mapped", () => {
  for (const level of ["low", "high", "max"]) {
    assert.deepEqual(parse(level, "experiential-labs"), { effort: level });
    assert.ok(allowed("experiential-labs", level));
  }
  for (const level of ["minimal", "medium"]) {
    const err = parse(level, "experiential-labs").error;
    assert.match(err, /low\/high\/max only/);
    assert.match(err, /never mapped/);
    assert.match(err, /Nothing was changed/);
    assert.ok(!allowed("experiential-labs", level));
    /* The same level is fine for other presets. */
    assert.deepEqual(parse(level, "inferway"), { effort: level });
  }
  assert.ok(allowed("experiential-labs", null));
});

test("off/none refuse honestly; junk refuses unrepeated (round 159)", () => {
  for (const arg of ["off", "none"]) {
    const err = parse(arg, "inferway").error;
    assert.match(err, /does not suppress a configured level/);
    assert.match(err, /boc config unset reasoning_effort/);
  }
  assert.match(parse("turbo", null).error, /not a reasoning level/);
  assert.match(parse("high please", null).error, /Usage: \/variant/);
  assert.match(parse("--high", null).error, /not a reasoning level/);
});

test("UI level lists cannot drift from core", () => {
  assert.deepEqual(efforts,
    ["minimal", "low", "medium", "high", "max"]);
  assert.deepEqual(experiential, ["low", "high", "max"]);
  assert.match(core,
    /REASONING_EFFORT_VALUES: &\[&str\] = &\["minimal", "low", "medium", "high", "max"\]/);
  assert.match(core,
    /EXPERIENTIAL_LABS_REASONING_EFFORTS: &\[&str\] = &\["low", "high", "max"\]/);
  /* The guard's fix names the picker, not only the CLI flag. */
  assert.match(core, /app's Reasoning picker/);
});

test("picker, built-ins, autocomplete info and palette are wired", () => {
  assert.match(html, /id="reasoning-effort-select"/);
  assert.match(html, /<option value="">Default \(config\)<\/option>/);
  assert.match(html, /<option value="max">max<\/option>/);
  assert.match(html, /Experiential Labs variants are low\/high\/max only/);
  assert.match(app, /"variant", "effort",/);
  assert.match(app, /variant: "Reasoning effort/);
  assert.match(app, /effort: "Reasoning effort/);
  assert.match(app, /"Reasoning effort: Default \(config\)", "\/variant default"/);
  assert.match(app, /reasoningEffortAllowed\(selectedPresetId\(\), level\)/);
});

test("choice persists validated, resets announced, never mapped", () => {
  assert.match(app, /storageGet\("boc\.reasoningEffort"\)/);
  assert.match(app, /REASONING_EFFORTS\.includes\(\s*storageGet\("boc\.reasoningEffort"\)\)/);
  assert.match(app, /function refreshReasoningEffort\(\)/);
  assert.match(app, /opt\.disabled = !!opt\.value &&/);
  assert.match(app, /Reasoning effort reset to Default/);
  assert.match(app, /never mapped to another level/);
  assert.match(app, /\$\("reasoning-effort-select"\)\.addEventListener\("change"/);
});

test("every turn kind sends it; shell resolves flag-over-config", () => {
  assert.match(app, /reasoningEffort: state\.reasoningEffort,/);
  /* send / regenerate / edit all take the parameter. */
  assert.equal((shell.match(/reasoning_effort: Option<String>,/g) || []).length, 4);
  assert.match(shell, /boc_core::parse_reasoning_effort\(level\)\?/);
  assert.match(shell, /reasoning_effort: ui_reasoning_effort,/);
  assert.match(shell, /losing config value is not validated/);
  /* DEMO mirrors the guard instead of always succeeding. */
  assert.match(app, /cannot be sent to Experiential " \+\s*"Labs: its variants are low\/high\/max only \(DEMO\)/);
});

test("Settings documents it; DEMO scene is registered", () => {
  assert.match(html, /<kbd>\/variant \[status\|level\|default\]<\/kbd>/);
  assert.match(html, /alias <kbd>\/effort<\/kbd>/);
  assert.match(html, /\/remember \/connect \/variant \/effort \/language \/lang \/pin/);
  assert.match(app, /scene === "variant"/);
  assert.match(app, /runBuiltinSlash\("\/variant medium"\)/);
  assert.match(app, /runBuiltinSlash\("\/variant max"\)/);
  assert.match(shots, /"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
