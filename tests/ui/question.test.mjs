/* Round 218 question tool (OpenCode parity row 30): the
 * model pauses mid-turn and asks structured questions —
 * header, options, optional multiple, custom answer always
 * available; dismissing cancels, nothing answers on the
 * user's behalf. Core parsing/validation is Rust-tested;
 * here the collect step runs for real and the UI/shell/CLI
 * wiring is pinned as contract (the Tauri shell cannot
 * compile on this VM — missing webkit2gtk/gtk).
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
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/question.rs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function collectQuestionAnswers"),
  app.indexOf("function showQuestion"));
const collect = new Function(helperSrc + "\nreturn collectQuestionAnswers;")();

const questions = [
  { header: "API shape", question: "Breaking or compat?", multiple: false,
    options: [{ label: "Breaking" }, { label: "Compat" }] },
  { header: "Targets", question: "Which platforms?", multiple: true,
    options: [{ label: "Windows" }, { label: "Linux" }] },
];

test("collect: picks, custom, multiple, incomplete", () => {
  assert.deepEqual(collect(questions, [
    { selected: ["Compat"], custom: "" },
    { selected: ["Windows", "Linux"], custom: "" },
  ]), [["Compat"], ["Windows", "Linux"]]);
  /* Custom replaces the pick on single-choice, joins on multiple. */
  assert.deepEqual(collect(questions, [
    { selected: ["Breaking"], custom: "Deprecate first" },
    { selected: ["Linux"], custom: "FreeBSD" },
  ]), [["Deprecate first"], ["Linux", "FreeBSD"]]);
  /* Unanswered question = incomplete, never a guess. */
  assert.equal(collect(questions, [
    { selected: [], custom: "  " },
    { selected: ["Linux"], custom: "" },
  ]), null);
  assert.equal(collect(questions, []), null);
});

test("modal + wiring: dismiss cancels, submit answers, DEMO labelled", () => {
  assert.match(html, /id="question-modal"/);
  assert.match(html, /id="question-submit"/);
  assert.match(html, /id="question-dismiss"/);
  assert.match(app, /case "question_request":/);
  assert.match(app, /invoke\("respond_question"/);
  assert.match(app, /case "respond_question":/);
  assert.match(app, /DEMO: question /);
  assert.match(app, /scene === "question"/);
  /* Esc and backdrop dismiss = cancel (answers: null). */
  assert.match(app, /top === "question-modal" && state\.pendingQuestion/);
  assert.match(app, /backdrop\.id === "question-modal"\) answerQuestion\(null\)/);
  /* Model text renders as text, never HTML. */
  assert.match(app, /text\.textContent = q\.question/);
  assert.match(app, /name\.textContent = option\.label/);
  /* Mid-turn safety: queue/composer treat it like a permission pause. */
  assert.match(app, /!state\.pendingPermission && !state\.pendingQuestion/);
  assert.match(checks, /scene=question/);
});

test("shell contract: pending map, validation, stop clears", () => {
  assert.match(shell, /fn respond_question\(/);
  assert.match(shell, /respond_question,/);
  assert.match(shell, /validate_answers\(&entry\.questions, answers\)/);
  assert.match(shell, /"type": "question_request"/);
  assert.match(shell, /QuestionTool::new\(/);
  assert.match(shell, /lock\(&state\.pending_questions\)\.clear\(\)/);
});

test("cli contract: terminal-or-TUI-bridge only, --yes never answers", () => {
  assert.match(cli, /fn stdin_is_terminal\(\)/);
  /* Round 372: `boc tui` turns run as `boc chat --json` children
   * with BOC_TUI_BRIDGE=1; a human answers in the TUI overlay,
   * so the tool registers there too — still never unattended. */
  assert.match(cli, /fn question_available\(\) -> bool \{\n\s+stdin_is_terminal\(\) \|\| tui_bridge\(\)/);
  assert.match(cli, /if question_available\(\) \{\n\s+let json_sink = json_sink\.clone\(\);\n\s+registry\.register\(Box::new\(QuestionTool::new\(/);
  assert.match(cli, /"question_tool_available": question_available\(\)/);
  assert.match(cli, /stdin is not a terminal, so nobody could answer/);
  /* Children never get it. */
  assert.match(cli, /name\.as_str\(\) != "question"/);
});

test("core contract: strict parse, dismissal is not an answer", () => {
  assert.match(core, /pub fn parse_questions\(/);
  assert.match(core, /pub fn validate_answers\(/);
  assert.match(core, /question dismissed by the user \(cancelled\); no answer was given/);
  assert.match(core, /fn read_only\(&self\) -> bool \{\n\s+\/\/ Asking mutates nothing; plan mode may ask too\.\n\s+true/);
});
