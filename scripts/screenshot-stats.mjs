#!/usr/bin/env node
/* Regenerate docs/screenshots/stats.png from REAL
 * `boc sessions stats` output against a throwaway fixture config
 * (the developer's real sessions are never read or written).
 * Seven fixture sessions: recent, stale 40 days, stale 200 days
 * but worktree-bound (and largest), pinned 200 days, archived
 * 40 days ago, archived 200 days ago, and one empty. The JSON
 * buckets are asserted, stats is asserted to change nothing
 * (session list identical before/after), and the stale bucket
 * is cross-checked against the real archive-stale dry run —
 * the numbers must describe the same candidate shape.
 * Usage: node scripts/screenshot-stats.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-stats-shot-"));
const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

// Let the CLI create the schema, then seed the fixture sessions.
run(["sessions"]);
execFileSync("python3", ["-c", `
import json, sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
now = int(time.time() * 1000)
day = 86_400_000
# id, title, created_days_ago, updated_days_ago, pinned, archived,
# path, repo, branch, messages
rows = [
  ("11111111-1111-1111-1111-111111111111", "Current work",
   10, 2, None, None, None, None, None,
   ["wire the stats buckets", "tests next"]),
  ("22222222-2222-2222-2222-222222222222", "Stale experiment",
   100, 40, None, None, None, None, None,
   ["try the other lexer approach"]),
  ("33333333-3333-3333-3333-333333333333", "Worktree spike",
   300, 200, None, None, "/wt/spike", "/repo", "boc/spike",
   ["x" * 500, "spike the new parser", "still spiking"]),
  ("44444444-4444-4444-4444-444444444444", "Pinned reference",
   300, 200, now - 200 * day, None, None, None, None,
   ["keep this in front of me"]),
  ("55555555-5555-5555-5555-555555555555", "Archived last month",
   320, 300, None, now - 40 * day, None, None, None,
   ["done with this"]),
  ("66666666-6666-6666-6666-666666666666", "Archived long ago",
   390, 380, None, now - 200 * day, None, None, None,
   ["done with this ages ago"]),
  ("77777777-7777-7777-7777-777777777777", "Empty session",
   1, 1, None, None, None, None, None, []),
]
for sid, title, created, updated, pinned, archived, path, repo, branch, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
               " worktree_branch, created_at, updated_at, pinned_at, archived_at)"
               " VALUES (?,?,?,?,?,?,?,?,?)",
               (sid, title, path, repo, branch,
                now - created * day, now - updated * day, pinned, archived))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at)"
                   " VALUES (?,?,?)",
                   (sid, json.dumps({"role": "user", "content": m}),
                    now - updated * day))
db.execute("INSERT INTO session_todos (session_id, payload, updated_at)"
           " VALUES (?,?,?)",
           (rows[0][0], json.dumps([{"id": "t1", "content": "ship it",
                                     "status": "pending", "priority": "low"}]), now))
db.execute("INSERT INTO usage_events (session_id, preset, model,"
           " prompt_tokens, completion_tokens, total_tokens, cost_usd, created_at)"
           " VALUES (?,?,?,?,?,?,?,?)",
           (rows[0][0], "preset", "model", 10, 5, 15, None, now))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");

const listBefore = run(["sessions"]);
const stats = run(["sessions", "stats"]);
show("boc sessions stats", stats);

// Read-only: the library is exactly as it was.
if (run(["sessions"]) !== listBefore) {
  console.error("stats changed the session list -- refusing to render");
  process.exit(1);
}

// JSON buckets must match the fixture exactly.
const parsed = JSON.parse(run(["sessions", "stats", "--json"]));
const shape = (buckets) => buckets.map(
  (b) => [b.days, b.sessions, b.messages, b.worktree_bound]);
const expect = (label, got, want) => {
  if (JSON.stringify(got) !== JSON.stringify(want)) {
    console.error(`${label}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
    process.exit(1);
  }
};
expect("totals",
  [parsed.total, parsed.active, parsed.pinned, parsed.archived,
   parsed.worktree_bound, parsed.messages, parsed.empty_sessions],
  [7, 5, 1, 2, 1, 9, 1]);
expect("stale buckets", shape(parsed.stale),
  [[30, 2, 4, 1], [90, 1, 3, 1], [180, 1, 3, 1]]);
expect("archived buckets", shape(parsed.archived_age),
  [[30, 2, 2, 0], [90, 1, 1, 0], [180, 1, 1, 0]]);
expect("largest first", parsed.largest[0].title, "Worktree spike");

// Cross-check: the >=30 stale bucket is the archive-stale dry
// run's candidate set — plain one listed, worktree one skipped,
// pinned/recent/archived nowhere in it.
const dry = run(["sessions", "archive-stale", "--inactive-days", "30"]);
show("boc sessions archive-stale --inactive-days 30   # dry run: same candidates the bucket counted", dry);
for (const needle of ["Stale experiment", "Worktree spike"]) {
  if (!dry.includes(needle)) {
    console.error(`dry run is missing ${needle} -- refusing to render`);
    console.error(dry);
    process.exit(1);
  }
}
for (const absent of ["Pinned reference", "Current work", "Archived long ago"]) {
  if (dry.includes(absent)) {
    console.error(`dry run wrongly lists ${absent} -- refusing to render`);
    console.error(dry);
    process.exit(1);
  }
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["7 total (5 active, 1 pinned, 2 archived",
                      "not the database file size",
                      ">= 30 days: 2 session(s), 4 message(s) (1 worktree-bound",
                      "read-only — nothing was changed",
                      "dry run: nothing was archived"]) {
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
</style><main><h1>Session library stats</h1>
<p>Real CLI output against a throwaway fixture. Read-only overview for picking cleanup thresholds: cumulative 30/90/180-day buckets in the exact archive-stale/prune candidate shapes (pinned never counts, the worktree-bound share is shown because bulk operations skip it by default), stored payload bytes labelled as message JSON — not the database file size — and the largest sessions. The dry run below lists the same candidates the &gt;=30 bucket counted.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "stats.html");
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

const out = join(root, "docs", "screenshots", "stats.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,900",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/stats.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
