#!/usr/bin/env node
/* Regenerate docs/screenshots/provider-timeouts.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 309: provider timeouts merge from trusted
 * config — settings.timeout (600000) wins over
 * options.timeout, headerTimeout applies,
 * chunkTimeout:false is off, and beta's invalid
 * chunkTimeout warns by field name, value never
 * echoed. Shapes are asserted before rendering.
 * Usage: node scripts/screenshot-provider-timeouts.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-provider-timeouts-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
writeFileSync(join(globalDir, "opencode.json"), JSON.stringify({
  providers: {
    acme: {
      name: "Acme",
      package: "@opencode/ai/providers/openai-compatible",
      options: { timeout: 111111, headerTimeout: 300000 },
      settings: {
        baseURL: "https://llm.acme.example/v1",
        timeout: 600000, chunkTimeout: false,
      },
      models: { "qwen3-coder": {} },
    },
    beta: {
      name: "Beta",
      options: {
        baseURL: "https://llm.beta.example/v1",
        chunkTimeout: "sekrit-chunk-value",
      },
      models: { "beta-1": {} },
    },
  },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
};
delete env.OPENCODE_CONFIG;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc models acme   # settings.timeout wins over options; chunkTimeout off",
  run(["models", "acme"]));
const json = run(["models", "acme", "--json"])
  .split("\n")
  .filter((line) =>
    line.includes('"timeouts"') ||
    line.includes('"timeout"') ||
    line.includes('"headerTimeout"') ||
    line.includes('"chunkTimeout"') ||
    line.includes("chunkTimeout is not a usable timeout"))
  .join("\n");
show("boc models acme --json   # timeouts + invalid beta field warned, un-echoed (trimmed)", json);

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "acme  Acme  https://llm.acme.example/v1  (from global (opencode))",
  "timeouts: timeout 600000ms, headerTimeout 300000ms, chunkTimeout off",
  '"timeout": 600000',
  '"headerTimeout": 300000',
  '"chunkTimeout": false',
  "options.chunkTimeout is not a usable timeout",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("sekrit-chunk-value") ||
    shown.includes("settings.timeout is not applied")) {
  console.error("invalid value echoed or stale warning -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Provider timeouts</h1>
<p>Real CLI output against a throwaway fixture (round 309): the global config sets options.timeout 111111 + headerTimeout 300000 and settings.timeout 600000 + chunkTimeout false for acme — the V2 value wins, false is off — and an invalid chunkTimeout for beta, warned by field name with the value never echoed. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "provider-timeouts.html");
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

const out = join(root, "docs", "screenshots", "provider-timeouts.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/provider-timeouts.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
