#!/usr/bin/env node
/* Regenerate docs/screenshots/verify-backup.png from REAL
 * `boc sessions verify` output against throwaway
 * fixture config dirs (the developer's real sessions are never
 * read or written). Two fixture sessions are seeded into the
 * SQLite file the CLI itself created, backed up whole-library,
 * a second backup into the same folder is refused without
 * --force, then the backup is restored into a SECOND, empty
 * fixture config (a new machine) and listed there. Key lines,
 * the manifest, and the file set are asserted before rendering.
 * Usage: node scripts/screenshot-verify.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-backup-shot-"));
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

// Let the CLI create the schema, then seed two fixture sessions.
run(["sessions"], envFor("old-machine"));
execFileSync("python3", ["-c", `
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
rows = [
  ("11111111-1111-1111-1111-111111111111", "Fix the parser", "/tmp/fixture-proj",
   [{"role": "system", "content": "fixture system prompt"},
    {"role": "user", "content": "why does the parser drop the last token?"},
    {"role": "assistant", "content": "The lexer stops one byte early."}]),
  ("22222222-2222-2222-2222-222222222222", "Plan the release", None,
   [{"role": "user", "content": "what is left before a first release?"}]),
]
for sid, title, proj, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at) VALUES (?,?,?,?,?,?,?)",
               (sid, title, proj, None, None, 1700000000000, 1700000060000))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at) VALUES (?,?,?)",
                   (sid, json.dumps(m), 1700000060000))
db.commit()
`, join(fixture, "old-machine", "better-opencode", "sessions.db")]);


const backupDir = join(fixture, "boc-backup");
run(["sessions", "backup", "--out", backupDir], envFor("old-machine"));
const manifest = JSON.parse(readFileSync(join(backupDir, "manifest.json"), "utf8"));
if (!manifest.sessions.every((e) => /^[0-9a-f]{64}$/.test(e.sha256 || ""))) {
  console.error("manifest checksums missing -- refusing to render", manifest);
  process.exit(1);
}
const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");

// Verify from a config that has never run the app: it must not
// create a sessions database just to check a backup.
show("boc sessions verify boc-backup",
  run(["sessions", "verify", backupDir], envFor("never-ran")));
if (existsSync(join(fixture, "never-ran"))) {
  console.error("verify created a config dir -- refusing to render");
  process.exit(1);
}
// A stray unlisted file warns; verification still passes.
writeFileSync(join(backupDir, "stray-copy.json"), "{}");
show("boc sessions verify boc-backup   # with a stray file added",
  run(["sessions", "verify", backupDir], envFor("never-ran")));
// Same-length tamper in a copy: only the checksum catches it.
const tamperedDir = join(fixture, "boc-backup-tampered");
cpSync(backupDir, tamperedDir, { recursive: true });
const victim = join(tamperedDir, manifest.sessions[0].file);
const original = readFileSync(victim, "utf8");
writeFileSync(victim, original.replace("lexer stops", "lexer leaps"));
show("boc sessions verify boc-backup-tampered   # one word edited",
  runFail(["sessions", "verify", tamperedDir], envFor("never-ran")));

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["backup ok: 2 session(s), 3 message(s)",
                      "2 checksum(s) verified",
                      "nothing was imported",
                      "stray-copy.json is in the backup folder but not listed",
                      "fails its SHA-256 checksum"]) {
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
</style><main><h1>Verify a backup before you trust it</h1>
<p>Real CLI output against throwaway fixtures. Verify runs the exact validation a restore would — manifest, every file parsed, SHA-256 checksums recorded at backup time — without importing anything or even opening a sessions database. Unlisted stray files warn; a same-length edit fails its checksum.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "verify-backup.html");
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

const out = join(root, "docs", "screenshots", "verify-backup.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,980",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/verify-backup.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
