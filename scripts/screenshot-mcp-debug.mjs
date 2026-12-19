#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-debug.png from REAL
 * `boc` output against a throwaway fixture
 * (XDG_CONFIG_HOME in a temp dir; the developer's
 * real config is never read or written, no server is
 * contacted or spawned, and no OAuth flow starts).
 * Round 360: `boc mcp debug docs` names the OAuth
 * server's verdict with sign-in presence only (an
 * unreadable keyring is unknown, never absent);
 * `boc mcp debug keyed` names the oauth:false server
 * ready via its Authorization header; `boc mcp debug
 * broken` names the problem entry (exit 1). Fixture
 * secret values are asserted absent before rendering.
 * Usage: node scripts/screenshot-mcp-debug.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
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

const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-debug-shot-"));
const repo = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(repo, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(configDir, "mcp.json"), JSON.stringify({
  mcpServers: {
    docs: { type: "streamable-http", url: "https://mcp.example/docs", auth: "oauth" },
    keyed: {
      type: "streamable-http", url: "https://mcp.example/keyed", oauth: false,
      headers: { Authorization: "Bearer <redacted>" },
    },
    broken: { type: "streamable-http" },
  },
}, null, 2) + "\n");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
};
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;

const run = (argv) => {
  const res = spawnSync(boc, argv,
    { env, encoding: "utf8", cwd: repo, timeout: 60000 });
  return { status: res.status, out: (res.stdout || "") + (res.stderr || "") };
};
const docs = run(["mcp", "debug", "docs"]);
const keyed = run(["mcp", "debug", "keyed"]);
const broken = run(["mcp", "debug", "broken"]);
const shown = [
  "$ boc mcp debug docs   # fixture: OAuth server, offline diagnostics",
  docs.out.trimEnd(),
  "",
  "$ boc mcp debug keyed   # oauth:false + Authorization header",
  keyed.out.trimEnd(),
  "",
  "$ boc mcp debug broken   # problem entry, exit 1",
  broken.out.trimEnd(),
].join("\n").split(fixture).join("<fixture>");

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(docs.status === 0, "docs exits 0");
expect(shown.includes("mcp debug docs"), "docs debug shown");
expect(shown.includes("verdict:"), "verdict named");
expect(shown.includes("unknown, not absent") ||
  shown.includes("not signed in") || shown.includes("signed in"),
  "sign-in presence named honestly");
expect(keyed.status === 0, "keyed exits 0");
expect(shown.includes("verdict: ready_to_check"), "keyed ready via header");
expect(shown.includes("Authorization header configured"), "header named");
expect(broken.status === 1, "broken exits 1");
expect(shown.includes("verdict: problem"), "broken problem named");
expect(shown.includes("remote server has no url"), "problem reason named");
expect(shown.includes("nothing was contacted or spawned"),
  "offline stated");
expect(!shown.includes("fixture-header-secret-not-real"),
  "header value never echoed");
expect(!shown.includes(fixture), "fixture path never echoed");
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
</style><main><h1>mcp debug — offline OAuth/connection diagnostics</h1>
<p>Real CLI output against a throwaway fixture (round 360): boc mcp debug names one installed server's verdict (problem / disabled / needs_sign_in / sign_in_unknown / ready_to_check), entry state, structural problem, sign-in presence and next steps. Nothing was contacted or spawned, no OAuth flow was started, and env/header/arg values are never shown; exit 1 only on a problem entry.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "mcp-debug.html");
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

const out = join(root, "docs", "screenshots", "mcp-debug.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/mcp-debug.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
