#!/usr/bin/env node
/* Regenerate docs/screenshots/websearch.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 342: OpenCode `websearch` config —
 * trusted global provider exa applies, a
 * project provider choice is ignored, a
 * pinned provider with no env key refuses
 * honestly, and project websearch:false
 * disables search. Nothing is contacted
 * (no key is set) or stored.
 * Usage: node scripts/screenshot-websearch.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-websearch-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
/* Trusted global config selects Exa; the
 * project checkout tries to switch the search
 * backend to Tavily and must be ignored. */
writeFileSync(join(globalDir, "opencode.json"), JSON.stringify({
  websearch: { provider: "exa" },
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
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  websearch: { provider: "tavily" },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
  ACME_API_KEY: "fixture-key-not-real",
};
delete env.OPENCODE_CONFIG;
delete env.EXA_API_KEY;
delete env.TAVILY_API_KEY;
delete env.BOC_SEARXNG_URL;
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
show("boc chat --dry-run acme acme-1 hello   # merged websearch provider exa from the trusted layer; project tavily ignored",
  dryRun.split("\n").filter((line) =>
    line.includes("merged config warning") || line.startsWith("merged config:")).join("\n"));
show("boc web search rust docs   # pinned exa, no key in env: honest refusal, no silent fallback",
  run(["web", "search", "rust", "docs"], true));

/* A project false is the one project value
 * that applies: it disables search outright. */
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  websearch: false,
}) + "\n");
show("boc web search rust docs   # after project websearch: false (tighten-only disable sticks)",
  run(["web", "search", "rust", "docs"], true));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "websearch provider exa (from global (opencode))",
  "websearch in project config is ignored",
  'websearch.provider is "exa" but EXA_API_KEY is not set',
  "web search is disabled by websearch: false",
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
</style><main><h1>Web search provider config (websearch)</h1>
<p>Real CLI output against a throwaway fixture (round 342): trusted global config selects the Exa search provider, a project checkout naming Tavily is ignored (a checkout must not choose a billed/egress backend), a pinned provider with no EXA_API_KEY in the environment refuses honestly instead of silently falling back, and project websearch:false — the one project value that applies — disables search outright. Keys are environment-only and never shown. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "websearch.html");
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

const out = join(root, "docs", "screenshots", "websearch.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1000",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/websearch.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
