#!/usr/bin/env node
/* Regenerate docs/screenshots/session-verbs-json.png from REAL
 * `boc sessions` verb output against a throwaway fixture
 * config (the developer's real sessions are never read or
 * written). Round 46: pin/unpin/archive/unarchive, rename,
 * fork, export, import, backup and restore were the last CLI
 * surfaces with no --json report, and repeats silently won:
 * a second --format/--out/--upto overwrote the first, and
 * `export --out --force` took the flag as a path. Now each
 * parses strictly and speaks --json (export's is a report
 * about the file written, so it needs --out — stdout is the
 * export itself); --json inside a rename/fork title stays
 * title text. Shapes and no-write refusals asserted.
 * Usage: node scripts/screenshot-session-verbs-json.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-verbs-json-shot-"));
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
const lines = [];
const run = (label, args, expectFail, show = true) => {
  const r = spawnSync(boc, args, { env, encoding: "utf8", cwd: fixture });
  const out = ((r.stdout || "") + (r.stderr || "")).trim();
  if (show) lines.push(`$ boc ${args.map((a) => (a.includes(" ") ? JSON.stringify(a) : a)).join(" ")}`, out, `[exit ${r.status}]`, "");
  if (expectFail && r.status === 0) throw new Error(`${label}: expected refusal, got exit 0`);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: expected success, got ${r.status}: ${out}`);
  return { out, stdout: r.stdout || "" };
};

run("seed-schema", ["sessions"], false, false);
execFileSync("python3", ["-c", `
import json, sqlite3, sys, time
db = sqlite3.connect(sys.argv[1]); now = int(time.time() * 1000)
db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo, worktree_branch,"
           " created_at, updated_at, pinned_at, archived_at) VALUES (?,?,?,?,?,?,?,?,?)",
           ("11111111-1111-1111-1111-111111111111", "Fix the parser", "/tmp/proj", None, None,
            now - 86400000, now - 3600000, None, None))
for m in [{"role": "user", "content": "why does the parser drop the last token?"},
          {"role": "assistant", "content": "The lexer stops one byte early."}]:
    db.execute("INSERT INTO messages (session_id, payload, created_at) VALUES (?,?,?)",
               ("11111111-1111-1111-1111-111111111111", json.dumps(m), now))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const pin = JSON.parse(run("pin-json", ["sessions", "pin", "11111111", "--json"]).stdout);
if (pin.action !== "pin" || pin.session.state !== "pinned" || pin.session.messages !== 2 || pin.deleted !== false)
  throw new Error("pin --json shape wrong");
const rename = JSON.parse(run("rename-json",
  ["sessions", "rename", "--json", "11111111", "Fix", "the", "--json", "flag"]).stdout);
if (rename.renamed !== true || rename.previous_title !== "Fix the parser"
    || rename.session.title !== "Fix the --json flag")
  throw new Error("rename --json shape/title wrong: " + JSON.stringify(rename));
const fork = JSON.parse(run("fork-json",
  ["sessions", "fork", "11111111", "--json", "--title", "branch", "--json"]).stdout);
if (fork.action !== "fork" || fork.usage_copied !== false
    || fork.session.title !== "branch --json" || fork.session.state !== "active")
  throw new Error("fork --json shape/title wrong: " + JSON.stringify(fork));

/* Refusals write nothing: no --force file, export untouched. */
run("export-flag-as-out", ["sessions", "export", "11111111", "--out", "--force"], true);
if (existsSync(join(fixture, "--force"))) throw new Error("refused export wrote a file named --force");
run("export-json-stdout", ["sessions", "export", "11111111", "--json"], true);
run("backup-out-twice", ["sessions", "backup", "--out", "a", "--out", "b"], true);
if (existsSync(join(fixture, "a")) || existsSync(join(fixture, "b")))
  throw new Error("refused backup wrote a folder");
lines.push("(asserted: refusals wrote no --force file and no backup folder)", "");

const exp = JSON.parse(run("export-json",
  ["sessions", "export", "11111111", "--format", "json", "--out", "parser.json", "--json"]).stdout);
if (exp.action !== "export" || exp.format !== "json" || exp.messages !== 2 || exp.bytes < 100)
  throw new Error("export --json shape wrong");
const imp = JSON.parse(run("import-json",
  ["sessions", "import", "parser.json", "--skip-duplicates", "--json"]).stdout);
if (imp.imported !== false || imp.skipped_duplicate !== true || !imp.existing.id)
  throw new Error("import --json skipped shape wrong: " + JSON.stringify(imp));
const backup = JSON.parse(run("backup-json",
  ["sessions", "backup", "--out", "backup", "--json"], false, false).stdout);
if (backup.action !== "backup" || backup.count !== 2 || !backup.sessions[0].sha256)
  throw new Error("backup --json shape wrong: " + JSON.stringify(backup));
const restore = JSON.parse(run("restore-json",
  ["sessions", "restore", "backup", "--skip-duplicates", "--json"]).stdout);
if (restore.action !== "restore" || restore.restored !== 0 || restore.skipped_duplicates.length !== 2)
  throw new Error("restore --json shape wrong: " + JSON.stringify(restore));
/* Silent: archive/unarchive/unpin JSON + plain text unchanged. */
const arch = JSON.parse(run("archive-json", ["sessions", "archive", "11111111", "--json"], false, false).stdout);
if (arch.session.state !== "archived") throw new Error("archive --json state wrong");
run("unarchive-text", ["sessions", "unarchive", "11111111"], false, false);

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ['"action": "pin"', '"state": "pinned"', "Fix the --json flag",
                      "branch --json", "--out=<value>", "needs --out <path>",
                      "--out given twice", '"skipped_duplicate": true',
                      '"restored": 0']) {
  if (!shown.includes(needle)) { console.error(`missing ${JSON.stringify(needle)}\n${shown}`); process.exit(1); }
}
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Session verbs as JSON, strict args (boc sessions)</h1>
<p>Real CLI output against a throwaway fixture config: pin/rename/fork/export/import/backup/restore had no --json report and repeats silently won — a second --out overwrote the first, export --out --force took the flag as a path. Now each parses strictly and speaks --json; --json inside a title stays title text, and export --json needs --out because stdout is the export.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "session-verbs-json.html");
writeFileSync(page, html);
const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base).filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells, "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "session-verbs-json.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,3650",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/session-verbs-json.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
