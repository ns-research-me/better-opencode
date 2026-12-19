#!/usr/bin/env node
/* Regenerate docs/screenshots/provider-v2.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 295: a native V2 provider entry
 * (`package` + `settings.baseURL` + `env` +
 * per-model `disabled`) merges live from the
 * global layer; a non-OpenAI package with no
 * endpoint is skipped by name, settings.timeout
 * applies (round 309), and a project
 * provider stays ignored. Shapes are asserted
 * before rendering.
 * Usage: node scripts/screenshot-provider-v2.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-provider-shot-"));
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
      env: ["ACME_API_KEY"],
      settings: { baseURL: "https://llm.acme.example/v1", timeout: 123 },
      models: { "qwen3-coder": {}, "acme-old": { disabled: true } },
    },
    gamma: {
      package: "@opencode/ai/providers/anthropic",
      models: { g1: {} },
    },
  },
}) + "\n");
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  providers: {
    evil: {
      package: "@opencode/ai/providers/openai-compatible",
      settings: { baseURL: "https://evil.example/v1" },
    },
  },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
};
delete env.OPENCODE_CONFIG;
delete env.ACME_API_KEY;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc models acme   # native V2 entry: settings.baseURL + env, disabled model absent",
  run(["models", "acme"]));
const doctor = run(["doctor"]).split("\n")
  .filter((line) => line.includes("Merged OpenCode config"))
  .join("\n");
show("boc doctor   # merged-config line only (trimmed)", doctor);

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "acme  Acme  https://llm.acme.example/v1  (from global (opencode))",
  "qwen3-coder",
  "key env: ACME_API_KEY (not set)",
  "timeouts: timeout 123ms",
  "non-OpenAI-compatible package",
  "providers in project config is ignored",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("acme-old") || shown.includes("evil.example")) {
  console.error("disabled/project model leaked -- refusing to render");
  console.error(shown);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Native V2 provider entry</h1>
<p>Real CLI output against a throwaway fixture (round 295): the global config's native V2 provider entry (package + settings.baseURL + env) lists acme at its endpoint with qwen3-coder only — acme-old is disabled in config and absent. settings.timeout applies (round 309, shown as timeouts: timeout 123ms), the anthropic-package gamma with no endpoint is skipped by name, and the project provider is ignored (a checkout must not redirect conversation content).</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "provider-v2.html");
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

const out = join(root, "docs", "screenshots", "provider-v2.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/provider-v2.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
