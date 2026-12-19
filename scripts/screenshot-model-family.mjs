#!/usr/bin/env node
/* Regenerate docs/screenshots/model-family.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 328: declared model `family` groups
 * related models in the `boc models` listing
 * (heading + indented members, original order
 * inside the group, no release-date sort), JSON
 * carries `model_families`, an undeclared model
 * keeps the plain listing, a non-chat family
 * member stays labelled not offered, and
 * Experiential Labs metadata still refuses.
 * Nothing is contacted or stored.
 * Usage: node scripts/screenshot-model-family.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-model-family-shot-"));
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
        "acme-1": { name: "Acme One", family: "acme", type: "chat",
                    releaseDate: "2026-02" },
        solo: { name: "Solo" },
        "acme-2": { name: "Acme Two", family: "acme", type: "chat",
                    releaseDate: "2025-01-15" },
        "beta-1": { name: "Beta One", family: "beta" },
        "acme-embed": { family: "acme", type: "embedding" },
      },
    },
    "experiential-labs": {
      models: { "deepseek-v4.1-flash-1214-uncensored:free":
                  { family: "acme" } },
    },
  },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
  ACME_API_KEY: "xxxxxxxxxxxx",
};
delete env.OPENCODE_CONFIG;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
const acme = run(["models", "acme"]);
show("boc models acme   # family groups related models; solo undeclared", acme);
const json = JSON.parse(run(["models", "acme", "--json"]).split("\n").filter(
  (l) => !l.startsWith("[merged")).join("\n"));
const families = json.providers[0].model_families;
show("boc models acme --json   # model_families (extracted)",
  JSON.stringify({ model_families: families }, null, 2));
show("boc models experiential-labs   # metadata refused, exact free identity kept",
  run(["models", "experiential-labs"]));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
const order = ["family acme:", "acme-1 — Acme One (releaseDate 2026-02)",
  "acme-2 — Acme Two (releaseDate 2025-01-15)", "family beta:",
  "beta-1 — Beta One", "solo — Solo"];
let at = -1;
for (const needle of order) {
  const next = shown.indexOf(needle, at + 1);
  if (next < 0) {
    console.error(`output order missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
  at = next;
}
for (const needle of [
  "acme-embed family acme; type embedding (not offered for chat)",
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
if (shown.includes("\n      acme-embed") || shown.includes("xxxxxxxxxxxx")) {
  console.error("non-chat offered or value echoed -- refusing to render");
  process.exit(1);
}
if (JSON.stringify(families) !== JSON.stringify([
  { family: "acme", models: ["acme-1", "acme-2"] },
  { family: "beta", models: ["beta-1"] },
])) {
  console.error("model_families mismatch -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Model family grouping</h1>
<p>Real CLI output against a throwaway fixture (round 328): declared family groups related models under a heading in boc models and in JSON model_families, original order inside the group with no release-date sort, the undeclared model keeps the plain listing, the non-chat family member stays labelled not offered, and Experiential Labs keeps its exact free identity and 655360/128000 limits. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "model-family.html");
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

const out = join(root, "docs", "screenshots", "model-family.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1200",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/model-family.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
