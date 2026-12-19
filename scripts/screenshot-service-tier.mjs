#!/usr/bin/env node
/* Regenerate docs/screenshots/service-tier.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 329: provider/model/variant
 * `settings.serviceTier` (and v1
 * `options.serviceTier`) is listed by
 * `boc models` and sent as Chat
 * `service_tier`, most-specific-wins;
 * reasoningSummary warns un-echoed and
 * never applies, a project checkout
 * naming a pricier tier is ignored, and
 * Experiential Labs serviceTier still
 * refuses. Nothing is contacted or stored.
 * Usage: node scripts/screenshot-service-tier.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-service-tier-shot-"));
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
      options: { serviceTier: "default" },
      settings: { baseURL: "https://llm.acme.example/v1",
                  serviceTier: "flex" },
      models: {
        "acme-1": {
          name: "Acme One",
          options: { serviceTier: "flex" },
          settings: { serviceTier: "priority",
                      reasoningSummary: "auto" },
          variants: [{ id: "deep",
                       settings: { serviceTier: "fast" } }],
        },
      },
    },
    "experiential-labs": {
      settings: { serviceTier: "priority" },
      models: {
        "deepseek-v4.1-flash-1214-uncensored:free": {
          settings: { serviceTier: "priority" },
        },
      },
    },
  },
}) + "\n");

/* A project checkout naming a pricier tier
 * must not raise turn billing: project
 * provider entries are ignored whole. */
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  providers: { acme: { settings: { serviceTier: "priority" } } },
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
show("boc models acme   # serviceTier listed, project priority ignored, reasoningSummary warned",
  run(["models", "acme"]));
show("boc models experiential-labs   # serviceTier refused, exact free identity kept",
  run(["models", "experiential-labs"]));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "acme-1",
  "serviceTier: flex",
  "model metadata: acme-1 (Acme One); serviceTier priority",
  "acme-1#deep serviceTier fast",
  "settings.reasoningSummary is not applied",
  "settings.serviceTier is not applied",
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
if (shown.includes("junk") || shown.includes("xxxxxxxxxxxx")) {
  console.error("value echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Service tier (settings.serviceTier)</h1>
<p>Real CLI output against a throwaway fixture (round 329): acme lists provider serviceTier flex (settings winning over v1 options default), acme-1 overrides it to priority and its deep variant to fast — sent as Chat service_tier, most-specific-wins, configured body.service_tier winning, unset sending nothing; a project checkout naming priority is ignored so it cannot raise turn billing, reasoningSummary warns and never applies, and Experiential Labs keeps its exact free identity and 655360/128000 limits. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "service-tier.html");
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

const out = join(root, "docs", "screenshots", "service-tier.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/service-tier.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
