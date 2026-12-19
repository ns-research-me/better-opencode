#!/usr/bin/env node
/* Regenerate docs/screenshots/compact.png from REAL
 * `boc sessions compact` output against a throwaway fixture
 * config (the developer's real sessions are never read or
 * written). Fixture: one small live session and one big session
 * archived 120 days ago. The big one is pruned for real, then
 * compact dry-runs (asserted to change nothing: identical
 * page/freelist accounting before and after), then
 * `compact --yes` rebuilds the file — asserted to reclaim
 * bytes, leave zero free pages, preserve the live session, and
 * remove the pruned session's marker bytes from the database
 * file and WAL.
 * Usage: node scripts/screenshot-compact.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-compact-shot-"));
const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};
const marker = "BOC-PRUNED-MARKER-9c41e2";

// Let the CLI create the schema, then seed the fixture sessions.
run(["sessions"]);
execFileSync("python3", ["-c", `
import json, sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
now = int(time.time() * 1000)
day = 86_400_000
keep = "11111111-1111-1111-1111-111111111111"
doomed = "22222222-2222-2222-2222-222222222222"
db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
           " worktree_branch, created_at, updated_at, pinned_at, archived_at)"
           " VALUES (?,?,?,?,?,?,?,?,?)",
           (keep, "Current work", None, None, None, now - 10 * day,
            now - 2 * day, None, None))
db.execute("INSERT INTO messages (session_id, payload, created_at) VALUES (?,?,?)",
           (keep, json.dumps({"role": "user", "content": "keep this one"}),
            now - 2 * day))
db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
           " worktree_branch, created_at, updated_at, pinned_at, archived_at)"
           " VALUES (?,?,?,?,?,?,?,?,?)",
           (doomed, "Archived long ago (big)", None, None, None,
            now - 300 * day, now - 290 * day, None, now - 120 * day))
for _ in range(30):
    db.execute("INSERT INTO messages (session_id, payload, created_at)"
               " VALUES (?,?,?)",
               (doomed, json.dumps({"role": "user",
                                     "content": sys.argv[2] * 200}),
                now - 290 * day))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db"), marker]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
const fail = (msg) => { console.error(msg + " -- refusing to render"); process.exit(1); };

// Prune the archived session for real: rows go, pages stay.
show("boc sessions prune --older-than 30 --yes",
  run(["sessions", "prune", "--older-than", "30", "--yes"]));

// Dry run: reclaimable free pages, and it changes nothing.
const dryJson = JSON.parse(run(["sessions", "compact", "--json"]));
if (!dryJson.dry_run || dryJson.after !== null) fail("dry-run JSON shape wrong");
if (!(dryJson.before.reclaimable_bytes > 0)) {
  fail(`expected reclaimable free pages after prune, got ${JSON.stringify(dryJson.before)}`);
}
show("boc sessions compact   # dry run by default",
  run(["sessions", "compact"]));
const dryJson2 = JSON.parse(run(["sessions", "compact", "--json"]));
if (JSON.stringify(dryJson2.before) !== JSON.stringify(dryJson.before)) {
  fail("compact dry run changed the database accounting");
}

// The real rebuild (text run shown; JSON run after it proves
// the settled state: no free pages, live session preserved).
const yesText = run(["sessions", "compact", "--yes"]);
const reclaimed = /reclaimed (\d+) bytes/.exec(yesText);
if (!reclaimed || !(Number(reclaimed[1]) > 0)) {
  fail(`compact --yes reclaimed nothing:\n${yesText}`);
}
show("boc sessions compact --yes", yesText);
const yesJson = JSON.parse(run(["sessions", "compact", "--yes", "--json"]));
if (yesJson.dry_run || yesJson.after.freelist_count !== 0) {
  fail(`free pages remain after compact: ${JSON.stringify(yesJson)}`);
}
if (yesJson.sessions !== 1 || yesJson.messages !== 1 || !yesJson.integrity_ok) {
  fail(`live data not preserved: ${JSON.stringify(yesJson)}`);
}
show("boc sessions", run(["sessions"]));

// The pruned marker bytes are gone from the file and its WAL.
for (const suffix of ["", "-wal"]) {
  const file = join(fixture, "config", "better-opencode", "sessions.db" + suffix);
  if (existsSync(file) && readFileSync(file).includes(marker)) {
    fail(`pruned content survived compact in ${file}`);
  }
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["pruned 1 session(s)",
                      "dry run: nothing was compacted",
                      "still hold deleted/pruned content",
                      "no session was deleted",
                      "integrity check ok",
                      "Current work"]) {
  if (!shown.includes(needle)) fail(`output is missing ${JSON.stringify(needle)}\n${shown}`);
}
// The final `boc sessions` listing (after the last $ prompt)
// holds only the live session.
const listing = shown.split("$ boc sessions\n").at(-1);
if (listing.includes("Archived long ago")) fail("pruned session still listed as live");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Compact the sessions database</h1>
<p>Real CLI output against a throwaway fixture. Pruning deletes rows but frees pages inside sessions.db without shrinking it — deleted content lingers in those free pages and the WAL. <b>boc sessions compact</b> dry-runs by default (file size + reclaimable free-page estimate, changes nothing); <b>--yes</b> rebuilds the file from live data only (VACUUM + WAL checkpoint, integrity checked before and after), handing the space back. No session is deleted; backups and other copies are untouched. CLI-only for now.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "compact.html");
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

const out = join(root, "docs", "screenshots", "compact.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/compact.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
