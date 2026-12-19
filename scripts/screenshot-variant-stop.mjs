#!/usr/bin/env node
/* Regenerate docs/screenshots/variant-stop.png
 * from REAL `boc import` + `boc config set`
 * (re-save) + listing output against a throwaway
 * fixture (the developer's real config/sessions
 * are never read or written).
 * Round 304: a declared variant's `stop`
 * sequences persist in config.json across import
 * and later re-saves; listings show names only
 * and never echo the sequences.
 * Usage: node scripts/screenshot-variant-stop.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-variant-stop-shot-"));
mkdirSync(join(fixture, "config"), { recursive: true });
const source = join(fixture, "opencode.json");
writeFileSync(source, JSON.stringify({
  provider: { acme: { name: "Acme",
    options: { baseURL: "https://acme.example/v1" },
    models: { "acme-1": { variants: {
      deep: { reasoningEffort: "high", stop: ["ENDMARK", "STOPMARK"] },
    } } } } },
}));

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: fixture });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}${r.stdout}`);
  return r.stdout;
};

run(["import", "--json", source]);
/* A later unrelated edit loads + re-saves the
 * whole config — the round-304 loss point. */
run(["config", "set", "temperature", "0.5"]);
const configPath = join(fixture, "config", "better-opencode", "config.json");
const saved = JSON.parse(readFileSync(configPath, "utf8"));
const variant = saved.providers[0].model_variants["acme-1"][0];
const getProviders = run(["config", "get", "--json", "providers"]);
const models = run(["models", "acme"]);

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(variant.name === "deep", "variant persisted");
expect(JSON.stringify(variant.options.stop_sequences) ===
  JSON.stringify(["ENDMARK", "STOPMARK"]),
  "stop sequences survive import + re-save");
expect(variant.options.reasoning_effort === "high", "other options persist");
expect(saved.temperature === 0.5, "re-save edit applied");
expect(!getProviders.includes("ENDMARK"), "config get providers names only");
expect(getProviders.includes("acme-1#deep"), "variant label listed");
expect(!models.includes("ENDMARK") && !models.includes("STOPMARK"),
  "boc models never echoes stop text");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc import --json opencode.json   # variant deep: stop [ENDMARK, STOPMARK]",
  "$ boc config set temperature 0.5    # unrelated edit = load + re-save",
  "# config.json providers[0].model_variants (the persistence surface):",
  JSON.stringify(saved.providers[0].model_variants, null, 2),
  "# boc config get --json providers (listing: label only, no stop text):",
  getProviders.trim().replaceAll(fixture, "<fixture>"),
  "# boc models acme (no stop text either):",
  models.trim().split("\n").slice(0, 8).join("\n"),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Variant stop persistence (import + re-save)</h1>
<p>Real CLI output against a throwaway fixture. Round 304: a declared variant's stop sequences persist in config.json across import and later re-saves; listings show the variant label only and never echo the sequences.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "variant-stop.html");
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

const png = join(root, "docs", "screenshots", "variant-stop.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1250",
  "--virtual-time-budget=6000", "--screenshot=" + png, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(png).size;
if (size < 10000) throw new Error(png + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/variant-stop.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
