/* Round 352 todowrite/question shape (OpenCode parity
 * rows 26/30): question `custom` (default true;
 * false = listed labels only, enforced in the core
 * validator, hidden in the modal, re-prompted in the
 * CLI), strict todo_write/todo_read arguments
 * (unknown/conflicting refuse by name, values
 * un-echoed), and gate resources pinned to counts so
 * checklist contents/question text never match a
 * pattern rule. Core behaviour is Rust-tested; here
 * the collect step runs for real and the wiring is
 * pinned as contract (Tauri shell uncompiled on this
 * VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const cli = read("crates/cli/src/main.rs");
const coreQuestion = read("crates/core/src/question.rs");
const coreTodos = read("crates/core/src/todos.rs");
const coreAgent = read("crates/core/src/agent.rs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function collectQuestionAnswers"),
  app.indexOf("function showQuestion"));
const collect = new Function(helperSrc + "\nreturn collectQuestionAnswers;")();

test("collect: custom:false ignores custom text, labels only", () => {
  const questions = [
    { header: "Targets", question: "Which?", multiple: true, custom: false,
      options: [{ label: "Windows" }, { label: "Linux" }] },
    { header: "Shape", question: "Which?", multiple: false,
      options: [{ label: "Breaking" }, { label: "Compat" }] },
  ];
  assert.deepEqual(collect(questions, [
    { selected: ["Linux"], custom: "FreeBSD" },
    { selected: [], custom: "Deprecate first" },
  ]), [["Linux"], ["Deprecate first"]]);
  /* Custom text alone cannot answer a labels-only question. */
  assert.equal(collect(questions, [
    { selected: [], custom: "FreeBSD" },
    { selected: ["Compat"], custom: "" },
  ]), null);
});

test("modal: custom field hidden only for custom:false, DEMO stages it", () => {
  assert.match(app, /if \(q\.custom !== false\) \{/);
  assert.match(app, /custom answers off for this one/);
  assert.match(checks, /custom:false hides its custom field/);
});

test("core contract: custom parse/validate, strict todos, count resources", () => {
  assert.match(coreQuestion, /pub custom: bool/);
  assert.match(coreQuestion, /custom must be true or false/);
  assert.match(coreQuestion, /does not allow a custom answer/);
  assert.match(coreTodos, /unknown argument '\{key\}'/);
  assert.match(coreTodos, /content spellings disagree/);
  assert.match(coreTodos, /has an unknown status; use pending/);
  assert.doesNotMatch(coreTodos, /unknown status \{raw/);
  assert.match(coreTodos, /todo_read: unknown argument/);
  assert.match(coreAgent, /todo_write \(\{count\} item\(s\)\)/);
  assert.match(coreAgent, /question \(\{count\} question\(s\)\)/);
});

test("cli contract: custom:false re-prompts, never auto-answers", () => {
  assert.match(cli, /does not allow a custom answer; pick a listed number/);
  assert.match(cli, /if question\.custom \{/);
});
