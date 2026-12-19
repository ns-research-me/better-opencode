/* Round 160 interface language status by typing: bare
 * /language reported the language (round 109) but there
 * was no status verb, an unknown word was echoed back
 * in the refusal, and mid-turn /language refused to
 * queue — exactly when checking or flipping the chrome
 * beside a long turn matters. Now /language
 * [status|en|ar] (alias /lang): status/report reports
 * the choice already here (chrome only; replies, tool
 * output, titles and queued prompts are content and
 * are never translated; English/Arabic are the only
 * two), reading no config, contacting no provider and
 * changing nothing; every verb acts immediately
 * mid-turn (running turn and its reply language
 * untouched). Parser, status text and runner exercised
 * for real; wiring is static contract; the DEMO scene
 * exercises the real handler in check-ui.mjs. UI-only:
 * no core/CLI/shell change (shell still uncompiled on
 * this VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("const LANGUAGE_ALIASES"),
  app.indexOf("/* Round 110: /settings"));

function harness(opts = {}) {
  const state = {
    locale: opts.locale ?? "en",
    turnInFlight: !!opts.turnRunning,
    sending: !!opts.turnRunning,
    promptQueue: opts.queue || [],
  };
  const toasts = [];
  const announced = [];
  const make = new Function("state", "toast", "announce",
    "DEMO", "applyLocale",
    helperSrc +
    "\nreturn { parseLanguageSlash, languageStatusText," +
    " runLanguageSlash };");
  const api = make(state,
    (msg) => toasts.push(msg),
    (msg) => announced.push(msg), !!opts.demo,
    (locale) => {
      state.locale = locale;
      toasts.push("Language: " +
        (locale === "ar" ? "Arabic" : "English"));
    });
  return { ...api, state, toasts, announced };
}

test("status/report are verbs; bare and locales unchanged", () => {
  const h = harness();
  for (const arg of ["status", "STATUS", " report "]) {
    assert.deepEqual(h.parseLanguageSlash(arg),
      { status: true }, arg);
  }
  assert.deepEqual(h.parseLanguageSlash(""), { report: true });
  assert.deepEqual(h.parseLanguageSlash("english"),
    { locale: "en" });
  assert.deepEqual(h.parseLanguageSlash("العربية"),
    { locale: "ar" });
  /* Only the exact single words are verbs. */
  const err = h.parseLanguageSlash("status please").error;
  assert.match(err, /not an interface language/);
  assert.ok(!err.includes("status please"),
    "argument must not be echoed");
});

test("unknown words refuse unrepeated; rtl/ltr stay honest", () => {
  const h = harness();
  for (const arg of ["sk-fakefakefake", "fr", "en ar"]) {
    const err = h.parseLanguageSlash(arg).error;
    assert.match(err, /not repeated here/, arg);
    assert.ok(!err.includes(arg), arg + " echoed");
    assert.match(err, /only/);
    assert.match(err, /no other language is promised/);
    assert.match(err, /Nothing was changed/);
  }
  for (const arg of ["rtl", "ltr"]) {
    const err = h.parseLanguageSlash(arg).error;
    assert.match(err, /is a direction, not a language/);
    assert.match(err, /Nothing was changed/);
  }
});

test("status text: English, chrome only, only two", () => {
  const h = harness();
  const text = h.languageStatusText({
    locale: "en", turnRunning: true, queued: 2, demo: true,
  });
  assert.match(text, /Interface language: English \(left-to-right\)/);
  assert.match(text, /chrome only/);
  assert.match(text, /replies, tool output, session titles/);
  assert.match(text, /code, diffs and the terminal stay/);
  assert.match(text, /the only two/);
  assert.match(text, /no other language is promised/);
  assert.match(text, /does not change the running turn/);
  assert.match(text, /2 queued prompts are not translated/);
  assert.match(text, /exactly as typed/);
  assert.match(text, /reads no config file/);
  assert.match(text, /contacts no provider/);
  assert.match(text, /translates no transcript and changes nothing/);
  assert.match(text, /nothing persists beyond this page/);
});

test("status text: Arabic reports RTL, never toggles", () => {
  const h = harness({ locale: "ar" });
  const text = h.languageStatusText({ locale: "ar" });
  assert.match(text, /العربية \(Arabic, right-to-left\)/);
  assert.match(text, /\/language en\|ar switches \(alias \/lang\)/);
  assert.match(text, /Switching retranslates the chrome in place/);
  assert.ok(!text.includes("queued prompt"));
});

test("runner: status reports, switch applies, already says so", () => {
  const h = harness();
  assert.equal(h.runLanguageSlash("status"), true);
  assert.match(h.toasts.at(-1), /Interface language: English/);
  assert.equal(h.announced.at(-1), h.toasts.at(-1));
  assert.equal(h.state.locale, "en");
  assert.equal(h.runLanguageSlash("en"), true);
  assert.match(h.toasts.at(-1), /already English/);
  assert.match(h.toasts.at(-1), /\/language ar switches/);
  assert.equal(h.runLanguageSlash("العربية"), true);
  assert.equal(h.state.locale, "ar");
  assert.equal(h.runLanguageSlash(""), true);
  assert.match(h.toasts.at(-1), /Arabic, right-to-left/);
  /* Unknown refuses unrepeated, changes nothing. */
  assert.equal(h.runLanguageSlash("sk-fakefakefake"), false);
  assert.ok(!h.toasts.at(-1).includes("sk-fakefakefake"));
  assert.equal(h.state.locale, "ar");
});

test("runner: mid-turn state reaches the report", () => {
  const h = harness({ turnRunning: true, queue: [{}] });
  assert.equal(h.runLanguageSlash("status"), true);
  assert.match(h.toasts.at(-1), /A turn is running/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is not translated/);
  assert.equal(h.state.locale, "en");
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app, /Round 160: \/language \(alias \/lang\) status/);
  assert.match(app, /const languageMatch =/);
  assert.match(app,
    /case "language": case "lang": \{[\s\S]*?runLanguageSlash\(rest\);/);
  assert.match(app,
    /add\("action", "Interface language status", "\/language status"/);
  assert.match(app, /language: "Interface language — status, en or ar/);
  assert.match(app, /lang: "Interface language — status, en or ar/);
  assert.match(html,
    /<kbd>\/language \[status\|en\|ar\]<\/kbd>/);
  assert.match(html, /queued prompts are not translated/);
  assert.match(html, /\/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "language-status"/);
  assert.match(app, /queueSubmit\("\/language status"\)/);
  assert.match(app, /queueSubmit\("\/lang en"\)/);
  assert.match(checks, /scene=language-status/);
  assert.match(shots, /"variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
