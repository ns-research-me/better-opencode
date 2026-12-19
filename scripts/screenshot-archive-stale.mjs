#!/usr/bin/env node
/* Regenerate docs/screenshots/archive-stale.png from REAL
 * `boc sessions archive-stale` output against a throwaway fixture
 * config (the developer's real sessions are never read or written).
 * Five fixture sessions: untouched for 120 days (archived by
 * --yes), untouched for 90 days but worktree-bound (skipped by
 * default), pinned and untouched for 200 days (never a candidate),
 * touched 2 days ago (too recent), and one archived 120 days ago
 * (already archived — only it is prune-eligible afterwards, which
 * proves the prune clock starts at archiving, not last activity).
 * The dry run is asserted to archive nothing before the --yes run
 * is shown. Usage: node scripts/screenshot-archive-stale.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-archive-stale-shot-"));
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
rows = [
  ("11111111-1111-1111-1111-111111111111", "Ancient experiment",
   now - 120 * day, None, None, None, None, None,
   ["try the other lexer approach", "it worked, mostly"]),
  ("22222222-2222-2222-2222-222222222222", "Worktree spike",
   now - 90 * day, None, None, "/wt/spike", "/repo", "boc/spike",
   ["spike the new parser in a worktree"]),
  ("33333333-3333-3333-3333-333333333333", "Pinned reference",
   now - 200 * day, now - 200 * day, None, None, None, None,
   ["keep this in front of me"]),
  ("44444444-4444-4444-4444-444444444444", "Current work",
   now - 2 * day, None, None, None, None, None,
   ["still going"]),
  ("55555555-5555-5555-5555-555555555555", "Archived long ago",
   now - 300 * day, None, now - 120 * day, None, None, None,
   ["done with this ages ago"]),
]
for sid, title, updated, pinned, archived, path, repo, branch, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
               " worktree_branch, created_at, updated_at, pinned_at, archived_at)"
               " VALUES (?,?,?,?,?,?,?,?,?)",
               (sid, title, path, repo, branch, updated, updated, pinned, archived))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at)"
                   " VALUES (?,?,?)",
                   (sid, json.dumps({"role": "user", "content": m}), updated))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");

const dry = run(["sessions", "archive-stale", "--inactive-days", "30"]);
show("boc sessions archive-stale --inactive-days 30        # dry run by default", dry);
if (dry.includes("Pinned reference") || dry.includes("Current work")
    || dry.includes("Archived long ago")) {
  console.error("dry run listed a pinned, recent or already-archived session -- refusing to render");
  console.error(dry);
  process.exit(1);
}

// The dry run must have archived nothing: only the pre-archived
// fixture session is archived.
const archivedAfterDry = run(["sessions", "--archived"]);
if (archivedAfterDry.includes("Ancient experiment")
    || !archivedAfterDry.includes("Archived long ago")) {
  console.error("dry run archived something -- refusing to render");
  console.error(archivedAfterDry);
  process.exit(1);
}

const yes = run(["sessions", "archive-stale", "--inactive-days", "30", "--yes"]);
show("boc sessions archive-stale --inactive-days 30 --yes", yes);
const listing = run(["sessions"]);
show("boc sessions                              # stale plain archived; the rest kept active",
  listing);
if (!listing.includes("Ancient experiment [archived]")) {
  console.error("--yes did not archive the stale session -- refusing to render");
  console.error(listing);
  process.exit(1);
}
for (const title of ["Worktree spike", "Pinned reference", "Current work"]) {
  if (!listing.includes(title) || listing.includes(`${title} [archived]`)) {
    console.error(`archive-stale wrongly archived ${JSON.stringify(title)} -- refusing to render`);
    console.error(listing);
    process.exit(1);
  }
}

// The prune clock starts at archiving: only the session archived
// 120 days ago is prune-eligible, not the one just archived after
// 120 inactive days.
const pruneDry = run(["sessions", "prune", "--older-than", "30"]);
show("boc sessions prune --older-than 30        # just-archived is NOT prune-eligible",
  pruneDry);
if (!pruneDry.includes("Archived long ago") || pruneDry.includes("Ancient experiment")) {
  console.error("prune clock did not start at archiving -- refusing to render");
  console.error(pruneDry);
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["dry run: nothing was archived", "worktree-bound — kept active",
                      "archived 1 session(s), 2 message(s)",
                      "prune clock starts now, at archiving"]) {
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
</style><main><h1>Archive stale sessions in bulk</h1>
<p>Real CLI output against a throwaway fixture. Dry run by default; inactivity counts from the last message, pinned/already-archived sessions are never touched, worktree-bound sessions are skipped unless explicitly included, and nothing is deleted — the prune clock starts at archiving, so the just-archived session is not prune-eligible.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "archive-stale.html");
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

const out = join(root, "docs", "screenshots", "archive-stale.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,900",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/archive-stale.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
