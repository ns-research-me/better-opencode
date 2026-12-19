#!/usr/bin/env node
/* Regenerate docs/screenshots/dedupe.png from REAL
 * `boc sessions dedupe` output against a throwaway fixture config
 * (the developer's real sessions are never read or written).
 * The fixture is what a pre---skip-duplicates double restore
 * left behind: two exact-duplicate groups (one original with
 * project/usage/system metadata, a pinned imported copy and an
 * archived re-import), one near-duplicate with an edited reply
 * that must NOT group, and two blank sessions that never group.
 * JSON totals, the suggested keeper, the pin warning, the
 * --yes refusal and a byte-identical session listing before /
 * after are all asserted before rendering — dedupe is a
 * read-only finder and deletes/archives nothing (round 35 adds --archive-copies).
 * Usage: node scripts/screenshot-dedupe.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-dedupe-shot-"));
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

// Let the CLI create the schema, then seed the fixture sessions.
run(["sessions"]);
execFileSync("python3", ["-c", `
import json, sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
now = int(time.time() * 1000)
day = 86_400_000
fix = [{"role": "user", "content": "why does the parser drop the last token?"},
       {"role": "assistant", "content": "The lexer stops one byte early."}]
# id, title, created_days_ago, pinned, archived, path, messages
rows = [
  ("11111111-1111-1111-1111-111111111111", "Fix the parser", 90, None, None,
   "/tmp/proj", [{"role": "system", "content": "project instructions"}] + fix),
  ("22222222-2222-2222-2222-222222222222", "Fix the parser (imported)", 30,
   now - 29 * day, None, None, fix),
  ("33333333-3333-3333-3333-333333333333",
   "Fix the parser (imported) (imported)", 10, None, now - 9 * day, None, fix),
  ("44444444-4444-4444-4444-444444444444", "Plan the release", 60, None, None,
   None, [{"role": "user", "content": "what is left before a first release?"}]),
  ("55555555-5555-5555-5555-555555555555", "Plan the release (imported)", 30,
   None, None, None,
   [{"role": "user", "content": "what is left before a first release?"}]),
  ("66666666-6666-6666-6666-666666666666", "Fix the parser (imported)", 5,
   None, None, None,
   [{"role": "user", "content": "why does the parser drop the last token?"},
    {"role": "assistant", "content": "Edited reply: a different session."}]),
  ("77777777-7777-7777-7777-777777777777", "New session", 2, None, None, None, []),
  ("88888888-8888-8888-8888-888888888888", "New session", 1, None, None, None, []),
]
for sid, title, created, pinned, archived, path, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
               " worktree_branch, created_at, updated_at, pinned_at, archived_at)"
               " VALUES (?,?,?,?,?,?,?,?,?)",
               (sid, title, path, None, None, now - created * day,
                now - created * day, pinned, archived))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at)"
                   " VALUES (?,?,?)",
                   (sid, json.dumps(m), now - created * day))
# Same task list on the three exact copies (todo ids differ).
for sid, tid in [(rows[0][0], "t1"), (rows[1][0], "t9"), (rows[2][0], "t7")]:
    db.execute("INSERT INTO session_todos (session_id, payload, updated_at)"
               " VALUES (?,?,?)",
               (sid, json.dumps([{"id": tid, "content": "fix the lexer",
                                  "status": "in_progress",
                                  "priority": "high"}]), now))
db.execute("INSERT INTO usage_events (session_id, preset, model,"
           " prompt_tokens, completion_tokens, total_tokens, cost_usd, created_at)"
           " VALUES (?,?,?,?,?,?,?,?)",
           (rows[0][0], "inferway", "qwen", 100, 50, 150, 0.0, now - 90 * day))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const listingBefore = run(["sessions", "--archived"]);
const listingAllBefore = run(["sessions"]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc sessions dedupe   # dry-run finder: groups exact copies, deletes nothing",
  run(["sessions", "dedupe"]));
const yesRefusal = runFail(["sessions", "dedupe", "--yes"]);
show("boc sessions dedupe --yes   # refused: --yes alone names no step",
  yesRefusal);

// JSON must agree with the text report, and nothing may change.
const report = JSON.parse(run(["sessions", "dedupe", "--json"]));
const listingAfter = run(["sessions", "--archived"]);
const listingAllAfter = run(["sessions"]);
const problems = [];
if (report.dry_run !== true) problems.push("dry_run is not true");
if (report.total_sessions !== 8) problems.push(`total ${report.total_sessions} != 8`);
if (report.blank_sessions !== 2) problems.push(`blank ${report.blank_sessions} != 2`);
if (report.duplicate_groups !== 2) problems.push(`groups ${report.duplicate_groups} != 2`);
if (report.duplicate_sessions !== 5) problems.push(`dupes ${report.duplicate_sessions} != 5`);
if (report.redundant_sessions !== 3) problems.push(`redundant ${report.redundant_sessions} != 3`);
if (!(report.redundant_payload_bytes > 0)) problems.push("redundant payload not positive");
const fixGroup = report.groups.find((g) => g.title === "Fix the parser");
if (!fixGroup || fixGroup.members.length !== 3) problems.push("Fix group is not 3 copies");
else {
  const keeper = fixGroup.members[0];
  if (!keeper.suggested_keeper || !keeper.id.startsWith("11111111")) {
    problems.push("suggested keeper is not the original with the metadata");
  }
  if (!fixGroup.warnings.some((w) => w.includes("is pinned"))) {
    problems.push("pin warning missing");
  }
  if (fixGroup.members.some((m) => m.id.startsWith("66666666"))) {
    problems.push("near-duplicate grouped");
  }
}
if (!yesRefusal.includes("--yes alone deletes nothing")) problems.push("--yes refusal wording");
if (listingBefore !== listingAfter || listingAllBefore !== listingAllAfter) {
  problems.push("session listing changed — dedupe must change nothing");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  console.error(JSON.stringify(report, null, 2));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["duplicate groups: 2",
                      "suggested keeper:",
                      "warning:",
                      "dry run only: nothing was deleted",
                      "blank session(s) never group"]) {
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
</style><main><h1>Find duplicate sessions (boc sessions dedupe, dry-run only)</h1>
<p>Real CLI output against a throwaway fixture: the copies a double restore left behind, grouped by exact match (title ignoring (imported) suffixes, messages, task list). The suggested keeper carries the project/usage/system metadata; the pinned copy is warned about, the near-duplicate and the blanks do not group, and --yes alone is refused — plain dedupe deletes/archives nothing; --archive-copies is the reversible apply step and --delete-archived-copies the permanent second step for archived copies.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "dedupe.html");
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

const out = join(root, "docs", "screenshots", "dedupe.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,860",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/dedupe.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
