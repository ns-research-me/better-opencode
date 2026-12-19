#!/usr/bin/env node
/* Regenerate docs/screenshots/auth-list.png
 * from REAL `boc` output against a throwaway
 * fixture (XDG_CONFIG_HOME in a temp dir; the
 * developer's real config is never read or
 * written, and no keyring entry is created or
 * deleted — logout is previewed only). Round
 * 356: `boc auth list` lists authenticated
 * providers by key source (env, then OS
 * keyring, then literal config key; presence/
 * source only, values never shown), a disabled
 * provider is named as never contacted, and
 * `boc auth logout acme` previews deleting only
 * the keyring entry while naming the env key
 * that would still authenticate it. Fixture key
 * values are asserted absent from the output
 * before anything renders.
 * Usage: node scripts/screenshot-auth-list.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-auth-list-shot-"));
const repo = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(repo, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  providers: [
    {
      id: "acme", name: "Acme (fixture)",
      base_url: "https://acme.example/v1",
      api_key_env: "ACME_API_KEY", models: ["acme-1"],
    },
    {
      id: "beta", name: "Beta (fixture)",
      base_url: "https://beta.example/v1",
      api_key: "beta-literal-secret-not-real", models: ["beta-1"],
    },
    {
      id: "gamma", name: "Gamma (fixture)",
      base_url: "https://gamma.example/v1",
      api_key_env: "GAMMA_API_KEY", models: ["gamma-1"],
    },
  ],
  disabled_providers: ["beta"],
}, null, 2) + "\n");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "acme-env-secret-not-real",
};
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;
delete env.GAMMA_API_KEY; delete env.EXPERIENTIAL_LABS_API_KEY;

const run = (argv) => execFileSync(boc, argv,
  { env, encoding: "utf8", cwd: repo, timeout: 60000 });
const list = run(["auth", "list"]);
const preview = run(["auth", "logout", "acme"]);
const shown = [
  "$ boc auth list   # fixture config: acme key in env, beta literal key (disabled), gamma no key",
  list.trimEnd(),
  "",
  "$ boc auth logout acme   # preview only; nothing deleted",
  preview.trimEnd(),
].join("\n").split(fixture).join("<fixture>");

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(shown.includes("acme  Acme (fixture)  key: env ACME_API_KEY"),
  "acme listed by env source");
expect(shown.includes("beta  Beta (fixture)  key: literal key in config.json (disabled by config; never contacted)"),
  "beta listed by config source, disabled named");
expect(!shown.includes("gamma  Gamma"), "gamma without a key is not listed as authenticated");
expect(shown.includes("logout preview for acme"), "logout preview shown");
expect(shown.includes("stays authenticated via that source"),
  "env key named as surviving logout");
expect(shown.includes("nothing deleted yet"), "preview deletes nothing");
expect(!shown.includes("acme-env-secret-not-real"), "env key value never echoed");
expect(!shown.includes("beta-literal-secret-not-real"), "literal key value never echoed");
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
</style><main><h1>auth list / logout — key source only</h1>
<p>Real CLI output against a throwaway fixture (round 356): boc auth list names each authenticated provider's key source in resolution order (environment variable, then OS keyring, then literal config key) with values never shown, a disabled provider is named as never contacted, and boc auth logout previews deleting only the keyring entry while naming the env key that would still authenticate the provider. An unreadable keyring reports unknown, never absent. Nothing external was contacted; no keyring entry was created or deleted.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "auth-list.html");
writeFileSync(page, html);

const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(join(homedir(), ".cache", "ms-playwright"))
      .filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells,
  "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean)
  .find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }

const out = join(root, "docs", "screenshots", "auth-list.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1000",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/auth-list.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
