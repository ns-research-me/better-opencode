/* Round 105 slash typo guard: a near-miss unknown slash
 * (/modles, /delet, /stopx) used to clear the composer and
 * fail at the backend as an unknown command — or queue
 * mid-turn and fail later. It now refuses locally with a
 * did-you-mean, text kept in the composer. Exact built-ins /
 * customs and far unknowns are untouched (the backend's fresh
 * discovery is authoritative; the UI list can be stale).
 * The helper logic is exercised for real by extracting it;
 * wiring is static contract (the Tauri shell cannot compile
 * on the dev VM — missing webkit2gtk/gtk); the DEMO scene
 * exercises the real submit/queue paths in check-ui.mjs.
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

const builtin = app.match(/const BUILTIN_SLASH = \[([^\]]+)\]/)[1]
  .match(/"([a-z-]+)"/g).map((n) => n.slice(1, -1));
const helperSrc = app.slice(app.indexOf("function slashEditDistance"),
  app.indexOf("function slashTokenAtCursor"));
const makeGuard = (customNames) => new Function(
  "BUILTIN_SLASH", "state",
  helperSrc + "\nreturn { slashSuggestion, unknownSlashTypo };")(
  builtin, { customCommands: customNames.map((name) => ({ name })) });
const guard = makeGuard(["review", "explain", "git-tools:commit-msg"]);

test("transposition and one-edit typos suggest the known name", () => {
  assert.equal(guard.slashSuggestion("modles"), "models");
  assert.equal(guard.slashSuggestion("delet"), "delete");
  assert.equal(guard.slashSuggestion("archve"), "archive");
  assert.equal(guard.slashSuggestion("stopx"), "stop");
  assert.equal(guard.slashSuggestion("reveiw"), "review");
  assert.equal(guard.slashSuggestion("mpc"), "mcp");
});

test("unique prefixes suggest; distant prefixes do not", () => {
  assert.equal(guard.slashSuggestion("arch"), "archive");
  assert.equal(guard.slashSuggestion("term"), "terminal");
  assert.equal(guard.slashSuggestion("set"), "setup"); // settings is too far, setup (round 132) is not
});

test("exact and far names suggest nothing", () => {
  assert.equal(guard.slashSuggestion("models"), null);
  assert.equal(guard.slashSuggestion("review"), null);
  assert.equal(guard.slashSuggestion("frobnicate"), null);
  assert.equal(guard.slashSuggestion("tmp"), null);
});

test("unknownSlashTypo parses only a bare slash invocation", () => {
  assert.deepEqual(guard.unknownSlashTypo("/modles"),
    { name: "modles", suggestion: "models" });
  assert.deepEqual(guard.unknownSlashTypo("  /reveiw src/main.rs"),
    { name: "reveiw", suggestion: "review" });
  assert.equal(guard.unknownSlashTypo("/models"), null);
  assert.equal(guard.unknownSlashTypo("/review src/main.rs"), null);
  assert.equal(guard.unknownSlashTypo("/frobnicate please"), null);
  assert.equal(guard.unknownSlashTypo("/usr/bin is a path"), null);
  assert.equal(guard.unknownSlashTypo("//modles"), null);
  assert.equal(guard.unknownSlashTypo("what about /modles"), null);
});

test("a custom command wins even a builtin-shaped name", () => {
  const custom = makeGuard(["modles"]);
  assert.equal(custom.unknownSlashTypo("/modles"), null);
});

test("idle submit refuses before the composer clears", () => {
  const submit = app.slice(app.indexOf('$("composer").addEventListener("submit"'),
    app.indexOf('$("attach-image").addEventListener'));
  const guardAt = submit.indexOf("if (refuseSlashTypo(text)) return;");
  const clearAt = submit.indexOf('input.value = "";');
  assert.ok(guardAt >= 0 && guardAt < clearAt);
  assert.match(app, /did you mean \//);
  assert.match(app, /Nothing was sent; your text stays in/);
  assert.match(app, /sends it as a literal prompt/);
});

test("queue path refuses before permission/queueing, /stop exact first", () => {
  const queue = app.slice(app.indexOf("function queueSubmit(text) {"),
    app.indexOf("function holdQueue("));
  const stopAt = queue.indexOf('"/stop status" : "/stop"');
  const guardAt = queue.indexOf("if (refuseSlashTypo(text)) return true;");
  const permAt = queue.indexOf("if (state.pendingPermission)");
  const queueAt = queue.indexOf("queuePrompt(queuedText)");
  assert.ok(stopAt >= 0 && stopAt < guardAt && guardAt < permAt);
  assert.ok(guardAt < queueAt);
});

test("slash menu empty state suggests; Settings + scene documented", () => {
  assert.match(app, /const suggestion = slashSuggestion\(token\.query\.toLowerCase\(\)\)/);
  assert.match(html, /<kbd>\/modles<\/kbd>/);
  assert.match(html, /did-you-mean/);
  assert.match(app, /scene === "slash-typo"/);
  assert.match(app, /"\/modles", "\/delet", "\/archve"/);
  assert.match(shots, /"slash-strict",\s*"slash-typo",\s*"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
