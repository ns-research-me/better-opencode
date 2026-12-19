/* Round 288: stats --year / This year preset.
 * OpenCode's `stats --year <YYYY>` slices one
 * calendar year (mutually exclusive with --days /
 * --all); here the year is the whole UTC calendar
 * year, stated on every surface (no timezone
 * database, same as --days). CLI parses strictly
 * (four digits, 1970-9999, conflicts refused by
 * name), JSON carries window.year + end_date, the
 * desktop panel gains a This year (UTC) preset
 * through get_usage_stats' year argument, and an
 * older shell that ignores the argument (report
 * with no year field) reads unavailable, never as
 * the year asked for. DEMO year slices are mock,
 * labelled, persist nothing, nest between the
 * 30-day and all-time slices, and their rows sum
 * to their totals. Shell uncompiled on this VM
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
const shell = read("src-tauri/src/main.rs");
const core = read("crates/core/src/usage.rs");
const time = read("crates/core/src/time.rs");
const cli = read("crates/cli/src/main.rs");
const completions = read("crates/core/src/completions.rs");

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

test("DEMO year slices nest and rows sum to totals", () => {
  const all = api.demoUsageStats(null, null);
  const year = api.demoUsageStats(null, null, 2026);
  const yearProject = api.demoUsageStats(null, "~/projects/parser", 2026);
  const d30 = api.demoUsageStats(30, null);
  assert.equal(year.year, 2026);
  assert.equal(year.days, null);
  assert.equal(year.all_time, false);
  assert.equal(all.year, null);
  assert.ok(d30.totals.calls <= year.totals.calls);
  assert.ok(year.totals.calls <= all.totals.calls);
  assert.ok(d30.totals.total_tokens <= year.totals.total_tokens);
  assert.ok(year.totals.total_tokens <= all.totals.total_tokens);
  assert.ok(yearProject.totals.calls <= year.totals.calls);
  assert.equal(yearProject.project_scoped, true);
  for (const slice of [year, yearProject]) {
    for (const rows of [slice.by_model, slice.by_kind]) {
      assert.equal(rows.reduce((n, r) => n + r.calls, 0),
        slice.totals.calls);
      assert.equal(rows.reduce((n, r) => n + r.total_tokens, 0),
        slice.totals.total_tokens);
      assert.equal(rows.reduce((n, r) => n + r.prompt_tokens, 0),
        slice.totals.prompt_tokens);
      assert.equal(rows.reduce((n, r) => n + r.completion_tokens, 0),
        slice.totals.completion_tokens);
      assert.equal(rows.reduce((n, r) => n + r.unknown_cost_calls, 0),
        slice.totals.unknown_cost_calls);
    }
    /* Split stays inside prompt/completion and the
     * share denominator covers reporting calls. */
    assert.ok(slice.totals.cached_tokens <=
      slice.totals.cache_read_reported_prompt_tokens);
    assert.ok(slice.totals.cache_read_reported_prompt_tokens <=
      slice.totals.prompt_tokens);
    assert.ok(slice.totals.reasoning_tokens <=
      slice.totals.completion_tokens);
    for (const row of slice.by_tool) {
      assert.equal(row.ok + row.errors, row.calls, row.tool);
    }
  }
  const yearTools = new Map(year.by_tool.map((r) => [r.tool, r]));
  for (const row of yearProject.by_tool) {
    assert.ok(row.calls <= yearTools.get(row.tool).calls,
      "project subset: " + row.tool);
  }
});

test("year labels name the UTC calendar year", () => {
  assert.equal(api.usageStatsLabel(null, false, 2026),
    "calendar year 2026 (UTC) · all projects");
  assert.equal(api.usageStatsLabel(null, true, 2025),
    "calendar year 2025 (UTC) · this project");
  /* Existing labels unchanged without a year. */
  assert.equal(api.usageStatsLabel(null, false),
    "all time · all projects");
  assert.equal(api.usageStatsLabel(7, true),
    "last 7 days (UTC) · this project");
});

test("status reports a loaded year slice loaded-only", () => {
  const summary = {
    all: { calls: 14, prompt_tokens: 182400,
      completion_tokens: 39100, total_tokens: 221500,
      cost_usd: 0, unknown_cost_calls: 3 },
    session: null, by_model: [{}, {}], recent: [],
  };
  const stats = api.demoUsageStats(null, null, 2026);
  const text = api.usageStatusText({ open: false,
    summary, stats, demo: true });
  assert.match(text,
    /Loaded stats slice \(calendar year 2026 \(UTC\) · all projects\): 13 calls, 206,000 tokens/);
});

test("core, CLI, shell and panel wiring", () => {
  /* Core window math + validation + report field. */
  assert.match(core, /pub fn stats_year_window_ms/);
  assert.match(core, /STATS_YEAR_MIN: u32 = 1970/);
  assert.match(core, /pub year: Option<u32>/);
  assert.match(core, /days and year both given/);
  assert.match(time, /pub fn year_start_ms_utc/);
  /* CLI strict parse, conflicts, JSON, help. */
  assert.match(cli, /fn parse_stats_year/);
  assert.match(cli, /"--year" =>/);
  assert.match(cli, /--days and --year both given/);
  assert.match(cli, /--year and --all both given/);
  assert.match(cli, /"year": parsed\.year/);
  assert.match(cli, /"end_date": end_ms/);
  assert.match(cli, /calendar year \{year\} \(UTC\)/);
  assert.match(cli, /boc stats \[--days <n> \| --year <YYYY> \| --all\]/);
  assert.match(completions, /vflag\("--year"\)/);
  /* Shell takes and echoes the year. */
  assert.match(shell, /year: Option<i64>/);
  assert.match(shell,
    /validate_usage_stats_request\(days, year, project\.as_deref\(\)\)/);
  /* Panel preset + older-shell guard. */
  for (const text of ["This year (UTC)", "usageStatsYear",
      "getUTCFullYear", "report.year !== state.usageStatsYear",
      "does not slice by ",
      "unavailable, not an empty year",
      "whole UTC calendar "]) {
    assert.ok(app.includes(text), "app.js missing: " + text);
  }
  assert.match(app, /year: state\.usageStatsYear/);
  assert.match(app, /demoUsageStats\(args\.days, args\.project, args\.year\)/);
});
