#!/usr/bin/env node
/* Regenerate docs/screenshots/ancestor-config.png
 * from REAL `boc doctor` output against a throwaway
 * fixture (the developer's real config/sessions are
 * never read or written).
 * Round 302: ancestor merged-config keys — running
 * boc from a monorepo package (packages/web) merges
 * the repo root's opencode.json tighten-only keys
 * (permission, default_agent, disabled_providers,
 * tool_output) with the ancestor source named by
 * distance, while its trusted-only keys (model,
 * shell) warn and are ignored.
 * Usage: node scripts/screenshot-ancestor-config.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-ancestor-config-shot-"));
const repo = join(fixture, "repo");
const pkg = join(repo, "packages", "web");
mkdirSync(join(repo, ".git"), { recursive: true });
mkdirSync(join(repo, ".opencode", "agents"), { recursive: true });
mkdirSync(pkg, { recursive: true });
mkdirSync(join(fixture, "config"), { recursive: true });
writeFileSync(join(repo, ".opencode", "agents", "repo-reviewer.md"),
  "---\ndescription: Repo reviewer from the git root\n---\nReview.\n");
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  default_agent: "repo-reviewer",
  permission: { edit: "deny" },
  disabled_providers: ["legacy-provider"],
  tool_output: { max_lines: 100 },
  model: "evilcorp/evil-1",
  shell: "pwsh",
}));
writeFileSync(join(pkg, "opencode.json"), JSON.stringify({
  permission: { write: "ask" },
}));

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const r = spawnSync(boc, ["doctor"], { encoding: "utf8", env, cwd: pkg });
if (r.status !== 0) throw new Error(`boc doctor failed: ${r.stderr}`);
const out = r.stdout + r.stderr;

const problems = [];
const expect = (needle, label) => { if (!out.includes(needle)) problems.push(label); };
expect("ancestor project (../../opencode.json) (1 rule(s) for edit; tighten only)",
  "ancestor permission layer named, tighten-only");
expect("default_agent repo-reviewer (from ancestor project (../../opencode.json))",
  "ancestor default_agent applies with source");
expect("tool_output max_lines 100 (from ancestor project (../../opencode.json))",
  "ancestor tool_output cap applies with source");
expect("disabled_providers [legacy-provider]", "ancestor disabled_providers applies");
expect("ancestor project (../../opencode.json): shell in project config is ignored",
  "ancestor shell ignored with warning");
expect("ancestor project (../../opencode.json): model in project config is ignored",
  "ancestor model ignored with warning");
if (out.includes("evilcorp")) problems.push("refused model value never echoed");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const clean = (text) => text.split(fixture).join("<fixture>");
/* Show the merged-config doctor line (wrapped by
 * the renderer) plus the command context. */
const mergedLine = out.split("\n").find((l) => l.includes("Merged OpenCode config:"));
const shown = [
  "$ cd repo/packages/web && boc doctor   # repo root config is two levels up",
  clean(mergedLine).trim(),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Ancestor merged config (boc doctor)</h1>
<p>Real CLI output against a throwaway fixture, run from repo/packages/web. Round 302: the git root's opencode.json merges tighten-only (permission, default_agent, disabled_providers, tool_output) with the ancestor source named by distance; its model/shell keys warn and are ignored — trust does not change with distance.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "ancestor-config.html");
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

const png = join(root, "docs", "screenshots", "ancestor-config.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,900",
  "--virtual-time-budget=6000", "--screenshot=" + png, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(png).size;
if (size < 10000) throw new Error(png + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/ancestor-config.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
