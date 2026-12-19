/* Round 112 model by typing: switching model meant the
 * footer picker or palette search, and /model deepseek was
 * refused as a no-argument built-in (round 104). Now
 * /model [name|id] (and /models [name|id]) resolve against
 * the models already listed — exact id, exact model part,
 * exact display name, then a unique all-tokens match —
 * while ambiguous, unknown and add-a-key-placeholder
 * arguments refuse unrepeated and change nothing. Bare
 * still opens the picker. Switching contacts nothing and
 * checks no key; the Experiential Labs variant reset is
 * folded into the switch toast. Resolver exercised for
 * real by extracting it; wiring is static contract; the
 * DEMO scene exercises the real handler in check-ui.mjs.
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

const helperSrc = app.slice(app.indexOf("function resolveModelSlash"),
  app.indexOf("/* The one model switch"));
const resolve = new Function(helperSrc + "\nreturn resolveModelSlash;")();

/* Mirrors DEMO_MODELS (which mirror core presets). */
const MODELS = [
  { id: "opencode-zen::", name: "OpenCode Zen — add API key to load models", provider: "OpenCode Zen", free: false },
  { id: "inferway::qwen/qwen4-35b-a3b-uncensored", name: "qwen/qwen4-35b-a3b-uncensored", provider: "Inferway", free: true },
  { id: "inferway::inferway/qwen3.8-27b-uncensored", name: "inferway/qwen3.8-27b-uncensored", provider: "Inferway", free: true },
  { id: "uncensoredlabs::qwen4-35b-a3b-abliterated:free", name: "qwen4-35b-a3b-abliterated:free", provider: "UncensoredLabs", free: true },
  { id: "experiential-labs::deepseek-v4.1-flash-1214-uncensored:free", name: "Experiential Labs DeepSeek V4.1 Flash 1214 Abliterated", provider: "Experiential Labs", free: true },
  { id: "openrouter::", name: "OpenRouter — add API key to load models", provider: "OpenRouter", free: false },
];

test("no argument opens the picker, as before", () => {
  assert.deepEqual(resolve("", MODELS), { picker: true });
  assert.deepEqual(resolve("   ", MODELS), { picker: true });
  assert.deepEqual(resolve(null, MODELS), { picker: true });
});

test("exact id, exact model part and exact display name win", () => {
  const byId = resolve(
    "experiential-labs::deepseek-v4.1-flash-1214-uncensored:free", MODELS);
  assert.equal(byId.model.provider, "Experiential Labs");
  const byPart = resolve("qwen/qwen4-35b-a3b-uncensored", MODELS);
  assert.equal(byPart.model.id,
    "inferway::qwen/qwen4-35b-a3b-uncensored");
  const byName = resolve(
    "Experiential Labs DeepSeek V4.1 Flash 1214 Abliterated", MODELS);
  assert.equal(byName.model.provider, "Experiential Labs");
  /* Exact beats the ambiguous substring tier. */
  const exactQwen = resolve("qwen4-35b-a3b-abliterated:free", MODELS);
  assert.equal(exactQwen.model.provider, "UncensoredLabs");
});

test("a unique all-tokens match resolves, separators forgiven", () => {
  assert.equal(resolve("deepseek", MODELS).model.provider,
    "Experiential Labs");
  assert.equal(resolve("experiential deepseek v4.1", MODELS)
    .model.provider, "Experiential Labs");
  assert.equal(resolve("qwen3.8", MODELS).model.id,
    "inferway::inferway/qwen3.8-27b-uncensored");
});

test("ambiguous refuses, listing matches, argument unrepeated", () => {
  const err = resolve("qwen", MODELS).error;
  assert.match(err, /matches 3 listed models/);
  assert.match(err, /Inferway — qwen\/qwen4/);
  assert.match(err, /exact preset::model id/);
  assert.match(err, /Nothing was changed/);
  assert.ok(!err.includes("“qwen”"), "argument must not be echoed");
});

test("unknown refuses unrepeated; listed-only scope stated", () => {
  const err = resolve("sk-secret-looking-thing", MODELS).error;
  assert.match(err, /No listed model matches/);
  assert.match(err, /fetches nothing and adds no provider/);
  assert.match(err, /Bare \/models opens the picker/);
  assert.match(err, /\/connect opens a provider's key field/);
  assert.ok(!err.includes("sk-secret"), "argument must not be echoed");
  /* No models listed at all is the same honest refusal. */
  assert.match(resolve("deepseek", []).error, /No listed model/);
});

test("add-a-key placeholders are not models", () => {
  for (const arg of ["openrouter", "opencode-zen::", "zen"]) {
    const err = resolve(arg, MODELS).error;
    if (arg === "zen") {
      /* "zen" token-matches only the Zen placeholder. */
      assert.match(err, /placeholder, not a model/);
    } else {
      assert.match(err, /placeholder, not a model/, arg);
    }
    assert.match(err, /Add its API key \(\/connect\)/);
    assert.match(err, /Nothing was changed/);
  }
});

test("one shared switch; variant reset folded into its toast", () => {
  assert.match(app, /function selectModel\(model\)/);
  assert.match(app, /case "models": case "model": \{/);
  assert.match(app, /resolveModelSlash\(rest, state\.models\)/);
  assert.match(app, /selectModel\(parsed\.model\)/);
  /* Palette model entries use the same switch. */
  assert.match(app, /\(\) => selectModel\(model\)/);
  assert.match(app, /"Switch model by name/);
  /* Already-on, next-turn and no-key-check honesty. */
  assert.match(app, /Already on /);
  assert.match(app, /applies to the next turn\. Switching contacts/);
  assert.match(app, /checks no key; a missing key surfaces on/);
  /* Experiential guard: reset announced, never mapped. */
  assert.match(app, /Reasoning effort reset to Default/);
  assert.match(app, /low\/high\/max only, so " \+ resetEffort/);
  /* /model left the round-104 no-argument guard. */
  /* Round 121: the round-104 guard is gone entirely (/undo /redo were last). */
  assert.doesNotMatch(app, /const NO_ARG_SLASH/);
});

test("Settings documents it; DEMO scene runs the real handler", () => {
  assert.match(html, /<kbd>\/model \[status\|name\|id\]<\/kbd>/);
  assert.match(html, /already listed/);
  assert.match(html, /checks no key/);
  assert.doesNotMatch(html,
    /take no argument \(<kbd>\/new<\/kbd> <kbd>\/models<\/kbd>/);
  assert.match(app, /models: "Model/);
  assert.match(app, /scene === "model-slash"/);
  assert.match(app, /runBuiltinSlash\("\/model qwen"\)/);
  assert.match(app, /runBuiltinSlash\("\/model openrouter"\)/);
  assert.match(app, /runBuiltinSlash\("\/model deepseek"\)/);
  assert.match(shots, /"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
