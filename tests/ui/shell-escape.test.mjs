/* Round 86 !shell escape: `!command` in the composer runs locally
 * (backend run_shell_escape) and stores the labelled output in the
 * session; `!!text` is a literal prompt; DEMO simulates and says so.
 * Static contract checks (the Tauri shell cannot compile on the
 * dev VM — missing webkit2gtk/gtk).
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
const shell = read("src-tauri/src/main.rs");

test("!shell is intercepted in the composer before slash/model", () => {
  assert.match(app, /function parseBangInput/);
  assert.match(app, /startsWith\("!!"\)/);
  assert.match(app, /handleBangInput\(text\)/);
  /* Bang handling runs before built-in slash dispatch. */
  assert.ok(app.indexOf("handleBangInput(text)") <
    app.indexOf("runBuiltinSlash(text)"));
  assert.match(app, /invoke\("run_shell_escape"/);
  /* Documented where users look: hint + Settings shortcut list. */
  assert.match(html, /!shell/);
  assert.match(html, /<kbd>!command<\/kbd>/);
  assert.match(html, /!!text sends a literal prompt/);
});

test("DEMO simulates !shell honestly; shell stores the result", () => {
  assert.match(app, /case "run_shell_escape"/);
  assert.match(app, /nothing was executed/);
  assert.match(app, /DEMO: !shell simulated/);
  /* Shell command exists, is registered, appends the labelled
   * user message, and contacts no model. */
  assert.match(shell, /async fn run_shell_escape/);
  assert.match(shell, /append_message\(&session_id, &Message::user/);
  assert.match(shell, /^\s+run_shell_escape,$/m);
});
