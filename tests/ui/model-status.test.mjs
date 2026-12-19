/* Round 158 model status by typing: /model could switch
 * by typing (round 112) but not report — asking which
 * model is selected, whether it is a real listed model
 * or an add-a-key placeholder, and what limits are
 * actually known meant reading the footer picker by eye
 * (its context span rounds and drops the output limit),
 * and mid-turn /model refused to queue, exactly when
 * lining up the next turn's model beside a long turn
 * matters. Now /model [status|name|id] (alias /models):
 * status/report reports the picker selection already
 * loaded (provider, free/not-marked-free, known limits
 * only, listed vs placeholder counts, reasoning effort),
 * fetching/contacting/checking/changing nothing; status
 * and a named switch act immediately mid-turn (running
 * turn keeps its model, queued prompts do not capture
 * one), bare opens the picker so it waits. The shared
 * switch now also refuses placeholders, so the palette's
 * model entries cannot select a non-model. Parser,
 * status text and runner exercised for real; wiring is
 * static contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/shell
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
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function resolveModelSlash"),
  app.indexOf("/* Keep the picker honest"));

/* Mirrors DEMO_MODELS (which mirror core presets). */
const MODELS = [
  { id: "opencode-zen::", name: "OpenCode Zen — add API key to load models", provider: "OpenCode Zen", context: null, free: false },
  { id: "inferway::qwen/qwen4-35b-a3b-uncensored", name: "qwen/qwen4-35b-a3b-uncensored", provider: "Inferway", context: null, free: true },
  { id: "inferway::inferway/qwen3.8-27b-uncensored", name: "inferway/qwen3.8-27b-uncensored", provider: "Inferway", context: null, free: true },
  { id: "uncensoredlabs::qwen4-35b-a3b-abliterated:free", name: "qwen4-35b-a3b-abliterated:free", provider: "UncensoredLabs", context: null, free: true },
  { id: "experiential-labs::deepseek-v4.1-flash-1214-uncensored:free", name: "Experiential Labs DeepSeek V4.1 Flash 1214 Abliterated", provider: "Experiential Labs", context: 655360, max_output_tokens: 128000, free: true },
  { id: "openrouter::", name: "OpenRouter — add API key to load models", provider: "OpenRouter", context: null, free: false },
  { id: "custom::", name: "Custom — add API key to load models", provider: "Custom", context: null, free: false },
];

function harness(opts = {}) {
  const state = {
    models: MODELS.slice(),
    reasoningEffort: opts.effort ?? null,
    turnInFlight: !!opts.turnRunning,
    sending: !!opts.turnRunning,
    promptQueue: opts.queue || [],
  };
  const select = { value: opts.selected ??
    "inferway::qwen/qwen4-35b-a3b-uncensored",
    focus() {}, showPicker() {} };
  const toasts = [];
  const announced = [];
  const make = new Function("state", "$", "toast", "announce",
    "DEMO", "storageSet", "updateModelMeta",
    "reasoningEffortAllowed", "selectedModel",
    helperSrc +
    "\nreturn { resolveModelSlash, modelStatusText," +
    " runModelSlash, selectModel };");
  const selectedModel = () =>
    state.models.find((m) => m.id === select.value) || null;
  const api = make(state, () => select,
    (msg) => toasts.push(msg),
    (msg) => announced.push(msg), false,
    () => {}, () => {},
    (preset, effort) => !effort ||
      preset !== "experiential-labs" ||
      ["low", "high", "max"].includes(effort),
    selectedModel);
  return { ...api, state, select, toasts, announced };
}

test("status/report are verbs; bare and names unchanged", () => {
  const h = harness();
  for (const arg of ["status", "STATUS", " report "]) {
    assert.deepEqual(h.resolveModelSlash(arg, MODELS),
      { status: true }, arg);
  }
  assert.deepEqual(h.resolveModelSlash("", MODELS),
    { picker: true });
  assert.equal(h.resolveModelSlash("deepseek", MODELS)
    .model.provider, "Experiential Labs");
  /* Only the exact single words are verbs. */
  const err = h.resolveModelSlash("status please", MODELS).error;
  assert.match(err, /No listed model matches/);
  assert.ok(!err.includes("status please"),
    "argument must not be echoed");
  /* A model named status stays reachable by exact id. */
  const named = [{ id: "custom::status", name: "status",
    provider: "Custom", free: false }];
  assert.equal(h.resolveModelSlash("custom::status", named)
    .model.id, "custom::status");
});

