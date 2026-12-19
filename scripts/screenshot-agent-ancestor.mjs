#!/usr/bin/env node
/* Regenerate docs/screenshots/agent-ancestor.png
 * from REAL `boc` output against a throwaway fixture
 * (the developer's real config/sessions are never
 * read or written).
 * Round 301: ancestor discovery — running boc from
 * a monorepo package (packages/web) finds the repo
 * root's .opencode agents/commands (git-bounded
 * chain, nearest wins: the package's shared agent
 * beats the repo's), listings show the real
 * ancestor source paths.
 * Usage: node scripts/screenshot-agent-ancestor.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-agent-ancestor-shot-"));
const repo = join(fixture, "repo");
const pkg = join(repo, "packages", "web");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(repo, ".git"), { recursive: true });
mkdirSync(join(repo, ".opencode", "agents"), { recursive: true });
mkdirSync(join(repo, ".opencode", "commands"), { recursive: true });
mkdirSync(join(pkg, ".opencode", "agents"), { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(repo, ".opencode", "agents", "repo-helper.md"),
  "---\ndescription: Repo helper from the git root\n" +
  "mode: all\n---\nHelp across the whole repo.\n");
writeFileSync(join(repo, ".opencode", "agents", "shared.md"),
  "---\ndescription: Repo shared (shadowed by package)\n---\nRepo.\n");
writeFileSync(join(pkg, ".opencode", "agents", "shared.md"),
  "---\ndescription: Package shared (nearest wins)\n---\nPackage.\n");
writeFileSync(join(repo, ".opencode", "commands", "repo-check.md"),
  "---\ndescription: Repo-wide check\n---\nCheck $ARGUMENTS.\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: pkg });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return r;
};

const list = run(["agents", "list"]);
const commands = run(["commands", "list"]);
const report = JSON.parse(run(["agents", "list", "--json"]).stdout);
const byName = Object.fromEntries(report.agents.map((a) => [a.name, a]));
const problems = [];
if (!byName["repo-helper"]?.source_path.endsWith(
    join("repo", ".opencode", "agents", "repo-helper.md"))) {
  problems.push("repo-helper loads from the ancestor with its real path");
}
if (byName["shared"]?.description !== "Package shared (nearest wins)") {
  problems.push("nearest shared agent wins over the ancestor one");
}
if (!commands.stdout.includes("repo-check")) {
  problems.push("ancestor command repo-check listed from the package");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const clean = (text) => text.split(fixture).join("<fixture>");
const shown = [
  "$ cd repo/packages/web && boc agents list   # repo root is two levels up",
  clean(list.stdout).trimEnd(),
  "",
  "$ boc commands list",
  clean(commands.stdout).trimEnd(),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Ancestor discovery (boc agents / commands)</h1>
<p>Real CLI output against a throwaway fixture, run from repo/packages/web. Round 301: the git root's .opencode agents and commands load (git-bounded ancestor chain), the package's shared agent beats the repo's (nearest wins), and listings show the real ancestor source paths. Ancestor agents stay project-layer, tighten-only.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "agent-ancestor.html");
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

const out = join(root, "docs", "screenshots", "agent-ancestor.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/agent-ancestor.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
