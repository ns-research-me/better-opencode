#!/usr/bin/env node
/* Regenerate docs/screenshots/stats-year.png from
 * REAL `boc stats --year` output against a
 * throwaway fixture config (the developer's real
 * sessions are never read or written). Round 288:
 * OpenCode's `stats --year <YYYY>` calendar-year
 * slice, here the whole UTC calendar year, mutually
 * exclusive with --days/--all. Boundary records in
 * the neighbouring years must stay out; a conflict
 * refuses by name. Shapes are asserted before
 * rendering.
 * Usage: node scripts/screenshot-stats-year.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-year-shot-"));
const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};
const runFail = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status === 0) throw new Error(`boc ${args.join(" ")} unexpectedly succeeded`);
  return (r.stderr + r.stdout).trimEnd();
};

run(["sessions"]);
execFileSync("python3", ["-c", `
import sqlite3, sys
from datetime import datetime, timezone
db = sqlite3.connect(sys.argv[1])
def ms(y, mo, d, h=0, mi=0, s=0, us=0):
    return int(datetime(y, mo, d, h, mi, s, us, tzinfo=timezone.utc).timestamp() * 1000)
sid = "22222222-2222-2222-2222-222222222222"
db.execute("INSERT INTO sessions (id, title, project_path, created_at, updated_at)"
           " VALUES (?,?,?,?,?)", (sid, "Fix the parser", None, ms(2025, 6, 1), ms(2026, 12, 18)))
rows = [
  # prompt, completion, at — neighbours must stay out of 2026
  (40000, 5000, ms(2025, 12, 31, 23, 59, 59)),
  (10000, 2000, ms(2026, 1, 1)),
  (8000, 1000, ms(2026, 12, 18, 9, 0)),
  (2000, 500, ms(2026, 12, 31, 23, 59, 59, 999000)),
  (60000, 7000, ms(2027, 1, 1)),
]
for p, c, at in rows:
    db.execute("INSERT INTO usage_events (session_id, kind, preset, model,"
               " prompt_tokens, completion_tokens, total_tokens, cost_usd, created_at)"
               " VALUES (?,?,?,?,?,?,?,?,?)",
               (sid, "turn", "inferway", "qwen-uncensored", p, c, p + c, 0.0, at))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc stats --year 2026 --cost --models   # whole UTC calendar year",
  run(["stats", "--year", "2026", "--cost", "--models"]));
const yearJson = run(["stats", "--year", "2026", "--json"]);
show("boc stats --year 2026 --json   # window.year + UTC bounds", yearJson);
show("boc stats --year 2025   # the neighbouring year keeps its own call",
  run(["stats", "--year", "2025"]));
show("boc stats --year 2026 --days 7   # mutually exclusive, refused by name",
  runFail(["stats", "--year", "2026", "--days", "7"]));

const year = JSON.parse(yearJson);
const problems = [];
if (year.window.year !== 2026) problems.push("window.year");
if (year.window.days !== null) problems.push("window.days null");
if (year.window.all_time !== false) problems.push("not all_time");
if (year.window.start_date !== "2026-01-01") problems.push("start_date");
if (year.window.end_date !== "2026-12-31") problems.push("end_date");
if (year.totals.calls !== 3) problems.push("2026 calls");
if (year.totals.total_tokens !== 23500) problems.push("2026 tokens");
const y2025 = JSON.parse(run(["stats", "--year", "2025", "--json"]));
if (y2025.totals.calls !== 1 || y2025.totals.total_tokens !== 45000) {
  problems.push("2025 slice");
}
const all = JSON.parse(run(["stats", "--json"]));
if (all.totals.calls !== 5) problems.push("all-time calls");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["usage stats — calendar year 2026 (UTC)",
                      "sessions 1 · active days 3 · calls 3 · tokens 23500",
                      '"year": 2026',
                      '"start_date": "2026-01-01"',
                      '"end_date": "2026-12-31"',
                      "usage stats — calendar year 2025 (UTC)",
                      "--days and --year both given"]) {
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
</style><main><h1>Calendar-year stats (boc stats --year)</h1>
<p>Real CLI output against a throwaway fixture (round 288): OpenCode's stats --year &lt;YYYY&gt; slice as the whole UTC calendar year (1 Jan to 31 Dec UTC, stated — no timezone database here, same as --days), mutually exclusive with --days/--all. Records on the neighbouring years' boundary instants stay in their own year; avg cost averages over active days, not the full calendar span, so a year-to-date is not understated. The desktop usage panel gains the matching This year (UTC) preset.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "stats-year.html");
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

const out = join(root, "docs", "screenshots", "stats-year.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2150",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/stats-year.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
