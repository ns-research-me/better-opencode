#!/usr/bin/env node
/* Regenerate docs/screenshots/export-import.png from REAL
 * `boc sessions export` / `boc sessions import` output against a
 * throwaway fixture sessions DB (not DEMO UI data, not the
 * developer's real config: XDG_CONFIG_HOME points at the fixture).
 * The fixture session is seeded directly into the SQLite file the
 * CLI itself created, then exported to JSON, re-imported, and
 * listed — the round trip the screenshot claims is the round trip
 * that ran, and its key lines are asserted before rendering.
 * Usage: node scripts/screenshot-export.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-export-shot-"));
const configHome = join(fixture, "config");
const configDir = join(configHome, "better-opencode");
mkdirSync(configDir, { recursive: true });
const env = { ...process.env, XDG_CONFIG_HOME: configHome };
const run = (args) => execFileSync(boc, args, { encoding: "utf8", env });

// Let the CLI create the schema, then seed one fixture session.
run(["sessions"]);
const seed = `
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
sid = "12345678-1234-1234-1234-123456789abc"
db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at) VALUES (?,?,?,?,?,?,?)",
  (sid, "Fix the parser", "/tmp/fixture-proj", None, None, 1700000000000, 1700000060000))
msgs = [
  {"role": "system", "content": "fixture system prompt"},
  {"role": "user", "content": "why does the parser drop the last token?"},
  {"role": "assistant", "content": "The lexer stops one byte early; fixing the bound."},
]
for m in msgs:
    db.execute("INSERT INTO messages (session_id, payload, created_at) VALUES (?,?,?)",
               (sid, json.dumps(m), 1700000060000))
db.execute("INSERT INTO session_summaries VALUES (?,?,?,?,?)",
  (sid, "## Goal\\nFix the parser bound.", "inferway/qwen/summary-model", 3, 1700000060000))
db.execute("INSERT INTO session_todos VALUES (?,?,?)",
  (sid, json.dumps([{"id": "todo-1", "content": "fix the parser bound",
                     "status": "in_progress", "priority": "high"}]), 1700000060000))
db.commit()
`;
execFileSync("python3", ["-c", seed, join(configDir, "sessions.db")], { encoding: "utf8" });

const backup = join(fixture, "fix-the-parser.json");
const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc sessions export 12345678 --format json --out fix-the-parser.json",
  run(["sessions", "export", "12345678", "--format", "json", "--out", backup]));
show("boc sessions import fix-the-parser.json",
  run(["sessions", "import", backup]));
show("boc sessions", run(["sessions"]));
const shown = lines.join("\n").split(fixture).join("<fixture>");

for (const needle of ["exported 12345678", "messages: 3", "imported ->",
                      "Fix the parser (imported)", "1 system message(s) were dropped",
                      "project binding", "was not kept",
                      "summary:  included", "summary:  restored"]) {
  if (!shown.includes(needle)) {
    console.error(`export/import output is missing ${JSON.stringify(needle)} -- refusing to render`);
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
</style><main><h1>Session export / import (backup &amp; restore)</h1>
<p>Real CLI output against a throwaway fixture sessions DB. The stored session summary travels in the export and is restored on import (round 271); import drops system messages and the project binding unless --keep-project; usage is never fabricated.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "export-import.html");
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

const out = join(root, "docs", "screenshots", "export-import.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,640",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (" + size + " bytes)");
console.log("ok   docs/screenshots/export-import.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
