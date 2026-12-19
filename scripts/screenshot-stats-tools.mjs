#!/usr/bin/env node
/* Regenerate docs/screenshots/stats-tools.png from REAL
 * `boc stats --tools` output against a throwaway fixture
 * config (the developer's real sessions are never read or
 * written). Round 286: tool outcomes (tool name +
 * ok/error only, never arguments or output) recorded
 * locally and sliced like usage — OpenCode's stats
 * `--tools <n>` is "number of tools to show". Errors
 * include denied/refused calls; a child's tools count
 * once under the parent; JSON tools is null when the
 * table was not asked for. Shapes and refusals are
 * asserted before rendering.
 * Usage: node scripts/screenshot-stats-tools.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-tools-shot-"));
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

// Empty library first: no tool rows yet, not an error,
// and JSON tools is [] (asked) vs null (not asked).
const emptyAsked = JSON.parse(run(["stats", "--tools", "--json"]));
const emptyUnasked = JSON.parse(run(["stats", "--json"]));

const parser = join(fixture, "parser");
mkdirSync(parser, { recursive: true });

// Let the CLI create the schema, then seed fixture
// sessions (parent + stored child + other project),
// one usage row, and tool outcomes across ages.
execFileSync("python3", ["-c", `
import sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
parser = sys.argv[2]
now = int(time.time() * 1000)
day = 86_400_000
parent = "11111111-1111-1111-1111-111111111111"
child = "22222222-2222-2222-2222-222222222222"
other = "33333333-3333-3333-3333-333333333333"
db.execute("INSERT INTO sessions (id, title, project_path, created_at, updated_at)"
           " VALUES (?,?,?,?,?)", (parent, "Fix the parser", parser, now - 40 * day, now))
db.execute("INSERT INTO sessions (id, title, project_path, created_at, updated_at,"
           " parent_session_id, agent_name) VALUES (?,?,?,?,?,?,?)",
           (child, "explore: parser", parser, now - day, now, parent, "explore"))
db.execute("INSERT INTO sessions (id, title, project_path, created_at, updated_at)"
           " VALUES (?,?,?,?,?)", (other, "Other project", None, now - 40 * day, now))
db.execute("INSERT INTO usage_events (session_id, kind, preset, model, prompt_tokens,"
           " completion_tokens, total_tokens, cost_usd, created_at)"
           " VALUES (?,?,?,?,?,?,?,?,?)",
           (parent, "turn", "inferway", "qwen-uncensored", 1200, 800, 2000, 0.0, now - 3_600_000))
rows = []
def add(session, child_id, tool, is_error, at, n=1):
    rows.extend([(session, child_id, tool, is_error, at)] * n)
add(parent, None, "read_file", 0, now - 3_600_000, 9)
add(parent, None, "read_file", 1, now - 3_500_000)
add(parent, child, "search", 0, now - 3_400_000, 6)   # child's tools, parent-owned
add(parent, None, "edit_file", 0, now - 3_300_000, 4)
add(parent, None, "edit_file", 1, now - 3_200_000, 2)
add(parent, None, "bash", 1, now - 3_100_000, 2)      # e.g. denied/refused
add(parent, None, "bash", 0, now - 3_000_000)
add(parent, None, "task", 0, now - 2_900_000)
add(parent, None, "(unusable tool name)", 1, now - 2_800_000)
add(other, None, "bash", 0, now - 2_700_000, 5)       # other project
add(parent, None, "read_file", 0, now - 30 * day, 3)  # outside the 7-day window
db.executemany("INSERT INTO tool_events (session_id, child_session_id, tool, is_error,"
               " created_at) VALUES (?,?,?,?,?)", rows)
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db"), parser]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc stats --days 7 --tools   # per-tool outcomes in the UTC window",
  run(["stats", "--days", "7", "--tools"]));
show("boc stats --days 7 --project <fixture>/parser --tools 2   # project slice, table capped",
  run(["stats", "--days", "7", "--project", parser, "--tools", "2"]));
const weekJson = run(["stats", "--days", "7", "--tools", "3", "--json"]);
show("boc stats --days 7 --tools 3 --json   # tools_total names the hidden rows", weekJson);
const ambiguous = runFail(["stats", "--models", "--tools", "--limit", "2"]);
show("boc stats --models --tools --limit 2   # refused: cap each table with <n>", ambiguous);

const problems = [];
if (!Array.isArray(emptyAsked.tools) || emptyAsked.tools.length !== 0) {
  problems.push("empty tools [] when asked");
}
if (emptyUnasked.tools !== null || emptyUnasked.tools_total !== 0) {
  problems.push("tools null when not asked");
}
const week = JSON.parse(weekJson);
const byTool = Object.fromEntries(week.tools.map((r) => [r.tool, r]));
if (week.tools_total !== 6 || week.tools_shown !== 3) problems.push("tools total/shown");
if (byTool.read_file.calls !== 10 || byTool.read_file.errors !== 1) {
  problems.push("read_file counts (old row outside window)");
}
if (byTool.bash.calls !== 8) problems.push("bash across projects in week slice");
if (byTool.edit_file.error_rate !== 2 / 6) problems.push("error_rate");
const project = JSON.parse(run(
  ["stats", "--days", "7", "--project", parser, "--tools", "--json"]));
const projectTools = Object.fromEntries(project.tools.map((r) => [r.tool, r]));
if (projectTools.bash.calls !== 3) problems.push("project excludes other project's bash");
if (projectTools.search.calls !== 6 || projectTools.search.ok !== 6) {
  problems.push("child search counted once under parent");
}
const all = JSON.parse(run(["stats", "--tools", "--json"]));
const allTools = Object.fromEntries(all.tools.map((r) => [r.tool, r]));
if (allTools.read_file.calls !== 13) problems.push("all-time includes the old row");
if (!ambiguous.includes("ambiguous")) problems.push("ambiguous limit wording");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["usage stats — last 7 days (UTC, from",
                      "TOOLS (errors include denied/refused calls)",
                      "read_file: 10 call(s), 9 ok, 1 error(s) (10.0% errors)",
                      "search: 6 call(s), 6 ok, 0 error(s)",
                      "(unusable tool name): 1 call(s)",
                      "project <fixture>/parser",
                      "(+ 4 more tool(s) not shown — raise --tools <n>)",
                      '"tools_total": 6',
                      '"error_rate": 0.3333333333333333',
                      "ambiguous"]) {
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
</style><main><h1>Tool outcomes (boc stats --tools)</h1>
<p>Real CLI output against a throwaway fixture (round 286): only tool name + ok/error are recorded locally — never arguments, output, paths or error text — and a model-invented name outside the built-in/MCP label shape counts as (unusable tool name), never verbatim. Errors include permission denials and plan-mode refusals. A subagent child's tools count once under the parent. --tools &lt;n&gt; caps the table (OpenCode's "number of tools to show"); --limit caps the one table asked for and refuses with both. Outcomes before this version were not recorded and are not reconstructed.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "stats-tools.html");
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

const out = join(root, "docs", "screenshots", "stats-tools.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2150",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/stats-tools.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
