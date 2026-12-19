#!/usr/bin/env node
/* Regenerate docs/screenshots/export-sanitize.png from REAL
 * `boc sessions export --sanitize` output against a throwaway
 * fixture sessions DB (XDG_CONFIG_HOME in a temp dir; the
 * developer's real config is never read or written, nothing
 * is contacted). Round 359: the fixture title, project path,
 * prompt, answer, tool arguments/output, task and summary
 * are asserted absent from the sanitized Markdown and JSON,
 * the JSON report names sanitized/images_included honestly,
 * and importing the sanitized JSON refuses. Assertions run
 * before anything renders.
 * Usage: node scripts/screenshot-export-sanitize.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  const cargo = join(homedir(), ".cargo", "bin", "cargo");
  execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
    { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-export-sanitize-shot-"));
const configHome = join(fixture, "config");
const configDir = join(configHome, "better-opencode");
mkdirSync(configDir, { recursive: true });
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: configHome };
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;
const run = (args) => execFileSync(boc, args, { encoding: "utf8", env, cwd: fixture });
const runFail = (args) => {
  try { run(args); return ""; } catch (e) {
    return String(e.stdout || "") + String(e.stderr || "");
  }
};

run(["sessions"]);
const seed = `
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
sid = "12345678-1234-1234-1234-123456789abc"
db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at) VALUES (?,?,?,?,?,?,?)",
  (sid, "Fixture secret title", "/tmp/fixture-secret-proj", None, None, 1700000000000, 1700000060000))
msgs = [
  {"role": "user", "content": "fixture secret prompt"},
  {"role": "assistant", "content": "fixture secret answer",
   "tool_calls": [{"id": "call_1", "name": "bash",
                   "arguments": {"command": "cat fixture-secret-file"}}]},
  {"role": "tool", "content": "fixture secret output", "tool_call_id": "call_1"},
]
for m in msgs:
    db.execute("INSERT INTO messages (session_id, payload, created_at) VALUES (?,?,?)",
               (sid, json.dumps(m), 1700000060000))
db.execute("INSERT INTO session_summaries VALUES (?,?,?,?,?)",
  (sid, "fixture secret summary", "acme/model", 3, 1700000060000))
db.execute("INSERT INTO session_todos VALUES (?,?,?)",
  (sid, json.dumps([{"id": "todo-1", "content": "fixture secret task",
                     "status": "in_progress", "priority": "high"}]), 1700000060000))
db.commit()
`;
execFileSync("python3", ["-c", seed, join(configDir, "sessions.db")], { encoding: "utf8" });

const md = run(["sessions", "export", "12345678", "--sanitize"]);
const outJson = join(fixture, "sanitized.json");
const report = run(["sessions", "export", "12345678", "--sanitize",
  "--format", "json", "--out", outJson, "--json"]);
const jsonText = readFileSync(outJson, "utf8");
const refusal = runFail(["sessions", "import", outJson]).trim();
const shown = [
  "$ boc sessions export 12345678 --sanitize",
  md.trimEnd(),
  "",
  "$ boc sessions export 12345678 --sanitize --format json --out sanitized.json --json",
  report.trimEnd(),
  "",
  "$ boc sessions import sanitized.json",
  refusal,
].join("\n").split(fixture).join("<fixture>");

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
for (const secret of ["Fixture secret title", "fixture-secret-proj",
    "fixture secret prompt", "fixture secret answer",
    "fixture-secret-file", "fixture secret output",
    "fixture secret task", "fixture secret summary"]) {
  expect(!shown.includes(secret), `shown leaks ${secret}`);
  expect(!jsonText.includes(secret), `json leaks ${secret}`);
}
expect(shown.includes("# [redacted title]"), "title redacted");
expect(shown.includes("- Sanitized: yes"), "sanitized named");
expect(shown.includes("[redacted:"), "redaction markers shown");
expect(shown.includes("Tool call: bash"), "tool name kept");
expect(jsonText.includes('"sanitized": true'), "json marked sanitized");
expect(report.includes('"sanitized": true'), "report names sanitized");
expect(report.includes('"images_included": false'), "report images honest");
expect(refusal.includes("sanitized"), "import refuses sanitized");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  console.error(shown);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>sessions export --sanitize — structure only</h1>
<p>Real CLI output against a throwaway fixture (round 359): --sanitize redacts the title, project path, message/tool text and arguments, tasks and summary, keeping roles, tool names, counts and char lengths. The JSON form is marked sanitized and import refuses it. Fixture secrets were asserted absent before rendering; nothing was contacted.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "export-sanitize.html");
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

const out = join(root, "docs", "screenshots", "export-sanitize.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1750",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/export-sanitize.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
