/* Round 141 branch from an earlier prompt: the app could
 * only fork the whole transcript — the shell's fork_session
 * already accepted keepMessages and the CLI branches by
 * message count, but going back to before a wrong turn in
 * the app meant the terminal. Now /fork prompt <n> [title]
 * branches from that prompt's exchange (the /jump prompt
 * numbering), and core refuses a branch point stranding a
 * tool call for every caller. Parser and prompt->keep
 * mapping exercised for real; wiring is static contract;
 * the DEMO scene exercises the real handlers in
 * check-ui.mjs. Shell still uncompiled on this VM
 * (missing webkit2gtk/gtk); its fork_session already took
 * keep_messages, so no shell change was needed.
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
const sessionsRs = read("crates/core/src/sessions.rs");

const helperSrc = app.slice(app.indexOf("function parseForkSlash"),
  app.indexOf("async function runForkSlash"));
const make = new Function("compactionSummaryBody", helperSrc +
  "\nreturn { parseForkSlash, forkPromptKeep };");
/* Mirrors the shipped detector's contract: a user message
 * carrying the compaction header is a summary, not a prompt. */
const n = make((m) => m && m.role === "user" &&
  String(m.content || "").startsWith("[Context summary")
  ? "summary" : null);

test("bare and titled /fork stay a full fork", () => {
  assert.deepEqual(n.parseForkSlash(""),
    { action: "full", title: null });
  assert.deepEqual(n.parseForkSlash("   "),
    { action: "full", title: null });
  assert.deepEqual(n.parseForkSlash("Try the other fix"),
    { action: "full", title: "Try the other fix" });
  assert.deepEqual(n.parseForkSlash("prompt2 ideas"),
    { action: "full", title: "prompt2 ideas" });
});

test("prompt <n> branches, optional title follows", () => {
  assert.deepEqual(n.parseForkSlash("prompt 1"),
    { action: "prompt", prompt: 1, title: null });
  assert.deepEqual(n.parseForkSlash("PROMPT 12 Other fix"),
    { action: "prompt", prompt: 12, title: "Other fix" });
  assert.deepEqual(n.parseForkSlash(" prompt 2  spaced  title "),
    { action: "prompt", prompt: 2, title: "spaced  title" });
});

test("-- takes a title starting with prompt", () => {
  assert.deepEqual(n.parseForkSlash("-- prompt 2 ideas"),
    { action: "full", title: "prompt 2 ideas" });
  assert.ok(n.parseForkSlash("--").error);
});

test("malformed prompt words refuse, unrepeated", () => {
  for (const arg of ["prompt", "prompt frobnicate-secret",
                     "prompt 0", "prompt -1", "prompt two",
                     "prompt 2.5"]) {
    const err = n.parseForkSlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Usage: \/fork \[title\] or \/fork prompt/);
    assert.match(err, /Nothing was forked/);
    assert.ok(!err.includes("secret"), "word must not be echoed");
  }
});

test("overlong titles refuse, never truncated", () => {
  const long = "x".repeat(201);
  for (const arg of [long, "prompt 1 " + long, "-- " + long]) {
    const err = n.parseForkSlash(arg).error;
    assert.match(err, /title is too long \(200/);
    assert.match(err, /nothing was forked/);
    assert.ok(!err.includes("xxxx"), "title must not be echoed");
  }
  assert.equal(n.parseForkSlash("x".repeat(200)).title.length, 200);
});

test("keep counts through that prompt's exchange", () => {
  const messages = [
    { role: "system", content: "sys" },
    { role: "user", content: "one" },
    { role: "assistant", content: "", tool_calls: [{ id: "c1" }] },
    { role: "tool", tool_call_id: "c1", content: "ok" },
    { role: "assistant", content: "done" },
    { role: "user", content: "two" },
    { role: "assistant", content: "reply" },
  ];
  assert.deepEqual(n.forkPromptKeep(messages, 1),
    { keep: 5, total: 7, prompts: 2 });
  /* Last prompt is the full history. */
  assert.deepEqual(n.forkPromptKeep(messages, 2),
    { keep: 7, total: 7, prompts: 2 });
});

test("compaction summaries are not prompts; past-end refuses", () => {
  const messages = [
    { role: "user", content: "[Context summary — compacted]" },
    { role: "assistant", content: "kept" },
    { role: "user", content: "real prompt" },
    { role: "assistant", content: "reply" },
  ];
  assert.deepEqual(n.forkPromptKeep(messages, 1),
    { keep: 4, total: 4, prompts: 1 });
  const err = n.forkPromptKeep(messages, 9).error;
  assert.match(err, /No prompt number 9/);
  assert.match(err, /has 1 prompt \(first is 1/);
  assert.match(err, /Nothing was forked/);
  assert.match(n.forkPromptKeep([], 1).error, /has 0 prompts/);
});

test("core guard, shared handler, palette, Settings, DEMO", () => {
  /* The branch-point guard lives in core fork, so CLI
   * --upto and the shell share it; DEMO mirrors it. */
  assert.match(sessionsRs,
    /fn fork_refuses_a_branch_point_that_strands_a_tool_call/);
  assert.match(sessionsRs, /carries a \\\n\s+tool call whose result/);
  assert.match(app, /mirror core's branch-point guard/);
  /* Slash + palette share runForkSlash; keepMessages only
   * when truncated, so prompt <last> copies the task list. */
  assert.match(app, /case "fork": \{/);
  assert.match(app, /runForkSlash\(rest\)/);
  assert.match(app, /branch\.keep < branch\.total/);
  assert.match(app, /args\.keepMessages = branch\.keep/);
  assert.match(app, /"Fork from prompt\\u2026", "\/fork prompt <n>"/);
  assert.match(app,
    /fork: "Fork this session — optional title, or prompt <n>/);
  assert.match(html,
    /<kbd>\/fork prompt &lt;n&gt; \[title\]<\/kbd>/);
  assert.match(html, /later messages stay only in the original/);
  assert.match(html, /stranding a tool call/);
  assert.match(app, /scene === "fork-prompt"/);
  assert.match(shots, /"pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
