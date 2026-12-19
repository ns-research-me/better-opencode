#!/usr/bin/env node
/* Regenerate docs/screenshots/usage-stats.png from REAL
 * `boc stats` output against a throwaway fixture config
 * (the developer's real sessions are never read or
 * written). Round 284: OpenCode's `stats --days/--models/
 * --cost/--json/--project` slicing over recorded usage —
 * UTC calendar-day window including today, project
 * binding (a main repo includes its worktree sessions),
 * per-model table with row cap, cost detail with
 * unknown-pricing calls counted. Shapes and refusals are
 * asserted before rendering.
 * Usage: node scripts/screenshot-usage-stats.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-stats-shot-"));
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

// Empty library first: zero totals, not an error.
const empty = JSON.parse(run(["stats", "--days", "7", "--json"]));

const parser = join(fixture, "parser");
const parserWt = join(fixture, "parser-wt");
const other = join(fixture, "other");
for (const dir of [parser, parserWt, other]) mkdirSync(dir, { recursive: true });

// Let the CLI create the schema, then seed fixture usage
// across three sessions/projects and three ages.
execFileSync("python3", ["-c", `
import sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
parser, parser_wt, other = sys.argv[2], sys.argv[3], sys.argv[4]
now = int(time.time() * 1000)
day = 86_400_000
sessions = [
  ("11111111-1111-1111-1111-111111111111", "Fix the parser", parser, None, None),
  ("22222222-2222-2222-2222-222222222222", "Parser worktree", parser_wt, parser, "boc/fix"),
  ("33333333-3333-3333-3333-333333333333", "Other project", other, None, None),
]
for sid, title, project, repo, branch in sessions:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
               " worktree_branch, created_at, updated_at) VALUES (?,?,?,?,?,?,?)",
               (sid, title, project, repo, branch, now - 40 * day, now))
rows = [
  ("11111111-1111-1111-1111-111111111111", "turn", "inferway", "qwen-uncensored", 1200, 800, 2000, 0.0, now - 3_600_000),
  ("22222222-2222-2222-2222-222222222222", "subagent", "inferway", "qwen-uncensored", 3000, 500, 3500, 0.0, now - 1_800_000),
  ("11111111-1111-1111-1111-111111111111", "turn", "opencode-zen", "big-model", 10000, 2000, 12000, 0.06, now - 3 * day),
  ("33333333-3333-3333-3333-333333333333", "turn", "opencode-zen", "mystery", None, None, 500, None, now - 3 * day),
  # Outside the 7-day window; all-time still counts it.
  ("11111111-1111-1111-1111-111111111111", "turn", "inferway", "qwen-uncensored", 6000, 3000, 9000, 0.0, now - 30 * day),
]
db.executemany("INSERT INTO usage_events (session_id, kind, preset, model,"
               " prompt_tokens, completion_tokens, total_tokens, cost_usd, created_at)"
               " VALUES (?,?,?,?,?,?,?,?,?)", rows)
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db"), parser, parserWt, other]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc stats --days 7 --cost --models   # UTC window, cost block, per-model table",
  run(["stats", "--days", "7", "--cost", "--models"]));
show("boc stats --days 7 --project <fixture>/parser --models 1   # main repo includes its worktree session; table capped",
  run(["stats", "--days", "7", "--project", parser, "--models", "1"]));
const weekJson = run(["stats", "--days", "7", "--json"]);
show("boc stats --days 7 --json   # models null = table not asked for", weekJson);
show("boc stats   # bare = all time here, stated in the header", run(["stats"]));
const conflict = runFail(["stats", "--days", "7", "--all"]);
show("boc stats --days 7 --all   # refused: pick one window", conflict);
const strayLimit = runFail(["stats", "--limit", "5"]);
show("boc stats --limit 5   # refused: --limit caps the --models table", strayLimit);

const problems = [];
if (empty.totals.calls !== 0 || empty.window.days !== 7 || empty.models !== null) {
  problems.push("empty stats json");
}
const week = JSON.parse(weekJson);
if (week.totals.calls !== 4 || week.totals.total_tokens !== 18000) problems.push("week totals");
if (week.totals.unknown_cost_calls !== 1) problems.push("unknown pricing counted");
if (week.sessions !== 3 || week.active_days < 2) problems.push("sessions/active days");
if (week.models !== null || week.models_total !== 3 || week.models_shown !== 0) {
  problems.push("models null when not asked");
}
const kinds = Object.fromEntries(week.by_kind.map((r) => [r.kind, r.calls]));
if (kinds.turn !== 3 || kinds.subagent !== 1) problems.push("by_kind split");
const project = JSON.parse(run(["stats", "--days", "7", "--project", parser, "--models", "--json"]));
if (project.totals.calls !== 3 || project.sessions !== 2) {
  problems.push("project includes worktree session, excludes other project");
}
if (project.models.length !== 2 || project.models[0].model !== "big-model") {
  problems.push("project models table");
}
const all = JSON.parse(run(["stats", "--json"]));
if (all.totals.calls !== 5 || all.window.all_time !== true) problems.push("all-time totals");
if (!conflict.includes("pick one window")) problems.push("conflict wording");
if (!strayLimit.includes("add --models")) problems.push("limit wording");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["usage stats — last 7 days (UTC, from",
                      "sessions 3 · active days",
                      "COST & TOKENS",
                      "unknown pricing",
                      "avg cost/window day",
                      "kind: subagent: 1 call(s)",
                      "MODELS",
                      "opencode-zen/big-model: 1 call(s)",
                      "project <fixture>/parser",
                      "(+ 1 more model(s) not shown — raise --limit)",
                      '"models": null',
                      '"models_total": 3',
                      "usage stats — all time",
                      "pick one window",
                      "add --models"]) {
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
</style><main><h1>Usage statistics (boc stats --days/--models/--cost/--project)</h1>
<p>Real CLI output against a throwaway fixture (round 284): OpenCode's stats slicing over recorded usage. --days is a UTC calendar-day window including today (0/1 = today UTC); bare/--all is all time here and says so. --project keeps sessions bound to that folder, a main repo including its worktree sessions. --models shows the per-model table (--models &lt;n&gt; or --limit caps rows), --cost adds the cost/token block with unknown-pricing calls counted, and JSON models is null when the table was not asked for. Read-only; contacts nothing.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "usage-stats.html");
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

const out = join(root, "docs", "screenshots", "usage-stats.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2050",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/usage-stats.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
