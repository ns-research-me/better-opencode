/* Round 285 desktop stats slicing: `boc stats`
 * (round 284) sliced recorded usage by UTC day
 * window and project in the CLI, but the desktop
 * usage panel stayed all-time/session, so "what did
 * this week / this project cost, by model?" needed a
 * terminal. Now the panel loads the same slice from
 * get_usage_stats (core-validated request, shell DTO
 * with window metadata and project_scoped, never the
 * path back), with All time / Today (UTC) / 7 / 30
 * day controls and a This-project toggle (main repo,
 * worktree sessions included). An older shell reads
 * unavailable, never an empty slice; a slice never
 * loaded is never zero; /usage status reports a
 * loaded slice loaded-only. DEMO slices are mock,
 * labelled, persist nothing, and their rows sum to
 * their totals. Shell uncompiled on this VM
 * (webkit2gtk/gtk) — DEMO/UI-tested.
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
const core = read("crates/core/src/usage.rs");
const cli = read("crates/cli/src/main.rs");
const sessions = read("crates/core/src/sessions.rs");

const demoSrc = app.slice(app.indexOf("const DEMO_USAGE ="),
  app.indexOf("const DEMO_FILES ="));
const fmtSrc = app.slice(app.indexOf("function fmtTokens"),
  app.indexOf("async function refreshUsage"));
const labelSrc = app.slice(app.indexOf("function usageStatsLabel"),
  app.indexOf("async function refreshUsageStats"));
const helperSrc = app.slice(
  app.indexOf("/* Round 156: /usage [status"),
  app.indexOf("function sessionActionTitle"));
const make = new Function(
  demoSrc + fmtSrc + labelSrc + helperSrc +
  "\nreturn { demoUsageStats, usageStatsLabel, usageStatusText };");
const api = make();

test("DEMO slices nest and rows sum to totals", () => {
  const all = api.demoUsageStats(null, null);
  const d30 = api.demoUsageStats(30, null);
  const d7 = api.demoUsageStats(7, null);
  const today = api.demoUsageStats(1, null);
  assert.equal(all.all_time, true);
  assert.equal(all.totals.calls, 14);
  for (const [a, b] of [[today, d7], [d7, d30], [d30, all]]) {
    assert.ok(a.totals.calls <= b.totals.calls);
    assert.ok(a.totals.total_tokens <= b.totals.total_tokens);
  }
  for (const days of [null, 30, 7, 1]) {
    const plain = api.demoUsageStats(days, null);
    const project = api.demoUsageStats(days, "~/projects/parser");
    assert.equal(project.project_scoped, true);
    assert.ok(project.totals.calls <= plain.totals.calls);
    assert.ok(project.totals.total_tokens <= plain.totals.total_tokens);
    for (const slice of [plain, project]) {
      for (const rows of [slice.by_model, slice.by_kind]) {
        assert.equal(rows.reduce((n, r) => n + r.calls, 0),
          slice.totals.calls);
        assert.equal(rows.reduce((n, r) => n + r.total_tokens, 0),
          slice.totals.total_tokens);
        assert.equal(rows.reduce((n, r) => n + r.prompt_tokens, 0),
          slice.totals.prompt_tokens);
        assert.equal(rows.reduce((n, r) => n + r.completion_tokens, 0),
          slice.totals.completion_tokens);
      }
    }
  }
  /* --days 0 is today, like the CLI; an unstaged
   * window reads all-time labelled all time. */
  assert.equal(api.demoUsageStats(0, null).totals.calls,
    today.totals.calls);
  const unstaged = api.demoUsageStats(99, null);
  assert.equal(unstaged.days, null);
  assert.equal(unstaged.all_time, true);
});

test("slice labels name UTC and scope", () => {
  assert.equal(api.usageStatsLabel(null, false),
    "all time · all projects");
  assert.equal(api.usageStatsLabel(1, true),
    "today (UTC) · this project");
  assert.equal(api.usageStatsLabel(0, false),
    "today (UTC) · all projects");
  assert.equal(api.usageStatsLabel(7, true),
    "last 7 days (UTC) · this project");
});

test("status reports a loaded slice loaded-only", () => {
  const summary = {
    all: { calls: 14, prompt_tokens: 182400,
      completion_tokens: 39100, total_tokens: 221500,
      cost_usd: 0, unknown_cost_calls: 3 },
    session: null, by_model: [{}, {}], recent: [],
  };
  const stats = api.demoUsageStats(7, "~/projects/parser");
  const withSlice = api.usageStatusText({ open: false,
    summary, stats, demo: true });
  assert.match(withSlice,
    /Loaded stats slice \(last 7 days \(UTC\) · this project\): 7 calls, 104,500 tokens/);
  const without = api.usageStatusText({ open: false,
    summary, demo: false });
  assert.ok(!without.includes("Loaded stats slice"),
    "no loaded slice, no slice claim");
});

