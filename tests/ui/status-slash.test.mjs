/* Round 134 status by typing: "where am I?" (session,
 * project, mode, model, turn/queue state) sat scattered
 * across the sidebar, composer footer, queue panel and
 * Settings, and typing /status went to the model as a
 * billed prompt. Now /status [show|copy] reports it from
 * already-loaded UI state only: nothing contacted, no
 * key/provider/MCP checked, nothing changed; copy puts
 * the same report on the clipboard. Parser and report
 * text exercised for real; wiring is static contract;
 * the DEMO scene exercises the real handlers in
 * check-ui.mjs. UI-only: no core/CLI/shell change (shell
 * still uncompiled on this VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseStatusSlash"),
  app.indexOf("function currentStatusText"));
const make = new Function(helperSrc +
  "\nreturn { parseStatusSlash, statusReportText };");
const n = make();

test("bare, show and report show the report", () => {
  for (const arg of ["", "   ", null, "show", "SHOW", "report", "status"]) {
    assert.deepEqual(n.parseStatusSlash(arg),
      { action: "show" }, String(arg));
  }
});

test("copy copies the same report", () => {
  assert.deepEqual(n.parseStatusSlash("copy"), { action: "copy" });
  assert.deepEqual(n.parseStatusSlash(" COPY "), { action: "copy" });
});

test("unknown and extra words refuse, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "show please",
                     "copy now", "doctor"]) {
    const err = n.parseStatusSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/status \[show\|copy\]/);
    assert.match(err, /Nothing was contacted or changed/);
    assert.ok(!err.includes("secret"), "word must not be echoed");
  }
});

test("report names session, project, mode, model, state", () => {
  const text = n.statusReportText({
    demo: false, sessionTitle: "Fix the parser",
    sessionId: "abc123", pinned: true,
    projectPath: "~/projects/parser",
    worktreeBranch: "boc/docs-pass", mode: "plan",
    modelName: "Mock Model", modelId: "mock::m1",
    reasoningEffort: "high", turnRunning: true,
    queued: 2, queueHeld: true, staged: 1,
    tasksDone: 2, tasksTotal: 4, notify: true,
  });
  assert.match(text, /Status — session “Fix the parser” \(abc123\), pinned/);
  assert.match(text, /project ~\/projects\/parser \(worktree boc\/docs-pass\)/);
  assert.match(text, /Plan mode, model Mock Model \(mock::m1\)/);
  assert.match(text, /reasoning high, turn running, 2 queued \(held\)/);
  assert.match(text, /1 staged image, tasks 2\/4 done/);
  assert.match(text, /turn-complete notification on/);
  assert.ok(!text.includes("DEMO"));
});

test("report is honest about what it did not check", () => {
  const text = n.statusReportText({ demo: false });
  assert.match(text, /no session open yet/);
  assert.match(text, /Build mode, no model selected yet/);
  assert.match(text, /reasoning Default \(config\/provider\)/);
  assert.match(text, /idle, 0 queued/);
  assert.match(text, /nothing was contacted, no key, provider or MCP server was checked/);
  assert.match(text, /nothing was changed \(config\/key diagnostics: boc doctor/);
});

test("permission wait outranks running; archived named", () => {
  const text = n.statusReportText({
    sessionTitle: "Old", sessionId: "x1", archived: true,
    mode: "build", modelName: "M", modelId: "M",
    turnRunning: true, pendingPermission: true, queued: 0,
  });
  assert.match(text, /archived/);
  assert.match(text, /waiting on a permission prompt/);
  assert.ok(!text.includes("turn running"));
  /* Model name equal to id is not repeated in parens. */
  assert.ok(!text.includes("model M (M)"));
});

test("long titles and paths are capped, not echoed whole", () => {
  const text = n.statusReportText({
    sessionTitle: "t".repeat(200), sessionId: "i".repeat(40),
    projectPath: "/" + "p".repeat(200), mode: "build",
  });
  assert.ok(!text.includes("t".repeat(61)));
  assert.ok(!text.includes("i".repeat(13)));
  assert.ok(!text.includes("p".repeat(81)));
  assert.match(text, /…/);
});

test("mid-turn path, built-ins, palette, Settings, DEMO", () => {
  /* queueSubmit runs /status immediately, before the typo
   * guard, and a custom Markdown /status still wins. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /\/\(status\)/);
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "status"/);
  assert.ok(queue.indexOf('"(status)"') <
    queue.indexOf("refuseSlashTypo(text)"));
  assert.match(app, /"onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /status: "Where am I/);
  assert.match(app, /case "status": \{/);
  assert.match(app, /"Session status \(where am I\)", "\/status"/);
  assert.match(app, /"Copy session status report", "\/status copy"/);
  assert.match(html, /<kbd>\/status \[show\|copy\]<\/kbd>/);
  assert.match(html, /already-loaded UI state/);
  assert.match(html, /\/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "status-slash"/);
  assert.match(shots, /"voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
