#!/usr/bin/env node
/* Regenerate docs/screenshots/sessions-list-limit.png from REAL
 * `boc sessions [list] --max-count/-n --format table|json`
 * output against a throwaway fixture library.
 * Round 364: OpenCode documents `session list
 * --max-count/-n --format table|json`; here `list` was
 * refused and no limit existed. The limit keeps the first
 * N of boc's own order (pinned first, recent, archived
 * last) after the filter.
 * Asserts: plain list unchanged; -n 2 keeps pinned+newest
 * and names the cut; --format json reports
 * max_count/total/truncated; plain --json has no limit
 * fields; --archived -n 1; junk/zero/duplicate/conflict
 * refusals never echo junk.
 * Usage: node scripts/screenshot-sessions-list-limit.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
const cargo = process.env.CARGO || join(homedir(), ".cargo", "bin", "cargo");
execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
  { cwd: root, stdio: "inherit" });

const fixture = mkdtempSync(join(tmpdir(), "boc-listlimit-shot-"));
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "cfg") };
const lines = [];
const run = (label, args, { expectFail = false, show = true } = {}) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: fixture });
  const out = (r.stdout || "").trimEnd();
  const err = (r.stderr || "").trimEnd();
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${err}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure, got: ${out}`);
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    if (out) lines.push(out);
    if (err) lines.push(err);
    lines.push(`[exit ${r.status}]`, "");
  }
  return { stdout: out, stderr: err, status: r.status };
};
const assert = (cond, msg) => { if (!cond) throw new Error(msg); };

run("seed schema", ["sessions"], { show: false });
execFileSync("python3", ["-c", `
import sqlite3, sys
db = sqlite3.connect(sys.argv[1])
rows = [
 ("aaaaaaaa-1111-1111-1111-111111111111","Pinned parser work",1700000000000,1700000100000,1700000200000,None),
 ("bbbbbbbb-2222-2222-2222-222222222222","Newest active session",1700000300000,1700000400000,None,None),
 ("cccccccc-3333-3333-3333-333333333333","Older active session",1700000000000,1700000050000,None,None),
 ("dddddddd-4444-4444-4444-444444444444","Archived cleanup",1700000000000,1700000010000,None,1700000500000),
]
db.executemany("INSERT INTO sessions (id,title,created_at,updated_at,pinned_at,archived_at) VALUES (?,?,?,?,?,?)", rows)
db.commit()
`, join(fixture, "cfg", "better-opencode", "sessions.db")]);

const plain = run("plain", ["sessions", "list"]);
assert(plain.stdout.split("\n").length === 4, "plain list shows all 4: " + plain.stdout);
assert(plain.stdout.indexOf("Pinned") < plain.stdout.indexOf("Newest"), "pinned first");
assert(plain.stdout.indexOf("Archived") > plain.stdout.indexOf("Older"), "archived last");

const limited = run("limit", ["sessions", "list", "-n", "2"]);
assert(limited.stdout.includes("Pinned parser work"), "pinned kept");
assert(limited.stdout.includes("Newest active"), "newest kept");
assert(!limited.stdout.includes("Older active"), "older cut");
assert(limited.stdout.includes("showing 2 of 4 sessions (--max-count 2)"), "cut named");

const json = run("json", ["sessions", "--max-count=2", "--format", "json"]);
const report = JSON.parse(json.stdout);
assert(report.count === 2 && report.total === 4 && report.truncated === true
  && report.max_count === 2, "json limit fields: " + json.stdout);
const plainJson = JSON.parse(run("plain json", ["sessions", "--json"], { show: false }).stdout);
assert(!("max_count" in plainJson) && plainJson.count === 4, "plain json unchanged");

const arch = run("archived", ["sessions", "--archived", "--max-count", "1", "--format", "table"]);
assert(arch.stdout.includes("Archived cleanup") && !arch.stdout.includes("showing"),
  "archived filter + limit: " + arch.stdout);

for (const args of [
  ["sessions", "list", "--max-count", "PASTED-SECRET"],
  ["sessions", "--max-count", "0"],
  ["sessions", "-n", "2", "--max-count", "3"],
  ["sessions", "--format", "table", "--json"],
]) {
  const r = run("refusal", args, { expectFail: true });
  assert(!r.stderr.includes("PASTED-SECRET"), "junk echoed: " + r.stderr);
}
const help = run("help", ["help", "sessions"], { show: false });
assert(help.stdout.includes("--max-count <n>"), "help names --max-count");

const shown = lines.join("\n").trim();
for (const needle of ["showing 2 of 4", '"truncated": true', "Archived cleanup",
  "--max-count must be at least 1"]) {
  if (!shown.includes(needle)) throw new Error(`output missing ${needle} -- refusing to render`);
}
const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Limit the session list (boc sessions list --max-count / --format)</h1>
<p>Real CLI output against a throwaway fixture library (round 364, OpenCode session list --max-count/--format). The limit keeps the first N of boc's own order — pinned first, then most recent, archived last — and names what was cut.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "sessions-list-limit.html");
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
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "sessions-list-limit.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2350",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/sessions-list-limit.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
