#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-auth.png from REAL
 * `boc` output against a throwaway fixture
 * (XDG_CONFIG_HOME in a temp dir; the developer's
 * real config is never read or written, no server is
 * contacted, and logout is previewed only — no
 * keyring entry is created or deleted). Round 358:
 * `boc mcp auth list --all` names the OAuth-capable
 * server with sign-in presence only (an unreadable
 * keyring is unknown, never absent), the oauth:false
 * server with its Authorization header named, and
 * the stdio server as no-OAuth; `boc mcp logout
 * keyed` previews deleting only the stored sign-in
 * while naming the header that would still
 * authenticate it. Fixture secret values are
 * asserted absent before anything renders.
 * Usage: node scripts/screenshot-mcp-auth.mjs */
import { execFileSync } from "node:child_process";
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

const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-auth-shot-"));
const repo = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(repo, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(configDir, "mcp.json"), JSON.stringify({
  mcpServers: {
    docs: { type: "streamable-http", url: "https://mcp.example/docs", auth: "oauth" },
    keyed: {
      type: "streamable-http", url: "https://mcp.example/keyed", oauth: false,
      headers: { Authorization: "Bearer fixture-header-secret-not-real" },
    },
    local: { type: "stdio", command: "python3", args: ["server.py"] },
  },
}, null, 2) + "\n");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
};
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;

const run = (argv) => execFileSync(boc, argv,
  { env, encoding: "utf8", cwd: repo, timeout: 60000 });
const list = run(["mcp", "auth", "list", "--all"]);
const preview = run(["mcp", "logout", "keyed"]);
const shown = [
  "$ boc mcp auth list --all   # fixture: docs=OAuth, keyed=oauth:false+header, local=stdio",
  list.trimEnd(),
  "",
  "$ boc mcp logout keyed   # preview only; nothing deleted",
  preview.trimEnd(),
].join("\n").split(fixture).join("<fixture>");

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(shown.includes("docs"), "oauth server listed");
expect(shown.includes("OAuth off (oauth: false)"), "oauth:false named");
expect(shown.includes("Authorization header configured"), "header named");
expect(shown.includes("no OAuth sign-in"), "stdio named no-OAuth");
expect(shown.includes("logout preview for keyed"), "logout preview shown");
expect(shown.includes("authenticates without the sign-in"),
  "header named as surviving logout");
expect(shown.includes("nothing deleted yet"), "preview deletes nothing");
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
</style><main><h1>mcp auth list / logout — sign-in presence only</h1>
<p>Real CLI output against a throwaway fixture (round 358): boc mcp auth list names OAuth-capable installed servers and whether a sign-in is stored, with token values never shown and an unreadable keyring reported as unknown, never absent; --all also names non-OAuth servers. boc mcp logout previews deleting only the OS-keyring sign-in while naming an Authorization header that would still authenticate the server. Nothing was contacted; no keyring entry was created or deleted.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "mcp-auth.html");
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

const out = join(root, "docs", "screenshots", "mcp-auth.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1000",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/mcp-auth.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
