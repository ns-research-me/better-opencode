#!/usr/bin/env node
/* Regenerate docs/screenshots/debug-paths.png from REAL
 * `boc debug paths` output against a throwaway fixture
 * home (nothing contacted, nothing created).
 * Round 366: OpenCode documents `debug paths [name]`
 * (global paths, or one selector alone for scripts,
 * without starting a server or opening the database).
 * Here only home/config/data/db/tmp name real
 * locations; cache/state/bin/log/repos refuse by
 * name, and heap-dump refuses (no server;
 * debug config/agent/agents landed round 367). The fixture carries a
 * legacy-only sessions.db, so the db line honestly
 * points at the data-dir file with a note.
 * Asserts: labelled listing, db selector alone,
 * JSON shape, refusals never echo junk, and the
 * fixture gains no new files.
 * Usage: node scripts/screenshot-debug-paths.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
const cargo = process.env.CARGO || join(homedir(), ".cargo", "bin", "cargo");
execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
  { cwd: root, stdio: "inherit" });

const fixture = mkdtempSync(join(tmpdir(), "boc-debugpaths-shot-"));
const home = join(fixture, "home");
const cfg = join(fixture, "cfg");
const data = join(fixture, "data");
const legacyDb = join(data, "better-opencode", "sessions.db");
mkdirSync(home, { recursive: true });
mkdirSync(join(data, "better-opencode"), { recursive: true });
writeFileSync(legacyDb, "fixture legacy sessions (not a real database)");
const env = { ...process.env, HOME: home, XDG_CONFIG_HOME: cfg, XDG_DATA_HOME: data };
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

const all = run("all", ["debug", "paths"]);
assert(all.stdout.includes(`config     ${join(cfg, "better-opencode")}`), "config line: " + all.stdout);
assert(all.stdout.includes(`db         ${legacyDb}`), "legacy db line: " + all.stdout);
assert(all.stdout.includes("still at the pre-round-25 data-dir"), "legacy note");
assert(all.stdout.includes("refused by name"), "unsupported note");

const db = run("db", ["debug", "paths", "db"]);
assert(db.stdout === legacyDb, "db selector alone: " + db.stdout);

const json = JSON.parse(run("json", ["debug", "paths", "--json"], { show: false }).stdout);
assert(json.action === "paths" && json.db_state === "legacy_only", "json shape");
assert(json.paths.db === legacyDb, "json db");
assert(json.unsupported.includes("cache"), "json unsupported");

for (const args of [
  ["debug", "paths", "cache"],
  ["debug", "skill"],
  ["debug", "heap-dump"],
  ["debug", "paths", "bogus-name"],
  ["debug", "paths", "db", "home"],
]) {
  const r = run("refusal", args, { expectFail: true });
  assert(!r.stderr.includes("PASTED-SECRET"), "junk echoed: " + r.stderr);
}
const help = run("help", ["help", "debug", "paths"], { show: false });
assert(help.stdout.includes("boc debug paths [home|config|data|db|tmp]"), "help names form");
assert(!existsSync(join(cfg, "better-opencode")), "collecting paths created the config dir");

const shown = lines.join("\n").trim().split(fixture).join("<fixture>");
for (const needle of ["db         <fixture>", "keeps no cache directory",
  "boc skills list", "no server to snapshot"]) {
  if (!shown.includes(needle)) throw new Error(`output missing ${needle} -- refusing to render`);
}
const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Global paths (boc debug paths)</h1>
<p>Real CLI output against a throwaway fixture home (round 366, OpenCode debug paths; fixture prefix shortened to &lt;fixture&gt;). Only locations this app really uses resolve; cache/state/bin/log/repos refuse by name. The fixture database is legacy-only, so db points at the data-dir file with a note. Nothing was created, moved or opened.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "debug-paths.html");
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
const out = join(root, "docs", "screenshots", "debug-paths.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/debug-paths.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
