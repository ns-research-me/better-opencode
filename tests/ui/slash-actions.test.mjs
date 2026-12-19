/* Round 93 reflex slash actions: /retry /fork /rename /usage
 * /cost /theme /copy. Every handler already existed behind a
 * button, the palette or the sidebar — typing the command used
 * to send it to the model as a prompt. Now runBuiltinSlash
 * intercepts them locally (custom Markdown commands keep
 * precedence, queueing refuses them like every built-in).
 * Static contract checks (the Tauri shell cannot compile on
 * the dev VM — missing webkit2gtk/gtk); the DEMO scene
 * exercises rename/fork/theme + the menu in check-ui.mjs.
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

test("the seven names are built-ins with descriptions", () => {
  for (const name of ["retry", "fork", "rename", "usage", "cost",
    "theme", "copy"]) {
    assert.ok(app.includes(`"${name}"`), `/${name} must be a built-in`);
    assert.match(app, new RegExp(`${name}: "`),
      `/${name} needs a slash-menu description`);
  }
  /* One list feeds autocomplete, palette and queue refusal, so
   * listing them there wires all three; custom precedence and
   * the does-not-queue rule are the shared code paths. */
  assert.match(app, /BUILTIN_SLASH\.includes\(slash\[1\]\.toLowerCase\(\)\)/);
  assert.match(app, /is a local action and does not/);
  assert.match(html, /\/retry \/edit \/fork \/rename \/usage \/cost \/theme \/copy/);
});

test("/retry regenerates the latest prompt, refuses args and busy", () => {
  assert.match(app, /case "retry":/);
  /* Round 173: /retry [status] goes through
   * runRetrySlash/parseRetrySlash (retry-status.test);
   * bare still regenerates, other words refuse. */
  assert.match(app, /runRetrySlash\(rest\)/);
  assert.match(app, /regenerateMessage\(users\[users\.length - 1\]\)/);
  assert.match(app, /Usage: \/retry or \/retry status/);
  assert.match(app, /Nothing to retry/);
  assert.match(app, /Wait for the current turn to finish before " \+\s*"\/retry/);
});

test("/fork and /rename act on the active session, titles bounded", () => {
  assert.match(app, /case "fork":/);
  /* Round 141: /fork [title] | prompt <n> [title] goes
   * through runForkSlash/parseForkSlash (fork-prompt.test). */
  assert.match(app, /runForkSlash\(rest\)/);
  /* Title arg only when given: the sidebar fork's argument
   * shape is unchanged for an older shell. */
  assert.match(app, /if \(title\) args\.title = title/);
  assert.match(app, /Wait for the current turn to finish before \/fork/);
  assert.match(app, /case "rename":/);
  assert.match(app, /runRenameSlash\(rest\)/);
  assert.match(app, /Usage: \/rename <new title>/);
  /* Overlong titles are refused, never silently truncated
   * (round 172: counted as characters like core
   * validate_session_title, control characters refused). */
  assert.match(app, /\[\.\.\.text\]\.length > 200/);
  assert.match(app, /refused, not truncated/);
  assert.match(app, /already titled/);
});

test("/usage, /cost and /theme validate their arguments", () => {
  assert.match(app, /case "usage": case "cost":/);
  /* Round 156: /usage [status|show|hide|close] goes
   * through runUsageSlash/parseUsageSlash
   * (usage-status.test). */
  assert.match(app, /runUsageSlash\(rest, name\)/);
  assert.match(app, /openUsage\(\)/);
  assert.match(app, /case "theme":/);
  /* Round 147: /theme [status|toggle|system|light|dark]
   * goes through runThemeSlash/parseThemeSlash
   * (theme-slash.test); the echoed-word refusal is gone. */
  assert.match(app, /runThemeSlash\(rest\)/);
  assert.match(app, /\["system", "light", "dark"\]\.includes\(pref\)/);
  assert.ok(!app.includes("is not a theme"));
});

test("/copy copies the last reply's raw Markdown, not reasoning", () => {
  assert.match(app, /case "copy":/);
  /* Errors and empty/tool-only bubbles are skipped; the raw
   * source is kept on the element at render and at stream
   * finalize, so rendered text is never what gets copied. */
  assert.match(app, /\.msg\.assistant:not\(\.error\)/);
  assert.match(app, /copyText\(last\.dataset\.content, "Last reply"\)/);
  assert.match(app, /function rememberAssistantContent/);
  assert.match(app, /rememberAssistantContent\(live\.body, text\)/);
  assert.match(app, /rememberAssistantContent\(el, text\)/);
  assert.match(app, /Nothing to copy/);
  assert.match(app, /streaming reply is not complete yet/);
});

test("palette and DEMO scene offer the same actions, labelled", () => {
  assert.match(app, /"Retry latest prompt", "\/retry"/);
  assert.match(app, /"Fork current session", "\/fork"/);
  assert.match(app, /"Copy last reply", "\/copy"/);
  assert.match(app, /"Token usage & cost", "\/usage show"/);
  assert.match(app, /scene === "slash-actions"/);
  assert.match(app, /runBuiltinSlash\("\/rename Parser test fix \(renamed\)"\)/);
  assert.match(app, /runBuiltinSlash\("\/theme light"\)/);
  const shots = read("scripts/screenshots.mjs");
  assert.match(shots, /"slash-actions"/);
});
