#!/usr/bin/env node
/* Regenerate docs/screenshots/grep-tool.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 345: OpenCode `grep` tool — offered
 * beside `search`/`glob` in a dry-run
 * allowlist, its permission check names the
 * existing `search` gate, and project
 * tools:{grep:false} disables search, glob
 * and grep (the key aliased search before
 * grep existed, so narrowing it would
 * loosen). Nothing is contacted or stored.
 * Usage: node scripts/screenshot-grep-tool.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-grep-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(join(repo, "src"), { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
writeFileSync(join(globalDir, "opencode.json"), JSON.stringify({
  providers: {
    acme: {
      name: "Acme",
      package: "@opencode/ai/providers/openai-compatible",
      env: ["ACME_API_KEY"],
      settings: { baseURL: "https://llm.acme.example/v1" },
      models: { "acme-1": {} },
    },
  },
}) + "\n");
writeFileSync(join(repo, "src", "main.rs"), "fn main() {}\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
  ACME_API_KEY: "fixture-key-not-real",
};
delete env.OPENCODE_CONFIG;
const run = (args, expectFail = false) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if ((r.status === 0) === expectFail) {
    throw new Error(`boc ${args.join(" ")} status ${r.status}: ${r.stderr}`);
  }
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
const dryRun = run(["chat", "--dry-run", "--tools", "grep,glob,search", "acme", "acme-1", "find timeout handling"]);
show("boc chat --dry-run --tools grep,glob,search acme acme-1 \"find timeout handling\"   # grep is a real offered tool beside search/glob",
  dryRun.split("\n").filter((line) => line.startsWith("tools:") || line.startsWith("dry run")).join("\n"));
show("boc permissions check grep '^fn timeout'   # grep checks the existing search gate, pattern as resource",
  run(["permissions", "check", "grep", "^fn timeout"]));

/* Project tools:{grep:false} disables search,
 * glob and grep: the key aliased search before
 * grep existed. */
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  tools: { grep: false },
}) + "\n");
const disabled = run(["chat", "--dry-run", "acme", "acme-1", "hello"]);
show("boc chat --dry-run acme acme-1 hello   # project tools:{grep:false} disables search, glob AND grep",
  disabled.split("\n").filter((line) => line.startsWith("merged config:"))
    .map((line) => line.match(/tools \[[^\]]*\]/)?.[0] ?? line).join("\n"));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "tools: only grep, glob, search",
  "note: tool \"grep\" is stored as \"search\" (the gate name)",
  "allow \u2014 rule: allow search [default]",
  "tools [search=false (from project (opencode.json)), glob=false (from project (opencode.json)), grep=false (from project (opencode.json))]",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("fixture-key-not-real")) {
  console.error("value echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Grep tool (grep)</h1>
<p>Real CLI output against a throwaway fixture (round 345): OpenCode's read-only grep tool (regex pattern, literal/caseSensitive/include/path/limit, default 100 matching lines) is offered beside search/glob in plan mode and subagent children, its permission check names the existing search gate with the pattern as resource so a config that denied content search cannot be loosened, and project tools:{grep:false} disables search, glob and grep because the key aliased search before grep existed. Linear-time regex engine (no backtracking, no lookaround/backreferences), deterministic path/line order, no ripgrep engine, symlinks never followed, .git/build dirs and gitignored paths skipped; literal search is unchanged. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "grep-tool.html");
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

const out = join(root, "docs", "screenshots", "grep-tool.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1000",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/grep-tool.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