test("status text: known limits exact, counts, scope", () => {
  const h = harness();
  const text = h.modelStatusText({
    model: MODELS[4], models: MODELS,
    reasoningEffort: null, turnRunning: true, queued: 2,
    demo: true,
  });
  assert.match(text,
    /Experiential Labs DeepSeek V4\.1 Flash 1214 Abliterated/);
  assert.match(text, /655,360 context, 128,000 max output/);
  assert.match(text, /, free\)/);
  assert.match(text, /4 listed models and 3 add-a-key/);
  assert.match(text, /placeholders \(not models\)/);
  assert.match(text, /Reasoning effort: Default/);
  assert.match(text, /low\/high\/max only, never mapped/);
  assert.match(text, /keeps the model it started with/);
  assert.match(text, /2 queued prompts do not capture a model/);
  assert.match(text, /fetches nothing, contacts no provider/);
  assert.match(text, /checks no key and changes nothing/);
  assert.match(text, /not proof the provider will accept/);
  assert.match(text, /DEMO: mock models, nothing persists/);
});

test("unknown limits/pricing never guessed", () => {
  const h = harness();
  const text = h.modelStatusText({
    model: { id: "custom::mystery", name: "mystery",
      provider: "Custom", context: null, free: false },
    models: MODELS, reasoningEffort: "medium",
  });
  assert.match(text, /not marked free/);
  assert.doesNotMatch(text, /\bpaid\b/);
  assert.match(text, /limits are not reported for it/);
  assert.match(text, /none are guessed/);
  assert.match(text, /Reasoning effort: medium \(UI choice\)/);
  /* One known limit names the other as not reported. */
  const half = h.modelStatusText({
    model: { id: "custom::half", name: "half",
      provider: "Custom", context: 128000, free: true },
    models: MODELS,
  });
  assert.match(half, /128,000 context; the other limit is/);
  assert.match(half, /not reported for it/);
});

test("none selected, none listed, placeholder selected", () => {
  const h = harness();
  assert.match(h.modelStatusText({ model: null, models: MODELS }),
    /none selected yet — 4 listed models/);
  assert.match(h.modelStatusText({ model: null, models: [] }),
    /no models listed yet in this run/);
  assert.match(h.modelStatusText({ model: null, models: [] }),
    /not proof none exist/);
  const ph = h.modelStatusText({ model: MODELS[5], models: MODELS });
  assert.match(ph, /add-a-key placeholder, not a model/);
  assert.match(ph, /\/connect/);
});

test("runner: status reports, switch switches, placeholder refuses", () => {
  const h = harness({ effort: "medium" });
  assert.equal(h.runModelSlash("status"), true);
  assert.match(h.toasts.at(-1), /Model: qwen\/qwen4/);
  assert.equal(h.announced.at(-1), h.toasts.at(-1));
  assert.equal(h.select.value,
    "inferway::qwen/qwen4-35b-a3b-uncensored");
  /* Named switch resets medium for Experiential Labs. */
  assert.equal(h.runModelSlash("deepseek"), true);
  assert.equal(h.select.value,
    "experiential-labs::deepseek-v4.1-flash-1214-uncensored:free");
  assert.match(h.toasts.at(-1), /reset to Default/);
  /* Palette path: selectModel itself refuses placeholders. */
  assert.equal(h.selectModel(MODELS[5]), false);
  assert.match(h.toasts.at(-1), /placeholder, not a model/);
  assert.equal(h.select.value,
    "experiential-labs::deepseek-v4.1-flash-1214-uncensored:free");
  /* Unknown refuses unrepeated, changes nothing. */
  assert.equal(h.runModelSlash("sk-fakefakefake"), false);
  assert.ok(!h.toasts.at(-1).includes("sk-fakefakefake"));
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app, /Round 158: \/model \(alias \/models\) status/);
  assert.match(app, /const modelMatch =/);
  assert.match(app, /Bare \/" \+ modelMatch\[1\] \+ " opens the model/);
  assert.match(app, /case "models": case "model": \{[\s\S]*?runModelSlash\(rest\);/);
  assert.match(app, /add\("action", "Model status", "\/model status"/);
  assert.match(app, /models: "Model \\u2014 status, or a name\/id to switch/);
  assert.match(app, /model: "Model \\u2014 status, or a name\/id to switch/);
  assert.match(html, /<kbd>\/model \[status\|name\|id\]<\/kbd>/);
  assert.match(html, /queued prompts do not capture a model/);
  assert.match(html, /\/model status\/switch and \/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "model-status"/);
  assert.match(app, /queueSubmit\("\/model status"\)/);
  assert.match(app, /queueSubmit\("\/models qwen3\.8"\)/);
  assert.match(app, /selectModel\(placeholderModel\) === false/);
  assert.match(checks, /scene=model-status/);
  assert.match(shots, /"usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
