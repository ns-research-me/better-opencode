/* Round 421 first-run readiness audit: wizard
 * provider preselect, empty state, no-key error,
 * update-check honesty. Static contracts over the
 * real sources; DEMO behaviour is exercised by
 * scripts/check-ui.mjs. Run:
 * node --test "tests/ui/*.test.mjs" */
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

test("wizard: 4 steps provider->key->folder->permissions", () => {
  for (const step of [0, 1, 2, 3]) {
    assert.match(html, new RegExp(`data-ob-step="${step}"`));
  }
  assert.match(html, /Model \+ API key/);
  assert.match(html, /Project folder \+ tools/);
  assert.match(html, /Plan, Build, permissions/);
  /* Empty key refuses in place; saved key leaves the DOM. */
  assert.match(app, /obKeyEmpty/);
  assert.match(app, /input\.value = ""; \/\/ never keep the key/);
});

test("wizard provider preselects the selected model's provider", () => {
  /* Regression: select defaulted to OpenCode Zen while the
   * default model is Inferway, so an untouched select saved
   * the key under the wrong provider. */
  const open = app.slice(app.indexOf("function openOnboarding"),
    app.indexOf("function renderOnboardingStep"));
  assert.match(open, /selectedPresetId\(\)/);
  assert.match(open, /providerSelect\.value = currentPreset/);
});

test("empty state and no-key error point at the fix", () => {
  assert.match(app, /function renderEmptyState/);
  assert.match(app, /Ask the agent to work on your code/);
  assert.match(shell, /No API key for \{\}\. Add one in Settings, re-run \/setup/);
});

test("update check never claims up to date without an endpoint", () => {
  assert.match(app, /no update endpoint is configured, so nothing was checked/);
  assert.doesNotMatch(app, /you are up to date|You're up to date/);
});
