/* Round 133 voice by typing: voice input was the composer
 * "Voice (stub)" button and a palette entry only, so typing
 * /voice went to the model as a prompt. Now /voice [status]
 * reports the stub honestly; on/off refuse by name because
 * dictation needs a microphone-permission flow and a
 * transcription provider choice that are not built (provider
 * choice parked). Parser and status text exercised for real;
 * wiring is static contract; the DEMO scene exercises the
 * real handlers in check-ui.mjs. UI-only: no core/CLI/shell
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

const helperSrc = app.slice(app.indexOf("function parseVoiceSlash"),
  app.indexOf("function runVoiceSlash"));
const make = new Function(helperSrc +
  "\nreturn { parseVoiceSlash, voiceStatusText };");
const n = make();

test("bare and status report the stub", () => {
  for (const arg of ["", "   ", null, "status", "STATUS", "show"]) {
    assert.deepEqual(n.parseVoiceSlash(arg),
      { action: "status" }, String(arg));
  }
});

test("on/start/record refuse: cannot be turned on", () => {
  for (const arg of ["on", "enable", "start", "record",
                     "listen", "dictate"]) {
    const err = n.parseVoiceSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /cannot be turned on/);
    assert.match(err, /microphone-permission flow/);
    assert.match(err, /transcription provider choice/);
    assert.match(err, /Nothing was recorded/);
  }
});

test("off/stop refuse: nothing is running", () => {
  for (const arg of ["off", "disable", "stop"]) {
    const err = n.parseVoiceSlash(arg).error;
    assert.match(err, /not running/);
    assert.match(err, /nothing to turn off/);
    assert.match(err, /no microphone is accessed/);
  }
});

test("extra words refuse, accessing nothing", () => {
  for (const arg of ["status please", "on now", "show me"]) {
    const err = n.parseVoiceSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/voice \[status\]/);
    assert.match(err, /Nothing was accessed, recorded or sent/);
  }
});

test("unknown word refuses with usage, unrepeated", () => {
  for (const arg of ["frobnicate-secret", "<redacted>"]) {
    const err = n.parseVoiceSlash(arg).error;
    assert.match(err, /does not know that word/);
    assert.match(err, /never paste a key in the composer/);
    assert.ok(!err.includes(arg), "argument must not be echoed");
    assert.ok(!err.includes("secret"), "word must not be echoed");
  }
});

test("status text: stub, no mic, type instead", () => {
  const text = n.voiceStatusText({ demo: false });
  assert.match(text, /Voice input is a stub/);
  assert.match(text, /no microphone is accessed/);
  assert.match(text, /nothing is recorded, transcribed or sent/);
  assert.match(text, /not built yet; type instead/);
  assert.ok(!text.includes("DEMO"));
});

test("status text: DEMO report is simulated too", () => {
  const text = n.voiceStatusText({ demo: true });
  assert.match(text, /DEMO: this report is simulated too/);
  assert.match(text, /accesses no microphone here/);
});

test("mid-turn path, built-ins, palette, Settings, DEMO", () => {
  /* queueSubmit runs /voice immediately, before the typo
   * guard, and a custom Markdown /voice still wins. */
  const queue = app.slice(app.indexOf("function queueSubmit"),
    app.indexOf("function holdQueue"));
  assert.match(queue, /\/\(voice\)/);
  assert.match(queue, /cmd\.name\.toLowerCase\(\) === "voice"/);
  assert.ok(queue.indexOf('"(voice)"') <
    queue.indexOf("refuseSlashTypo(text)"));
  assert.match(app, /"setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /voice: "Voice input status/);
  assert.match(app, /case "voice": \{/);
  assert.match(app,
    /"Voice input \(stub \\u2014 not available yet\)", "\/voice"/);
  assert.match(html, /<kbd>\/voice \[status\]<\/kbd>/);
  assert.match(html, /there is no on\/off/);
  assert.match(html,
    /\/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\)/);
  assert.match(app, /scene === "voice-slash"/);
  assert.match(shots, /"update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
  /* The stub itself still touches no microphone API. */
  assert.ok(!/getUserMedia|MediaRecorder|SpeechRecognition/
    .test(app), "no microphone API may appear");
});
