/* Round 91 prompt queue: while a turn runs the composer used to
 * lock, so the next prompt waited in the user's head (or a notes
 * app). Now Enter queues it — panel above the composer, Send reads
 * Queue — and queued prompts send one by one after a clean finish.
 * A stopped/failed turn holds the queue for an explicit Send next
 * now; entries bind session + mode so they cannot land in the
 * wrong transcript; built-in slash actions and !shell refuse to
 * queue (running later, out of sight, is not what typing them
 * means); attachments wait. In-memory only, like prompt history.
 * Static contract checks; the DEMO scene exercises the staged
 * state in scripts/check-ui.mjs. UI-only: no core/CLI/shell change.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const html = read("ui/index.html");
const app = read("ui/app.js");
const i18n = read("ui/i18n.js");
const css = read("ui/styles.css");

test("queue panel above the composer; Send becomes Queue while busy", () => {
  assert.match(html, /id="queue-panel" hidden/);
  assert.ok(html.indexOf('id="queue-panel"') <
    html.indexOf('id="composer-input"'));
  assert.match(html, /id="queue-resume"/);
  assert.match(html, /id="queue-clear"/);
  assert.match(html, /id="queue-list"/);
  assert.match(i18n, /queue: "Queue"/);
  assert.match(i18n, /queuedPrompts: "Queued prompts"/);
  assert.match(i18n, /queue: "إدراج بالانتظار"/);
  assert.match(css, /#queue-panel/);
  /* Queue mode is exactly: busy and not paused on permission.
   * The permission modal still locks the composer behind it. */
  assert.match(app, /function queueModeActive\(\) \{\n {2}return state\.sending && !state\.pendingPermission && !state\.pendingQuestion;/);
  assert.match(app, /const queueing = !enabled && queueModeActive\(\);/);
  assert.match(app, /\$\("composer-input"\)\.disabled = !enabled && !queueing;/);
  /* Attachments/voice stay disabled while busy — text only, and
   * staging an image mid-turn is refused rather than silently
   * attaching to a later send. */
  assert.match(app, /\$\("attach-image"\)\.disabled = !enabled;/);
  assert.match(app, /queued prompts are text only/);
  /* Busy submit goes to the queue gate before anything clears. */
  const submit = app.slice(app.indexOf('$("composer").addEventListener("submit"'));
  assert.ok(submit.indexOf("queueSubmit(text)") <
    submit.indexOf('input.value = "";'));
  /* Settings documents it, in-memory limit included. */
  assert.match(html, /Enter <strong>queues<\/strong> your next prompt/);
  assert.match(html, /held — not auto-sent — if you stop the turn/);
});

test("queue binds session+mode, caps, and refuses local actions", () => {
  assert.match(app, /const MAX_QUEUED_PROMPTS = 10;/);
  assert.match(app, /text, sessionId: state\.activeSessionId,/);
  /* Round 181: an explicit /plan|/build mode is captured
   * on the entry only; otherwise the composer mode. */
  assert.match(app, /mode: mode === "plan" \|\| mode === "build" \? mode : state\.mode,/);
  /* Built-ins and !shell refuse with the text kept; custom
   * commands queue verbatim (custom wins the name clash, as in
   * runBuiltinSlash); !!literal queues as the literal prompt. */
  assert.match(app, /!shell does not queue/);
  assert.match(app, /is a local action and does not /);
  assert.match(app, /cmd\.name\.toLowerCase\(\) === slash\[1\]\.toLowerCase\(\)/);
  assert.match(app, /const queuedText = bang \? bang\.literal : text;/);
  /* Full queue / permission pause keep the text in the composer. */
  assert.match(app, /Your text stays in the composer/);
  assert.match(app, /Answer the permission prompt first/);
  /* Entries render as text, never HTML, with edit/remove. */
  assert.match(app, /text\.textContent = entry\.text; \/\/ text, never HTML/);
  assert.match(app, /function editQueuedPrompt/);
  assert.match(app, /other session/);
  /* In-memory only: the queue is never persisted. */
  assert.doesNotMatch(app, /storageSet\("boc\.[^"]*queue/i);
  assert.match(app, /promptQueue: \[\], queueHeld: false,/);
});

test("clean finish drains one by one; stop/failure holds", () => {
  /* runTurnUi finally: stopped/failed holds, clean drains. */
  assert.match(app, /if \(state\.turnStopped\) holdQueue\("you stopped this turn\."\);/);
  assert.match(app, /holdQueue\("this turn failed\."\);\n {6}\} else drainQueue\(\);/);
  /* DEMO permission continuation and !shell drain/hold too; a
   * re-pause stays locked instead of enabling behind the modal. */
  assert.match(app, /if \(resumeFailed\) holdQueue\("this turn failed\."\);\n {8}else drainQueue\(\);/);
  assert.match(app, /The continuation paused again: stay locked/);
  assert.match(app, /if \(shellFailed\) holdQueue\("the !shell command did not run\."\);\n {4}else drainQueue\(\);/);
  /* Drain refuses while busy/paused/held, holds a head entry
   * bound to another session, restores its mode, then sends —
   * that turn's finish drains the next, so they go one by one. */
  assert.match(app, /if \(state\.sending \|\| state\.pendingPermission \|\| state\.pendingQuestion \|\|/);
  assert.match(app, /head\.sessionId !== state\.activeSessionId/);
  assert.match(app, /if \(head\.mode && head\.mode !== state\.mode\) setMode\(head\.mode, false\);/);
  assert.match(app, /sendMessage\(head\.text\);/);
  /* Held queue resumes only explicitly: panel button + palette. */
  assert.match(app, /\$\("queue-resume"\)\.addEventListener\("click"/);
  assert.match(app, /add\("action", "Send next queued prompt"/);
  assert.match(app, /add\("action", "Clear queued prompts"/);
  /* DEMO scene stages it through the real path, labelled. */
  assert.match(app, /scene === "queue"/);
  assert.match(app, /queued " \+\n {6}"prompts below will not send/);
});
