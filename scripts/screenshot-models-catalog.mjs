#!/usr/bin/env node
/* Regenerate docs/screenshots/models-catalog.png from REAL
 * `boc models --catalog` output (round 267). This fetches
 * the public Models.dev catalog (https://models.dev/api.json)
 * read-only: no key is sent, nothing is installed, and a
 * catalog entry can chat only after the provider is
 * configured here. Assertions run before anything is
 * rendered: provider/model counts, $0-priced search,
 * configured-here marking, and the --search-without-
 * --catalog refusal. Needs network; fixture config only.
 * Usage: node scripts/screenshot-models-catalog.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}
const fixture = mkdtempSync(join(tmpdir(), "boc-models-catalog-shot-"));
const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, timeout: 60000 });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};
const runFail = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, timeout: 60000 });
  if (r.status === 0) throw new Error(`boc ${args.join(" ")} unexpectedly succeeded`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");

const indexJson = JSON.parse(run(["models", "--catalog", "--json"]));
show("boc models --catalog   # provider index (first entries; full catalog asserted)",
  run(["models", "--catalog"]).split("\n").slice(0, 12).join("\n") + "\n  …");
const searchOut = run(["models", "--catalog", "--search", "deepseek", "--free", "--limit", "5"]);
show("boc models --catalog --search deepseek --free --limit 5", searchOut);
const refusal = runFail(["models", "--search", "deepseek"]);
show("boc models --search deepseek   # refused: catalog-only flag", refusal);

const problems = [];
if (indexJson.catalog !== true) problems.push("catalog flag");
if (indexJson.source !== "https://models.dev/api.json") problems.push("source url");
if (!(indexJson.provider_count > 75)) problems.push("provider count > 75: " + indexJson.provider_count);
if (!(indexJson.model_count > 1000)) problems.push("model count: " + indexJson.model_count);
if (indexJson.shown_model_count !== 0) problems.push("index hides models");
if (!indexJson.note.includes("nothing was installed")) problems.push("honest note");
const openrouter = indexJson.providers.find((p) => p.id === "openrouter");
if (!openrouter || openrouter.configured_here !== true) problems.push("openrouter configured_here");
if (!searchOut.includes("priced $0 in the catalog")) problems.push("free wording");
if (!searchOut.includes("($0 in catalog)")) problems.push("free model marker");
if (!searchOut.includes("more matching models not shown")) problems.push("truncation named");
if (!refusal.includes("only apply with --catalog")) problems.push("refusal wording");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e8e8ea;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9a9aa3;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Models.dev catalog browsing (boc models --catalog)</h1>
<p>Real CLI output against the live public catalog (${indexJson.provider_count} providers, ${indexJson.model_count} models at capture): fetched read-only only because --catalog was given — no API key sent, nothing installed, and a catalog entry can chat only after the provider is configured here. Unfiltered is a provider index; a provider, --search or --free lists models with published pricing/limits/flags under --limit. $0 means catalog-priced zero, which a provider promo or limit can still override.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "models-catalog.html");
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
const out = join(root, "docs", "screenshots", "models-catalog.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2150",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/models-catalog.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
