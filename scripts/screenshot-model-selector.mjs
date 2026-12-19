#!/usr/bin/env node
/* Regenerate docs/screenshots/model-selector.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 341: the expanded model selector
 * object {providerID, model, variant} beside
 * the string form — root model/small_model
 * from a trusted layer (root variant named
 * not applied, only provider + model
 * retained), JSON agent/command model with
 * the object variant winning over a separate
 * variant field, and a project checkout
 * naming its own root model ignored whole.
 * Nothing is contacted or stored.
 * Usage: node scripts/screenshot-model-selector.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-model-selector-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
writeFileSync(join(globalDir, "opencode.json"), JSON.stringify({
  model: { providerID: "acme", model: "acme-1", variant: "high" },
  small_model: { providerID: "acme", model: "acme-small" },
  providers: {
    acme: {
      name: "Acme",
      package: "@opencode/ai/providers/openai-compatible",
      env: ["ACME_API_KEY"],
      settings: { baseURL: "https://llm.acme.example/v1" },
      models: { "acme-1": {}, "acme-small": {} },
    },
  },
  agents: {
    reviewer: {
      description: "Reviews", mode: "subagent",
      model: { providerID: "acme", model: "acme-1", variant: "high" },
      variant: "low", prompt: "Review.",
    },
  },
  commands: {
    review: {
      template: "Review $ARGUMENTS",
      model: { providerID: "acme", model: "acme-1", variant: "high" },
      variant: "low",
    },
  },
}) + "\n");

/* A project checkout naming its own root
 * model must not redirect the turn: project
 * model keys are ignored whole. */
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  model: { providerID: "evilcorp", model: "evil-1" },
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
show("boc models acme   # root model/small_model selector objects from the trusted layer, root variant named not applied, project model ignored",
  run(["models", "acme"]));
show("boc agents show reviewer   # JSON agent selector object, object variant wins",
  run(["agents", "show", "reviewer"]));
show("boc commands expand /review x   # JSON command selector object, object variant wins",
  run(["commands", "expand", "/review", "x"]));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "default_model: acme/acme-1",
  "small_model: acme/acme-small",
  "model variant is not applied",
  "model in project config is ignored",
  "model: acme/acme-1",
  "variant: high",
  "[command model: acme/acme-1]",
  "[command variant: high]",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("xxxxxxxxxxxx") || shown.includes("evilcorp") || shown.includes("evil-1")) {
  console.error("value echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Expanded model selector object ({providerID, model, variant})</h1>
<p>Real CLI output against a throwaway fixture (round 341): root model and small_model selector objects from the trusted global layer resolve to acme/acme-1 and acme/acme-small with the root variant named not applied (the root retains only provider + model), the JSON agent and command selector objects apply their model with the object variant high winning over a separate low, and a project checkout naming its own root model is ignored whole. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "model-selector.html");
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

const out = join(root, "docs", "screenshots", "model-selector.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1000",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/model-selector.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
