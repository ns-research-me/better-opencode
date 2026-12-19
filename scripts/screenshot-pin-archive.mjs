#!/usr/bin/env node
/* Regenerate docs/screenshots/pin-archive-cli.png from REAL
 * `boc sessions pin/archive` output against a throwaway fixture
 * config (the developer's real sessions are never read or
 * written). Three fixture sessions are seeded into the SQLite
 * file the CLI itself created; the oldest is pinned (jumps to
 * the top), another archived (lists last, still searchable),
 * and the --pinned/--archived filters are shown. Ordering and
 * markers are asserted before rendering.
 * Usage: node scripts/screenshot-pin-archive.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-pin-shot-"));
const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

// Let the CLI create the schema, then seed three fixture sessions
// (alpha newest, gamma oldest).
run(["sessions"]);
execFileSync("python3", ["-c", `
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
rows = [
  ("11111111-1111-1111-1111-111111111111", "Fix the parser", 1700000300000,
   [{"role": "user", "content": "why does the parser drop the last token?"}]),
  ("22222222-2222-2222-2222-222222222222", "Old experiment", 1700000200000,
   [{"role": "user", "content": "try the other lexer approach"}]),
  ("33333333-3333-3333-3333-333333333333", "Release checklist", 1700000100000,
   [{"role": "user", "content": "what is left before a first release?"}]),
]
for sid, title, updated, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
               " worktree_branch, created_at, updated_at) VALUES (?,?,NULL,NULL,NULL,?,?)",
               (sid, title, updated, updated))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at) VALUES (?,?,?)",
                   (sid, json.dumps(m), updated))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");

show("boc sessions pin 33333333      # the oldest session, by id prefix",
  run(["sessions", "pin", "33333333"]));
show("boc sessions archive 22222222",
  run(["sessions", "archive", "22222222"]));
const listing = run(["sessions"]);
show("boc sessions                   # pinned first, archived last", listing);
show("boc sessions --archived", run(["sessions", "--archived"]));
show("boc sessions search lexer      # archived is still searchable",
  run(["sessions", "search", "lexer"]));

const order = ["Release checklist", "Fix the parser", "Old experiment"]
  .map((t) => listing.indexOf(t));
if (!(order[0] >= 0 && order[0] < order[1] && order[1] < order[2])) {
  console.error("listing order is not pinned/active/archived -- refusing to render");
  console.error(listing);
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["[pinned]", "[archived]", "nothing was deleted",
                      "Old experiment [archived]"]) {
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
</style><main><h1>Pin and archive sessions</h1>
<p>Real CLI output against a throwaway fixture. Pinned sessions list first, archived last; archiving deletes nothing — search and backups still include archived sessions, and a session is never both pinned and archived.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "pin-archive.html");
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

const out = join(root, "docs", "screenshots", "pin-archive-cli.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,980",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/pin-archive-cli.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
