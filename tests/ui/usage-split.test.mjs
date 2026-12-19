/* Round 287 cache/reasoning split: provider-reported
 * cached/write tokens inside prompt and reasoning
 * inside completion were dropped at parse time, so
 * `boc stats --cost` could not show OpenCode's cache
 * read/write, reasoning or cached-input lines. Now
 * the split records only as reported (nested
 * details, DeepSeek hit tokens, Anthropic-shaped
 * proxy fields; inconsistent over-total splits
 * dropped), totals name their reporting counts, the
 * cached share's denominator is reporting calls'
 * prompt only, and cost still prices prompt at the
 * input rate (no cache price known, fetched catalog
 * never billed from). Desktop cards/slice/recent
 * rows show the same split; missing fields (older
 * shell) read unavailable, never zero. DEMO split
 * is mock, labelled, persists nothing, and its
 * by-model/by-kind sums match the totals.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const provider = read("crates/core/src/provider.rs");
const usage = read("crates/core/src/usage.rs");
const sessions = read("crates/core/src/sessions.rs");
const cli = read("crates/cli/src/main.rs");

const demoSrc = app.slice(app.indexOf("const DEMO_USAGE ="),
  app.indexOf("const DEMO_FILES ="));
const fmtSrc = app.slice(app.indexOf("function fmtTokens"),
  app.indexOf("async function refreshUsage"));
const splitSrc = app.slice(app.indexOf("function usageSplitText"),
  app.indexOf("function usageCard"));
const make = new Function(
  demoSrc + fmtSrc + splitSrc +
  "\nreturn { DEMO_USAGE, demoUsageSummary, demoUsageStats," +
  " usageSplitText };");
const api = make();

test("DEMO split sums match and nest across slices", () => {
  const all = api.DEMO_USAGE.all;
  for (const rows of [api.DEMO_USAGE.by_model, api.DEMO_USAGE.by_kind]) {
    for (const field of ["cached_tokens", "cache_write_tokens",
                         "reasoning_tokens",
                         "cache_read_reported_calls",
                         "cache_write_reported_calls",
                         "reasoning_reported_calls",
                         "cache_read_reported_prompt_tokens"]) {
      assert.equal(rows.reduce((n, r) => n + r[field], 0), all[field],
        field);
    }
  }
  assert.ok(all.cached_tokens <=
    all.cache_read_reported_prompt_tokens);
  assert.ok(all.reasoning_tokens <= all.completion_tokens);
  const slices = [api.demoUsageStats(1, null),
    api.demoUsageStats(7, "p"), api.demoUsageStats(7, null),
    api.demoUsageStats(30, null), api.demoUsageStats(null, null)];
  for (let i = 1; i < slices.length; i++) {
    assert.ok(slices[i - 1].totals.cached_tokens <=
      slices[i].totals.cached_tokens);
    assert.ok(slices[i - 1].totals.reasoning_tokens <=
      slices[i].totals.reasoning_tokens);
  }
  const child = api.demoUsageSummary("demo-child-1");
  assert.equal(child.session.cached_tokens, 18000);
  const none = api.demoUsageSummary("demo-child-2");
  assert.equal(none.session.cache_read_reported_calls, 0);
});

test("split text: reported, unreported, unavailable", () => {
  const text = api.usageSplitText(api.DEMO_USAGE.all);
  assert.match(text, /cache read 90,000 \(12 call\(s\), 66\.2%/);
  assert.match(text, /cache write 8,200 \(4 call\(s\)\)/);
  assert.match(text, /reasoning 12,100 of completion \(11 call\(s\)\)/);
  assert.match(text, /inside prompt\/completion/);
  assert.match(text, /no cache price known/);
  assert.match(api.usageSplitText({
    cached_tokens: 0, cache_write_tokens: 0, reasoning_tokens: 0,
    cache_read_reported_calls: 0, cache_write_reported_calls: 0,
    reasoning_reported_calls: 0,
    cache_read_reported_prompt_tokens: 0,
  }), /not reported by any call/);
  assert.match(api.usageSplitText({ calls: 3 }),
    /unavailable from this backend/);
  assert.match(api.usageSplitText(null), /unavailable/);
});

test("wiring: parse, record, aggregate, surfaces", () => {
  for (const needle of ["prompt_tokens_details",
                        "prompt_cache_hit_tokens",
                        "cache_read_input_tokens",
                        "cache_creation_input_tokens",
                        "completion_tokens_details"]) {
    assert.ok(provider.includes(needle), needle);
  }
  assert.ok(usage.includes("cached_input_share"));
  assert.ok(usage.includes("cache_read_reported_prompt_tokens"));
  assert.ok(sessions.includes("ADD COLUMN {column} INTEGER"));
  assert.ok(cli.includes("cached input"));
  assert.ok(cli.includes("not reported by any call in scope"));
  assert.ok(app.includes("usage-split"));
  assert.ok(app.includes("rec.cached_tokens"));
});
