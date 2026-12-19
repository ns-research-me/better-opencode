#!/usr/bin/env node
/* Regenerate docs/screenshots/websearch-providers.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 343: the remaining documented OpenCode
 * websearch providers (firecrawl, parallel,
 * tinyfish, perplexity) apply from trusted
 * config with env-only keys; a project choice
 * is ignored, a pinned provider with no env
 * key refuses honestly, and claude-agent still
 * warns as not applied. Nothing is contacted
 * (no key is set) or stored.
 * Usage: node scripts/screenshot-websearch-providers.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-websearch-providers-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
const providerConfig = (provider) => JSON.stringify({
  websearch: { provider },
  providers: {
    acme: {
      name: "Acme",
      package: "@opencode/ai/providers/openai-compatible",
      env: ["ACME_API_KEY"],
      settings: { baseURL: "https://llm.acme.example/v1" },
      models: { "acme-1": {} },
    },
  },
}) + "\n";
/* Trusted global config selects Firecrawl; the
 * project checkout tries to switch the search
 * backend to Perplexity and must be ignored. */
writeFileSync(join(globalDir, "opencode.json"), providerConfig("firecrawl"));
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  websearch: { provider: "perplexity" },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
  ACME_API_KEY: "fixture-key-not-real",
};
delete env.OPENCODE_CONFIG;
for (const key of ["EXA_API_KEY", "TAVILY_API_KEY", "FIRECRAWL_API_KEY",
  "PARALLEL_API_KEY", "TINYFISH_API_KEY", "PERPLEXITY_API_KEY",
  "BOC_SEARXNG_URL"]) {
  delete env[key];
}
const run = (args, expectFail = false) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if ((r.status === 0) === expectFail) {
    throw new Error(`boc ${args.join(" ")} status ${r.status}: ${r.stderr}`);
  }
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
const dryRun = run(["chat", "--dry-run", "acme", "acme-1", "hello"]);
show("boc chat --dry-run acme acme-1 hello   # merged websearch provider firecrawl from the trusted layer; project perplexity ignored",
  dryRun.split("\n").filter((line) =>
    line.includes("merged config warning") || line.startsWith("merged config:")).join("\n"));
show("boc web search rust docs   # pinned firecrawl, no key in env: honest refusal, no silent fallback",
  run(["web", "search", "rust", "docs"], true));

/* TinyFish applies the same way; its REST docs
 * require X-API-Key, so no key refuses naming
 * TINYFISH_API_KEY. */
writeFileSync(join(globalDir, "opencode.json"), providerConfig("tinyfish"));
writeFileSync(join(repo, "opencode.json"), "{}\n");
show("boc web search rust docs   # after trusted websearch.provider tinyfish, still no key in env",
  run(["web", "search", "rust", "docs"], true));

/* claude-agent needs a connected Claude Agent
 * account and still warns as not applied. */
writeFileSync(join(globalDir, "opencode.json"), providerConfig("claude-agent"));
const dryRun2 = run(["chat", "--dry-run", "acme", "acme-1", "hello"]);
show("boc chat --dry-run acme acme-1 hello   # trusted claude-agent warns as not applied",
  dryRun2.split("\n").filter((line) =>
    line.includes("merged config warning") || line.startsWith("merged config:")).join("\n"));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "websearch provider firecrawl (from global (opencode))",
  "websearch in project config is ignored",
  'websearch.provider is "firecrawl" but FIRECRAWL_API_KEY is not set',
  'websearch.provider is "tinyfish" but TINYFISH_API_KEY is not set',
  'websearch.provider "claude-agent" is not applied here',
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
</style><main><h1>Web search providers: firecrawl / parallel / tinyfish / perplexity</h1>
<p>Real CLI output against a throwaway fixture (round 343): trusted global config selects Firecrawl, a project checkout naming Perplexity is ignored (a checkout must not choose a billed/egress backend), pinned Firecrawl and TinyFish with no key in the environment refuse honestly naming FIRECRAWL_API_KEY / TINYFISH_API_KEY instead of silently falling back, and claude-agent still warns as not applied. Parallel and Perplexity follow the same env-only key rules. Keys are never stored or shown. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "websearch-providers.html");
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

const out = join(root, "docs", "screenshots", "websearch-providers.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/websearch-providers.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
