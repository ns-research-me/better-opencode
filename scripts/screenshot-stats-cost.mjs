#!/usr/bin/env node
/* Regenerate docs/screenshots/stats-cost.png from REAL
 * `boc stats --cost` / `boc usage` output against a
 * throwaway fixture config (the developer's real
 * sessions are never read or written). Round 287:
 * cache read/write + reasoning split recorded only
 * as the provider reports it, inside prompt/
 * completion; the cached-input share covers only
 * reporting calls; cost still prices prompt at the
 * input rate (no cache price known here). A scope
 * with no reporting call says not reported instead
 * of printing measured-looking zeroes. Shapes are
 * asserted before rendering.
 * Usage: node scripts/screenshot-stats-cost.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-cost-shot-"));
const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

// Empty library first: not reported, not zeroes.
run(["sessions"]);
const emptyCost = run(["stats", "--cost"]);

execFileSync("python3", ["-c", `
import sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
now = int(time.time() * 1000)
day = 86_400_000
sid = "11111111-1111-1111-1111-111111111111"
db.execute("INSERT INTO sessions (id, title, project_path, created_at, updated_at)"
           " VALUES (?,?,?,?,?)", (sid, "Fix the parser", None, now - 40 * day, now))
rows = [
  # prompt, completion, cached, write, reasoning, at
  (10000, 2000, 6400, 900, 1500, now - 3_600_000),
  (8000, 1000, 3200, None, 400, now - 3_500_000),
  (5000, 500, None, None, None, now - 3_400_000),   # no split reported
  (20000, 3000, 15000, 1000, 2000, now - 30 * day), # outside the week
]
for p, c, cached, write, reasoning, at in rows:
    db.execute("INSERT INTO usage_events (session_id, kind, preset, model,"
               " prompt_tokens, completion_tokens, total_tokens, cached_tokens,"
               " cache_write_tokens, reasoning_tokens, cost_usd, created_at)"
               " VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
               (sid, "turn", "inferway", "qwen-uncensored", p, c, p + c,
                cached, write, reasoning, 0.0, at))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc stats --cost   # empty library: split not reported, not zero",
  emptyCost);
show("boc stats --days 7 --cost   # cache/reasoning split in the UTC window",
  run(["stats", "--days", "7", "--cost"]));
const weekJson = run(["stats", "--days", "7", "--cost", "--json"]);
show("boc stats --days 7 --json   # split sums + reporting counts + share",
  weekJson);
show("boc usage --recent 3   # per-call split on recent rows",
  run(["usage", "--recent", "3"]));

const week = JSON.parse(weekJson);
const problems = [];
if (!emptyCost.includes("not reported by any call in scope")) {
  problems.push("empty scope wording");
}
if (week.totals.cached_tokens !== 9600) problems.push("cached sum");
if (week.totals.cache_read_reported_calls !== 2) problems.push("reported calls");
if (week.totals.cache_read_reported_prompt_tokens !== 18000) {
  problems.push("share denominator excludes non-reporting call");
}
if (Math.abs(week.totals.cached_input_share - 9600 / 18000) > 1e-12) {
  problems.push("cached share");
}
if (week.totals.reasoning_tokens !== 1900) problems.push("reasoning sum");
if (week.totals.total_tokens !== 26500) problems.push("split not added to total");
const all = JSON.parse(run(["stats", "--json"]));
if (all.totals.cached_tokens !== 24600) problems.push("all-time cached");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["COST & TOKENS",
                      "cache read 9600 (reported by 2 call(s), inside prompt)",
                      "cached input 53.3% of prompt on reporting calls",
                      "cache write 900 (reported by 1 call(s), inside prompt)",
                      "reasoning 1900 (reported by 2 call(s), inside completion)",
                      '"cached_input_share": 0.5333333333333333',
                      "cache read 3200",
                      "split is inside prompt/completion"]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Cache / reasoning split (boc stats --cost)</h1>
<p>Real CLI output against a throwaway fixture (round 287): cached and cache-write tokens inside prompt, reasoning inside completion, recorded only as the provider reports them (nested details, DeepSeek hit tokens, Anthropic-shaped proxy fields) — never invented, and a split over its parent total is dropped as inconsistent. Sums name their reporting calls; the cached-input share covers only reporting calls' prompt tokens. Cost still prices every prompt token at the input rate because no cache price is known here (an upper bound on a cache hit); rows from before this version read not reported.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "stats-cost.html");
writeFileSync(page, html);

const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base)
      .filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells,
  "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean)
  .find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }

const out = join(root, "docs", "screenshots", "stats-cost.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/stats-cost.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
