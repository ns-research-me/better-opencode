#!/usr/bin/env node
/* Regenerate docs/screenshots/skip-duplicates.png from REAL
 * `boc sessions restore --skip-duplicates` output against
 * throwaway fixture config dirs (the developer's real sessions
 * are never read or written). A two-session-plus-blank backup
 * is restored into an empty fixture config, then restored
 * AGAIN with --skip-duplicates: the sessions with content are
 * skipped as exact duplicates (nothing stored), the blank one
 * imports again because blank sessions cannot be told apart.
 * Key lines and the final session count are asserted before
 * rendering. Usage: node scripts/screenshot-skip-duplicates.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-skipdup-shot-"));
const envFor = (name) => ({ ...process.env, XDG_CONFIG_HOME: join(fixture, name) });
const run = (args, env) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};
const runFail = (args, env) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status === 0) throw new Error(`boc ${args.join(" ")} unexpectedly succeeded`);
  return (r.stderr + r.stdout).trimEnd();
};


// Let the CLI create the schema, then seed fixture sessions:
// two with content, one blank.
run(["sessions"], envFor("old-machine"));
execFileSync("python3", ["-c", `
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
rows = [
  ("11111111-1111-1111-1111-111111111111", "Fix the parser",
   [{"role": "user", "content": "why does the parser drop the last token?"},
    {"role": "assistant", "content": "The lexer stops one byte early."}]),
  ("22222222-2222-2222-2222-222222222222", "Plan the release",
   [{"role": "user", "content": "what is left before a first release?"}]),
  ("33333333-3333-3333-3333-333333333333", "Blank", []),
]
for sid, title, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at) VALUES (?,?,?,?,?,?,?)",
               (sid, title, None, None, None, 1700000000000, 1700000060000))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at) VALUES (?,?,?)",
                   (sid, json.dumps(m), 1700000060000))
db.commit()
`, join(fixture, "old-machine", "better-opencode", "sessions.db")]);

const backupDir = join(fixture, "boc-backup");
const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");

show("boc sessions backup --out boc-backup",
  run(["sessions", "backup", "--out", backupDir], envFor("old-machine")));
show("boc sessions restore boc-backup --skip-duplicates   # new, empty config",
  run(["sessions", "restore", backupDir, "--skip-duplicates"], envFor("new-machine")));
show("boc sessions restore boc-backup --skip-duplicates   # same backup again",
  run(["sessions", "restore", backupDir, "--skip-duplicates"], envFor("new-machine")));
const listing = run(["sessions"], envFor("new-machine"));
show("boc sessions   # new machine: 3 restored + 1 blank re-import, no content duplicates",
  listing);
const listed = listing.split("\n").filter((l) => l.includes("(imported)")).length;
if (listed !== 4) {
  console.error(`expected 4 listed sessions, got ${listed} -- refusing to render`);
  console.error(listing);
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["backed up 3 session(s), 3 message(s)",
                      "restored 3 session(s), 3 message(s)",
                      "skipped duplicate of",
                      "restored 1 session(s), 0 message(s)",
                      "skipped:  2 exact duplicate(s)",
                      "blank sessions always import"]) {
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
</style><main><h1>Restore twice without duplicates (--skip-duplicates)</h1>
<p>Real CLI output against throwaway fixtures. Restoring the same backup a second time with --skip-duplicates skips the sessions whose title, messages and task list exactly match one already in the library — nothing is stored for those. The blank session imports again, honestly: blank sessions cannot be told apart, so they never count as duplicates.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "skip-duplicates.html");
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

const out = join(root, "docs", "screenshots", "skip-duplicates.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1080",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/skip-duplicates.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
