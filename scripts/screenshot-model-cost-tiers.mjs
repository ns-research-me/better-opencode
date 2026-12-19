#!/usr/bin/env node
/* Regenerate docs/screenshots/model-cost-tiers.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 316: `cost.tiers` context bands and the
 * v1 `cost.context_over_200k` band are listed by
 * `boc models`; junk bands and
 * `cost.multipliers` warn un-echoed and never
 * apply, and Experiential Labs metadata still
 * refuses. Nothing is contacted or stored.
 * Usage: node scripts/screenshot-model-cost-tiers.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-model-cost-tiers-shot-"));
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
      settings: { baseURL: "https://llm.acme.example/v1" },
      models: {
        "acme-1": {
          name: "Acme One",
          limit: { context: 1000000, input: 900000, output: 32000 },
          cost: {
            input: 2, output: 10, cache_read: 0.2, cache_write: 2.5,
            tiers: [
              { input: 4, output: 20, cache_read: 0.4,
                tier: { type: "context", size: 180000 } },
              { input: "junk-band", output: 1,
                tier: { type: "context", size: 50000 } },
            ],
            context_over_200k: { input: 6, output: 30, cache_write: 7.5 },
            multipliers: { peak: 2 },
          },
        },
      },
    },
    "experiential-labs": {
      models: {
        "deepseek-v4.1-flash-1214-uncensored:free": {
          cost: { input: 99, context_over_200k: { input: 99, output: 99 } },
        },
      },
    },
  },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
  ACME_API_KEY: "x".repeat(12),
};
delete env.OPENCODE_CONFIG;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc models acme   # context bands listed, junk/multipliers warned",
  run(["models", "acme"]));
show("boc models experiential-labs   # bands refused, exact free identity kept",
  run(["models", "experiential-labs"]));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "acme-1",
  "model metadata: acme-1 (Acme One); context 1000000, input 900000, output 32000; cost in $2/M, out $10/M, cache-read $0.2/M, cache-write $2.5/M, over 180000 in $4/M, out $20/M, cache-read $0.4/M, over 200000 in $6/M, out $30/M, cache-write $7.5/M",
  "cost.tiers needs usable input and output prices and was ignored",
  "cost.multipliers is not applied here and was ignored",
  "metadata is not applied",
  "deepseek-v4.1-flash-1214-uncensored:free",
  "context 655360, max output 128000",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("junk-band") || shown.includes("xxxxxxxxxxxx")) {
  console.error("value echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Context-tiered model pricing (cost.tiers / context_over_200k)</h1>
<p>Real CLI output against a throwaway fixture (round 316): acme/acme-1 lists its base rates plus the band above 180000 prompt tokens and the context_over_200k band; a junk band and cost.multipliers warn un-echoed and never apply, and Experiential Labs keeps its exact free identity and 655360/128000 limits. Above a band threshold the band prices the whole request in usage accounting. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "model-cost-tiers.html");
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

const out = join(root, "docs", "screenshots", "model-cost-tiers.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/model-cost-tiers.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