test("panel, shell and core wiring", () => {
  /* Core validation + report DTO. */
  assert.match(core, /pub fn validate_usage_stats_request/);
  assert.match(core, /pub struct UsageStatsReport/);
  assert.match(core, /project_scoped/);
  /* Shell command registered, core-validated. */
  assert.match(shell, /fn get_usage_stats\(/);
  assert.match(shell, /validate_usage_stats_request\(days, year, project\.as_deref\(\)\)/);
  assert.match(shell, /get_usage_summary,\s*\n\s*get_usage_stats,/);
  /* UI controls + honest states. */
  for (const text of ["Stats slice", "All time", "Today (UTC)",
      "7 days", "30 days", "This project only",
      "usage-stats-unavailable", "usage-stats-loading",
      "usage-stats-empty", "not loaded yet is not zero usage",
      "unavailable, not an empty slice",
      "was not widened to all projects",
      "By model (all sessions, all time)"]) {
    assert.ok(app.includes(text), "app.js missing: " + text);
  }
  assert.match(app, /invoke\("get_usage_stats"/);
  assert.match(app, /case "get_usage_stats":/);
  assert.match(app, /usageStats: null, usageStatsDays: null/);
  assert.match(html, /Stats slice/);
  assert.match(html, /boc stats/);
});

test("DEMO tool rows nest and ok + errors = calls", () => {
  /* Round 286: per-tool outcomes in the slice. */
  const byTool = (slice) => new Map(
    slice.by_tool.map((r) => [r.tool, r]));
  for (const days of [null, 30, 7, 1]) {
    const plain = api.demoUsageStats(days, null);
    const project = api.demoUsageStats(days, "~/projects/parser");
    for (const slice of [plain, project]) {
      assert.ok(Array.isArray(slice.by_tool) && slice.by_tool.length);
      for (const row of slice.by_tool) {
        assert.equal(row.ok + row.errors, row.calls, row.tool);
        assert.match(row.tool, /^[A-Za-z0-9_-]{1,128}$/);
      }
      const calls = slice.by_tool.map((r) => r.calls);
      assert.deepEqual(calls, [...calls].sort((a, b) => b - a),
        "rows sorted by calls descending");
    }
    const plainTools = byTool(plain);
    for (const row of project.by_tool) {
      assert.ok(row.calls <= plainTools.get(row.tool).calls,
        "project subset of all projects: " + row.tool);
    }
  }
  const windows = [1, 7, 30, null].map((d) => byTool(api.demoUsageStats(d, null)));
  for (let i = 0; i + 1 < windows.length; i++) {
    for (const [tool, row] of windows[i]) {
      assert.ok(row.calls <= windows[i + 1].get(tool).calls,
        "windows nest: " + tool);
    }
  }
});

test("status counts loaded tool outcomes, loaded-only", () => {
  const summary = {
    all: { calls: 14, prompt_tokens: 182400,
      completion_tokens: 39100, total_tokens: 221500,
      cost_usd: 0, unknown_cost_calls: 3 },
    session: null, by_model: [{}, {}], recent: [],
  };
  const stats = api.demoUsageStats(7, "~/projects/parser");
  const total = stats.by_tool.reduce((n, r) => n + r.calls, 0);
  const text = api.usageStatusText({ open: false,
    summary, stats, demo: true });
  assert.ok(text.includes(total + " recorded tool call(s) across " +
    stats.by_tool.length + " tool(s)"), text);
  /* A slice from an older shell (no by_tool) makes
   * no tool claim at all. */
  const legacy = { ...stats };
  delete legacy.by_tool;
  const legacyText = api.usageStatusText({ open: false,
    summary, stats: legacy, demo: false });
  assert.ok(!legacyText.includes("recorded tool call"), legacyText);
});

test("tool outcome recording wiring is name + ok/error only", () => {
  /* Core: sentinel for unusable names, aggregation,
   * store table with cascade + attribution. */
  assert.match(core, /pub fn recorded_tool_name/);
  assert.match(core, /UNUSABLE_TOOL_NAME/);
  assert.match(core, /pub fn summarize_tool_stats/);
  assert.match(sessions, /CREATE TABLE IF NOT EXISTS tool_events/);
  assert.match(sessions, /ON DELETE CASCADE/);
  assert.match(sessions, /pub fn record_tool_outcome/);
  /* CLI: --tools table/JSON + outcome collection. */
  assert.match(cli, /"--tools" =>/);
  assert.match(cli, /TOOLS \(errors include denied\/refused calls\)/);
  assert.match(cli, /"tools_total": tools_total/);
  assert.match(cli, /record_tool_outcome\(/);
  /* Shell records primary + child outcomes. */
  assert.match(shell, /fn record_tool_outcome\(/);
  assert.match(shell, /tool_outcome_events/);
  /* UI: honest unavailable/empty states, name
   * whitelist before display. */
  for (const text of ["Tools in this slice",
      "usage-stats-tools-unavailable",
      "usage-stats-tools-empty",
      "unavailable, not zero tool calls",
      "earlier calls were not counted",
      "errors include denied/refused calls",
      "(unusable tool name)"]) {
    assert.ok(app.includes(text), "app.js missing: " + text);
  }
});
