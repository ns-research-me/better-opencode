#!/usr/bin/env node
/* Regenerate docs/screenshots/sessions-db.png from REAL CLI output
 * against a throwaway fixture (XDG_CONFIG_HOME / XDG_DATA_HOME point
 * at the fixture; the developer's real sessions are never read or
 * written). The fixture seeds a sessions database at the OLD
 * desktop-shell location (data dir) holding one session, then the
 * flow shown is the flow that ran: `boc doctor` reports the pending
 * move without moving anything, `boc sessions` migrates the file to
 * the shared config-dir location and lists the app's session, and
 * `boc doctor` then reports it ok. Key lines and the file locations
 * are asserted before rendering.
 * Usage: node scripts/screenshot-sessions-db.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-sessions-db-shot-"));
const legacyDb = join(fixture, "data", "better-opencode", "sessions.db");
const canonicalDb = join(fixture, "config", "better-opencode", "sessions.db");
mkdirSync(dirname(legacyDb), { recursive: true });
/* Seed the legacy database the way the pre-round-25 shell left it:
 * a real SQLite file with one session in it. */
execFileSync("python3", ["-c", `
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
c.execute("CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT NOT NULL, "
          "project_path TEXT, worktree_repo TEXT, worktree_branch TEXT, "
          "created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL)")
c.execute("INSERT INTO sessions VALUES ('legacy-session-1', "
          "'Created in the desktop app', NULL, NULL, NULL, "
          "1700000000000, 1700000000000)")
c.commit(); c.close()
`, legacyDb]);

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  XDG_DATA_HOME: join(fixture, "data"),
};
/* Doctor's sessions-db lines only, via the exact pipeline shown. */
const doctorLines = () => execFileSync("sh", ["-c",
  `"${boc}" doctor "${fixture}" | grep -A1 'Sessions database'`],
  { encoding: "utf8", env });
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");

show("boc doctor . | grep -A1 'Sessions database'", doctorLines());
if (!existsSync(legacyDb) || existsSync(canonicalDb)) {
  console.error("doctor moved something -- refusing to render");
  process.exit(1);
}
show("boc sessions", run(["sessions"]));
if (existsSync(legacyDb) || !existsSync(canonicalDb)) {
  console.error("migration did not move the database -- refusing to render");
  process.exit(1);
}
show("boc doctor . | grep -A1 'Sessions database'", doctorLines());

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["still at the old desktop-shell location",
                      "note: moved the sessions database",
                      "Created in the desktop app",
                      "[ok  ] Sessions database: integrity ok, 1 session(s)"]) {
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
</style><main><h1>One shared sessions database (app + CLI)</h1>
<p>Real CLI output against a throwaway fixture. The database starts at the old desktop-shell location; doctor reports the pending move without touching it, boc sessions moves it to the shared config-dir file and lists the app's session, doctor then reports ok.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "sessions-db.html");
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

const out = join(root, "docs", "screenshots", "sessions-db.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,700",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/sessions-db.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
