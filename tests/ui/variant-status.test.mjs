/* Round 159 reasoning effort status by typing: bare
 * /variant reported the choice (round 108) but there
 * was no status verb, an unknown word was echoed back
 * in the refusal, and mid-turn /variant refused to
 * queue — exactly when lining up the next turn's
 * effort beside a long turn matters. Now /variant
 * [status|level|default] (alias /effort): status/report
 * reports the UI choice already here (Default cannot
 * name a config level the report does not read, and
 * never guesses one; Experiential Labs low/high/max
 * only, never mapped), fetching/reading/contacting/
 * changing nothing; status and a level act immediately
 * mid-turn (running turn keeps its effort, queued
 * prompts do not capture one). Parser, status text and
 * runner exercised for real; wiring is static contract;
 * the DEMO scene exercises the real handler in
 * check-ui.mjs. UI-only: no core/CLI/shell change
 * (shell still uncompiled on this VM — missing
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

const helperSrc = app.slice(app.indexOf("const REASONING_EFFORTS"),
  app.indexOf("/* Round 109: /language"));

function harness(opts = {}) {
  const state = {
    reasoningEffort: opts.effort ?? null,
    turnInFlight: !!opts.turnRunning,
    sending: !!opts.turnRunning,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const announced = [];
  const make = new Function("state", "toast", "announce",
    "DEMO", "selectedPresetId", "setReasoningEffort",
    helperSrc +
    "\nreturn { parseVariantSlash, variantStatusText," +
    " runVariantSlash };");
  const api = make(state,
    (msg) => toasts.push(msg),
    (msg) => announced.push(msg), false,
    () => opts.preset ?? null,
    (effort) => {
      state.reasoningEffort = effort || null;
      toasts.push("Reasoning effort: " +
        (effort || "Default") +
        " — applies to the next turn");
    });
  return { ...api, state, toasts, announced };
}

test("status/report are verbs; bare and levels unchanged", () => {
  const h = harness();
  for (const arg of ["status", "STATUS", " report "]) {
    assert.deepEqual(h.parseVariantSlash(arg, null),
      { status: true }, arg);
  }
  assert.deepEqual(h.parseVariantSlash("", null),
    { report: true });
  assert.deepEqual(h.parseVariantSlash("high", null),
    { effort: "high" });
  assert.deepEqual(h.parseVariantSlash("default", null),
    { effort: null });
  /* Only the exact single words are verbs. */
  const err = h.parseVariantSlash("status please", null).error;
  assert.match(err, /not a reasoning level/);
  assert.ok(!err.includes("status please"),
    "argument must not be echoed");
});

test("unknown words refuse unrepeated; off/none stay honest", () => {
  const h = harness();
  for (const arg of ["sk-fakefakefake", "turbo", "high please"]) {
    const err = h.parseVariantSlash(arg, null).error;
    assert.match(err, /not repeated here/, arg);
    assert.ok(!err.includes(arg), arg + " echoed");
    assert.match(err, /Nothing was changed/);
  }
  for (const arg of ["off", "none"]) {
    const err = h.parseVariantSlash(arg, null).error;
    assert.match(err, /does not suppress a configured level/);
    assert.match(err, /boc config unset reasoning_effort/);
  }
});

test("Experiential Labs: low/high/max only, never mapped", () => {
  const h = harness({ preset: "experiential-labs" });
  for (const level of ["low", "high", "max"]) {
    assert.deepEqual(
      h.parseVariantSlash(level, "experiential-labs"),
      { effort: level });
  }
  for (const level of ["minimal", "medium"]) {
    const err = h.parseVariantSlash(level,
      "experiential-labs").error;
    assert.match(err, /low\/high\/max only/);
    assert.match(err, /never mapped/);
  }
  assert.deepEqual(
    h.parseVariantSlash("status", "experiential-labs"),
    { status: true });
});

test("status text: Default names no config level", () => {
  const h = harness();
  const text = h.variantStatusText({
    effort: null, presetId: null, turnRunning: true,
    queued: 2, demo: true,
  });
  assert.match(text, /Reasoning effort: Default/);
  assert.match(text, /no UI choice is sent/);
  assert.match(text, /cannot name a configured level/);
  assert.match(text, /minimal\/low\/medium\/high\/max/);
  assert.match(text, /keeps the effort it started with/);
  assert.match(text, /2 queued prompts do not capture an effort/);
  assert.match(text, /reads no config file/);
  assert.match(text, /contacts no provider and changes nothing/);
  assert.match(text, /non-reasoning model may ignore or reject/);
  assert.match(text, /DEMO: simulated/);
});

test("status text: UI choice and Experiential levels", () => {
  const h = harness();
  const text = h.variantStatusText({
    effort: "high", presetId: "experiential-labs",
  });
  assert.match(text, /Reasoning effort: high \(UI choice/);
  assert.match(text, /overriding config reasoning_effort/);
  assert.match(text,
    /selected Experiential Labs model: low\/high\/max only/);
  assert.match(text, /never mapped to another level/);
  assert.match(text, /A change applies to the next turn/);
});

test("runner: status reports, level sets, already says so", () => {
  const h = harness({ effort: "medium" });
  assert.equal(h.runVariantSlash("status"), true);
  assert.match(h.toasts.at(-1), /Reasoning effort: medium/);
  assert.equal(h.announced.at(-1), h.toasts.at(-1));
  assert.equal(h.state.reasoningEffort, "medium");
  assert.equal(h.runVariantSlash("medium"), true);
  assert.match(h.toasts.at(-1), /already medium/);
  assert.equal(h.runVariantSlash("high"), true);
  assert.equal(h.state.reasoningEffort, "high");
  assert.equal(h.runVariantSlash("default"), true);
  assert.equal(h.state.reasoningEffort, null);
  assert.equal(h.runVariantSlash(""), true);
  assert.match(h.toasts.at(-1), /Reasoning effort: Default/);
  /* Unknown refuses unrepeated, changes nothing. */
  assert.equal(h.runVariantSlash("sk-fakefakefake"), false);
  assert.ok(!h.toasts.at(-1).includes("sk-fakefakefake"));
  assert.equal(h.state.reasoningEffort, null);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app, /Round 159: \/variant \(alias \/effort\) status/);
  assert.match(app, /const variantMatch =/);
  assert.match(app,
    /case "variant": case "effort": \{[\s\S]*?runVariantSlash\(rest\);/);
  assert.match(app,
    /add\("action", "Reasoning effort status", "\/variant status"/);
  assert.match(app,
    /variant: "Reasoning effort \\u2014 status, minimal/);
  assert.match(app,
    /effort: "Reasoning effort \\u2014 status, minimal/);
  assert.match(html,
    /<kbd>\/variant \[status\|level\|default\]<\/kbd>/);
  assert.match(html, /queued prompts do not capture an effort/);
  assert.match(html, /\/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "variant-status"/);
  assert.match(app, /queueSubmit\("\/variant status"\)/);
  assert.match(app, /queueSubmit\("\/effort high"\)/);
  assert.match(checks, /scene=variant-status/);
  assert.match(shots, /"model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
