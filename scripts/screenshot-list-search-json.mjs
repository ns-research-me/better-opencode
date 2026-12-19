#!/usr/bin/env node
/* Regenerate docs/screenshots/list-search-json.png from REAL
 * `boc sessions [--json]` / `boc sessions search --json` output
 * against a throwaway fixture config (the developer's real
 * sessions are never read or written). Round 39: list and
 * search were the last text-only session surfaces — every
 * other lifecycle command already spoke --json, so scripts
 * had to scrape the human list. Now both emit stable JSON
 * (empty = count 0, not an error), search gains --limit
 * (1-1000, default 50, the old fixed cap), and `--` makes a
 * query containing --json literal. JSON shapes, filters,
 * limit, literal-query and refusal paths are asserted before
 * rendering. Round 274: a subagent child session is seeded
 * under the first parent — the top-level list still omits
 * it, search finds its unique term labelled with agent +
 * parent in text and JSON.
 * Usage: node scripts/screenshot-list-search-json.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-list-json-shot-"));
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

// Empty library first: JSON count 0, not an error.
const empty = JSON.parse(run(["sessions", "--json"]));
const emptySearch = JSON.parse(run(["sessions", "search", "parser", "--json"]));

// Let the CLI create the schema, then seed the fixture sessions.
execFileSync("python3", ["-c", `
import json, sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
now = int(time.time() * 1000)
day = 86_400_000
rows = [
  ("11111111-1111-1111-1111-111111111111", "Fix the parser", 9,
   now - 8 * day, None, "/tmp/proj", "/tmp/proj", "boc/fix-parser",
   [{"role": "user", "content": "why does the parser drop the last token?"},
    {"role": "assistant", "content": "The parser lexer stops one byte early."}]),
  ("22222222-2222-2222-2222-222222222222", "Parser benchmarks", 5,
   None, None, "/tmp/proj", None, None,
   [{"role": "user", "content": "benchmark the parser on the big corpus"}]),
  ("33333333-3333-3333-3333-333333333333", "Old parser notes", 40,
   None, now - 30 * day, None, None, None,
   [{"role": "user", "content": "parser notes from the first attempt"}]),
]
for sid, title, created, pinned, archived, path, repo, branch, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
               " worktree_branch, created_at, updated_at, pinned_at, archived_at)"
               " VALUES (?,?,?,?,?,?,?,?,?)",
               (sid, title, path, repo, branch, now - created * day,
                now - (created - 1) * day, pinned, archived))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at)"
                   " VALUES (?,?,?)",
                   (sid, json.dumps(m), now - created * day))
db.execute("INSERT INTO sessions (id, title, project_path, created_at,"
           " updated_at, parent_session_id, agent_name)"
           " VALUES (?,?,?,?,?,?,?)",
           ("44444444-4444-4444-4444-444444444444",
            "@explore: find TrailingComma handling", "/tmp/proj",
            now - 8 * day, now - 8 * day,
            "11111111-1111-1111-1111-111111111111", "explore"))
for m in [{"role": "user", "content": "find where TrailingComma is raised"},
          {"role": "assistant",
           "content": "childonlymarker: TrailingComma is raised in src/main.rs"}]:
    db.execute("INSERT INTO messages (session_id, payload, created_at)"
               " VALUES (?,?,?)",
               ("44444444-4444-4444-4444-444444444444",
                json.dumps(m), now - 8 * day))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc sessions   # text list unchanged: pinned first, archived last",
  run(["sessions"]));
const pinnedJson = run(["sessions", "--pinned", "--json"]);
show("boc sessions --pinned --json   # scripts no longer scrape the text list",
  pinnedJson);
show("boc sessions search parser --limit 2   # archived hits flagged, not hidden",
  run(["sessions", "search", "parser", "--limit", "2"]));
const searchJson = run(["sessions", "search", "parser", "--json", "--limit", "1"]);
show("boc sessions search parser --json --limit 1", searchJson);
const childSearch = run(["sessions", "search", "childonlymarker"]);
show("boc sessions search childonlymarker   # child hit labelled, not top-level",
  childSearch);
const childSearchJson = run(
  ["sessions", "search", "childonlymarker", "--json"]);
show("boc sessions search childonlymarker --json", childSearchJson);
const combine = runFail(["sessions", "--pinned", "--archived"]);
show("boc sessions --pinned --archived   # refused: filters cannot combine", combine);
const badLimit = runFail(["sessions", "search", "parser", "--limit", "0"]);
show("boc sessions search parser --limit 0   # refused: 1 to 1000", badLimit);

const problems = [];
if (empty.count !== 0 || empty.filter !== null || empty.sessions.length !== 0) {
  problems.push("empty list json");
}
if (emptySearch.count !== 0 || emptySearch.limit !== 50) problems.push("empty search json");
const pinned = JSON.parse(pinnedJson);
if (pinned.filter !== "pinned" || pinned.count !== 1) problems.push("pinned filter/count");
const p0 = pinned.sessions[0] ?? {};
if (p0.title !== "Fix the parser" || p0.state !== "pinned" || p0.messages !== 2) {
  problems.push("pinned entry fields");
}
if (p0.worktree_branch !== "boc/fix-parser" || !p0.created_date || !p0.pinned_at_ms) {
  problems.push("pinned binding/dates");
}
const all = JSON.parse(run(["sessions", "--json"]));
if (all.count !== 3 || all.sessions[2].state !== "archived") problems.push("all list order");
if (all.sessions.some((x) => x.parent_session_id)) {
  problems.push("child leaked into top-level list");
}
const childHits = JSON.parse(childSearchJson);
const ch = childHits.hits[0] ?? {};
if (childHits.count !== 1 || ch.state !== "child" ||
    ch.agent_name !== "explore" || ch.parent_title !== "Fix the parser" ||
    ch.parent_session_id !== "11111111-1111-1111-1111-111111111111") {
  problems.push("child search json linkage");
}
if (!childSearch.includes("[subagent child · @explore · parent: Fix the parser]")) {
  problems.push("child search text label");
}
const archived = JSON.parse(run(["sessions", "--archived", "--json"]));
if (archived.count !== 1 || archived.sessions[0].title !== "Old parser notes") {
  problems.push("archived filter");
}
const search = JSON.parse(searchJson);
if (search.query !== "parser" || search.limit !== 1 || search.count !== 1) {
  problems.push("search json header");
}
const h0 = search.hits[0] ?? {};
if (!h0.session_id || typeof h0.snippet !== "string" || h0.match_count < 1) {
  problems.push("search hit fields");
}
const limited = JSON.parse(run(["sessions", "search", "parser", "--json", "--limit", "2"]));
if (limited.count !== 2) problems.push("limit caps hits");
// `--` makes --json literal query text, not a flag.
const literal = JSON.parse(run(["sessions", "search", "--json", "--", "--json"]));
if (literal.query !== "--json") problems.push("literal -- query");
if (!combine.includes("cannot combine")) problems.push("combine wording");
if (!badLimit.includes("1 to 1000")) problems.push("limit wording");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["[pinned]", "[archived]", '"filter": "pinned"',
                      '"messages": 2', '"worktree_branch": "boc/fix-parser"',
                      '"query": "parser"', '"match_count"',
                      "[subagent child", '"state": "child"',
                      '"parent_title": "Fix the parser"',
                      "cannot combine", "1 to 1000"]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Session list + search as JSON (boc sessions --json)</h1>
<p>Real CLI output against a throwaway fixture: list and search emit stable JSON (empty library = count 0, not an error), search --limit is 1-1000 (default 50), archived hits stay flagged not hidden, --pinned/--archived refuse to combine, and round 274 subagent child sessions are searched too — hits labelled with agent + parent in text and JSON (state: child), while the top-level list still omits them.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "list-search-json.html");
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

const out = join(root, "docs", "screenshots", "list-search-json.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2600",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/list-search-json.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
