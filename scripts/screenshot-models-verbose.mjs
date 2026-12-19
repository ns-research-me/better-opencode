#!/usr/bin/env node
/* Regenerate docs/screenshots/models-verbose.png from REAL
 * `boc models --verbose` output against a throwaway fixture
 * config (a priced custom provider; nothing contacted).
 * Round 365: OpenCode documents `models --verbose`
 * (metadata like costs) and `models --refresh` (refresh the
 * models cache from models.dev). Here the text listing had
 * no per-model pricing/capability line (JSON already had
 * it), and --refresh was an unknown flag. Now --verbose
 * adds the line (unknown named unknown, never guessed),
 * and --refresh refuses by name: there is no on-disk
 * models cache here; --catalog is the explicit browse.
 * Asserts: plain listing has no verbose line; verbose
 * shows configured cost/cache/tier/capabilities and the
 * Experiential Labs free identity at $0 with exact limits;
 * JSON carries verbose only when asked; refresh/catalog/
 * duplicate/junk refusals never echo junk.
 * Usage: node scripts/screenshot-models-verbose.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
const cargo = process.env.CARGO || join(homedir(), ".cargo", "bin", "cargo");
execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
  { cwd: root, stdio: "inherit" });

const fixture = mkdtempSync(join(tmpdir(), "boc-verbose-shot-"));
const cfgDir = join(fixture, "cfg", "better-opencode");
mkdirSync(cfgDir, { recursive: true });
writeFileSync(join(cfgDir, "config.json"), JSON.stringify({
  providers: [{
    id: "acme", name: "Acme", base_url: "https://api.acme.example/v1",
    api_key_env: "ACME_API_KEY", models: ["acme-1", "acme-mystery"],
    model_metadata: {
      "acme-1": {
        name: "Acme One", context_limit: 200000, output_limit: 32000,
        input_price_per_million: 2, output_price_per_million: 10,
        cache_read_price_per_million: 0.2, cache_write_price_per_million: 2.5,
        tools_supported: true, temperature_supported: false,
        input_modalities: ["text", "image"], output_modalities: ["text"],
        cost_tiers: [{ context_over_tokens: 180000,
                       input_price_per_million: 4, output_price_per_million: 20 }],
      },
    },
  }],
}, null, 2));
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "cfg") };
delete env.ACME_API_KEY;
const lines = [];
const run = (label, args, { expectFail = false, show = true } = {}) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: fixture });
  const out = (r.stdout || "").trimEnd();
  const err = (r.stderr || "").trimEnd();
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${err}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure, got: ${out}`);
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    if (out) lines.push(out);
    if (err) lines.push(err);
    lines.push(`[exit ${r.status}]`, "");
  }
  return { stdout: out, stderr: err, status: r.status };
};
const assert = (cond, msg) => { if (!cond) throw new Error(msg); };

const plain = run("plain", ["models", "acme"]);
assert(!plain.stdout.includes("verbose:"), "plain listing unchanged: " + plain.stdout);

const verbose = run("verbose", ["models", "acme", "--verbose"]);
assert(verbose.stdout.includes(
  "verbose: cost in $2/M, out $10/M, cache-read $0.2/M, cache-write $2.5/M, " +
  "over 180000 in $4/M, out $20/M; tools yes, temperature no, input text+image, output text"),
  "priced verbose line: " + verbose.stdout);
assert(verbose.stdout.includes("verbose: cost unknown (not guessed); capabilities unknown"),
  "unknown named unknown: " + verbose.stdout);

const exp = run("experiential", ["models", "experiential-labs", "--verbose"]);
assert(exp.stdout.includes("deepseek-v4.1-flash-1214-uncensored:free"), "free identity");
assert(exp.stdout.includes("context 655360, max output 128000"), "exact limits");
assert(exp.stdout.includes("verbose: cost in $0/M, out $0/M"), "free cost: " + exp.stdout);

const plainJson = JSON.parse(run("plain json", ["models", "acme", "--json"], { show: false }).stdout);
assert(!("verbose" in plainJson), "plain json unchanged");
const verboseJson = JSON.parse(
  run("verbose json", ["models", "acme", "--json", "--verbose"], { show: false }).stdout);
assert(verboseJson.verbose === true, "verbose json flag");
assert(verboseJson.providers[0].models[0].input_price_per_million === 2, "json pricing kept");

for (const args of [
  ["models", "--refresh"],
  ["models", "--catalog", "--verbose"],
  ["models", "--verbose", "--verbose"],
  ["models", "--verbose=PASTED-SECRET"],
]) {
  const r = run("refusal", args, { expectFail: true });
  assert(!r.stderr.includes("PASTED-SECRET"), "junk echoed: " + r.stderr);
}
const help = run("help", ["help", "models"], { show: false });
assert(help.stdout.includes("[--verbose]"), "help names --verbose");

const shown = lines.join("\n").trim();
for (const needle of ["cost in $2/M", "cost unknown (not guessed)",
  "deepseek-v4.1-flash-1214-uncensored:free", "no on-disk models cache"]) {
  if (!shown.includes(needle)) throw new Error(`output missing ${needle} -- refusing to render`);
}
const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Verbose model metadata (boc models --verbose)</h1>
<p>Real CLI output against a throwaway fixture config (round 365, OpenCode models --verbose). Per-model pricing/capabilities in the text listing; unknown is named unknown, never guessed. --refresh refuses: no on-disk models cache exists here.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "models-verbose.html");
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
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "models-verbose.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1900",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/models-verbose.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
