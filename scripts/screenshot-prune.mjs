#!/usr/bin/env node
/* Regenerate docs/screenshots/prune.png from REAL
 * `boc sessions prune` output against a throwaway fixture config
 * (the developer's real sessions are never read or written).
 * Four fixture sessions: archived 120 days ago (pruned), archived
 * 90 days ago but worktree-bound (skipped by default), archived
 * yesterday (too recent — age counts from archiving, not from its
 * ancient last message) and one active session. The dry run is
 * asserted to delete nothing before the --yes run is shown.
 * Usage: node scripts/screenshot-prune.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-prune-shot-"));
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
   now - 200 * day, now - 120 * day, None, None, None,
   ["try the other lexer approach", "it worked, mostly"]),
  ("22222222-2222-2222-2222-222222222222", "Worktree spike",
   now - 150 * day, now - 90 * day, "/wt/spike", "/repo", "boc/spike",
   ["spike the new parser in a worktree"]),
  ("33333333-3333-3333-3333-333333333333", "Archived yesterday",
   now - 300 * day, now - 1 * day, None, None, None,
   ["old chat, only just archived"]),
  ("44444444-4444-4444-4444-444444444444", "Current work",
   now - 10 * day, None, None, None, None,
   ["still going"]),
]
for sid, title, updated, archived, path, repo, branch, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
               " worktree_branch, created_at, updated_at, pinned_at, archived_at)"
               " VALUES (?,?,?,?,?,?,?,?,?)",
               (sid, title, path, repo, branch, updated, updated, None, archived))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at)"
                   " VALUES (?,?,?)",
                   (sid, json.dumps({"role": "user", "content": m}), updated))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");

const dry = run(["sessions", "prune", "--older-than", "30"]);
show("boc sessions prune --older-than 30        # dry run by default", dry);

// The dry run must have deleted nothing.
const afterDry = run(["sessions"]);
for (const title of ["Ancient experiment", "Worktree spike",
                     "Archived yesterday", "Current work"]) {
  if (!afterDry.includes(title)) {
    console.error(`dry run deleted ${JSON.stringify(title)} -- refusing to render`);
    console.error(afterDry);
    process.exit(1);
  }
}

const yes = run(["sessions", "prune", "--older-than", "30", "--yes"]);
show("boc sessions prune --older-than 30 --yes", yes);
const listing = run(["sessions"]);
show("boc sessions                              # old plain archived gone; the rest kept",
  listing);

if (listing.includes("Ancient experiment")) {
  console.error("--yes did not prune the old archived session -- refusing to render");
  console.error(listing);
  process.exit(1);
}
for (const title of ["Worktree spike", "Archived yesterday", "Current work"]) {
  if (!listing.includes(title)) {
    console.error(`prune wrongly removed ${JSON.stringify(title)} -- refusing to render`);
    console.error(listing);
    process.exit(1);
  }
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["dry run: nothing was deleted", "worktree-bound — kept",
                      "pruned 1 session(s), 2 message(s)"]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (dry.includes("Archived yesterday") || dry.includes("Current work")) {
  console.error("dry run listed a too-recent or active session -- refusing to render");
  console.error(dry);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Prune old archived sessions</h1>
<p>Real CLI output against a throwaway fixture. Dry run by default; age counts from when a session was archived, active/pinned sessions are never touched, and worktree-bound sessions are skipped unless explicitly included (even then only the session row goes — the checkout and branch stay).</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "prune.html");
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

const out = join(root, "docs", "screenshots", "prune.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,720",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/prune.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
