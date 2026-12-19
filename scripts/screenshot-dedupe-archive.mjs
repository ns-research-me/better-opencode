#!/usr/bin/env node
/* Regenerate docs/screenshots/dedupe-archive.png from REAL
 * `boc sessions dedupe --archive-copies` output against a
 * throwaway fixture config (the developer's real sessions are
 * never read or written). Round 35: the reversible apply step
 * after the round-34 finder. The fixture has two exact-
 * duplicate groups: a plain copy and a second group's copy
 * archive, while a pinned copy (archiving would clear the
 * pin) and an already-archived copy are skipped with reasons;
 * keepers stay active, nothing is deleted, a re-run archives
 * nothing, and --yes alone is refused (deleting archived
 * copies is the separate round-36 step). Preview-changes-nothing, JSON
 * counts and the final listing are asserted before rendering.
 * Usage: node scripts/screenshot-dedupe-archive.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-dedupe-archive-shot-"));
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
  ("99999999-9999-9999-9999-999999999999", "Fix the parser (imported)", 8,
   None, None, None, fix),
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
for sid, tid in [(rows[0][0], "t1"), (rows[1][0], "t9"), (rows[2][0], "t7"), (rows[3][0], "t3")]:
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

const listingBefore = run(["sessions"]);
const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc sessions dedupe --archive-copies   # dry-run preview: archive redundant copies, delete nothing",
  run(["sessions", "dedupe", "--archive-copies"]));
const preview = JSON.parse(run(["sessions", "dedupe", "--archive-copies", "--json"]));
const listingAfterPreview = run(["sessions"]);
show("boc sessions dedupe --archive-copies --yes   # archives plain copies; pinned/already-archived skipped",
  run(["sessions", "dedupe", "--archive-copies", "--yes"]));
const applied = JSON.parse(run(["sessions", "dedupe", "--archive-copies", "--json"]));
show("boc sessions --archived   # copies archived (reversible), keepers still active, nothing deleted",
  run(["sessions", "--archived"]));
const yesRefusal = runFail(["sessions", "dedupe", "--yes"]);
show("boc sessions dedupe --yes   # refused: --yes alone names no step",
  yesRefusal);
const listingAfter = run(["sessions"]);

const problems = [];
if (listingBefore !== listingAfterPreview) problems.push("preview changed the listing");
if (preview.dry_run !== true || preview.action !== "archive-copies") problems.push("preview shape");
if (preview.total_sessions !== 9) problems.push(`total ${preview.total_sessions} != 9`);
if (preview.duplicate_groups !== 2) problems.push(`groups ${preview.duplicate_groups} != 2`);
if (preview.redundant_sessions !== 4) problems.push(`redundant ${preview.redundant_sessions} != 4`);
const wouldIds = preview.would_archive.map((c) => c.id.slice(0, 8)).sort();
if (JSON.stringify(wouldIds) !== JSON.stringify(["55555555", "99999999"])) {
  problems.push(`would_archive ${wouldIds} != plain copies`);
}
if (preview.archived.length !== 0) problems.push("preview archived something");
const skipReasons = Object.fromEntries(preview.skipped.map((c) => [c.id.slice(0, 8), c.reason]));
if (!String(skipReasons["22222222"]).includes("pinned")) problems.push("pinned skip reason");
if (!String(skipReasons["33333333"]).includes("already archived")) problems.push("archived skip reason");
// After --yes, a fresh preview archives nothing (idempotent):
// the two plain copies now skip as already archived.
if (applied.would_archive.length !== 0) problems.push("re-run would archive more");
if (applied.skipped.length !== 4) problems.push(`applied skipped ${applied.skipped.length} != 4`);
if (!yesRefusal.includes("--yes alone deletes nothing")) problems.push("--yes refusal wording");
// Nothing deleted: all 9 sessions still listed.
if (!listingAfter.includes("99999999") || !listingAfter.includes("11111111")) {
  problems.push("sessions missing after archive — something was deleted");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  console.error(JSON.stringify({ preview, applied }, null, 2));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["duplicate groups: 2",
                      "would archive: 2",
                      "archived: 2",
                      "skipped 22222222",
                      "pinned — archiving would clear the pin",
                      "nothing was deleted",
                      "--yes alone deletes nothing"]) {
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
</style><main><h1>Archive duplicate copies (boc sessions dedupe --archive-copies)</h1>
<p>Real CLI output against a throwaway fixture: preview archives nothing, --yes archives the two plain redundant copies (keepers untouched, reversible with unarchive), the pinned and already-archived copies are skipped with reasons, nothing is deleted, and --yes alone is refused (deleting archived copies is the separate --delete-archived-copies step).</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "dedupe-archive.html");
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

const out = join(root, "docs", "screenshots", "dedupe-archive.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1750",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/dedupe-archive.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
