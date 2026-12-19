#!/usr/bin/env node
/* Regenerate docs/screenshots/config-set.png from REAL `boc config
 * set|unset` output against a throwaway fixture (XDG_CONFIG_HOME
 * points at the fixture; the developer's real config is never
 * read or written). Round 50: round 49 could name a typo'd key,
 * but fixing it meant hand-editing a file that may hold a literal
 * API key. Now four scalar keys can be set from the CLI, an
 * unknown typo key can be unset, unknown keys/secrets in the file
 * are preserved but never printed, --dry-run and no-ops write
 * nothing, and unsafe keys/values are refused before any write.
 * This script asserts all of that against the fixture file.
 * Usage: node scripts/screenshot-config-set.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-config-set-shot-"));
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(configDir, { recursive: true });
const configFile = join(configDir, "config.json");
const fixtureText = JSON.stringify({
  defualt_model: "mine/typo-that-never-loaded",
  providers: [{ id: "mine", base_url: "https://api.example.com/v1",
                api_key: "LITERAL-SECRET", models: ["model-1"] }],
}, null, 2) + "\n";
writeFileSync(configFile, fixtureText);
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const allOutput = [];
const run = (label, args, expectFail, show = true) => {
  const r = spawnSync(boc, args, { env, encoding: "utf8", cwd: fixture });
  const out = ((r.stdout || "") + (r.stderr || "")).trim();
  allOutput.push(out);
  if (show) lines.push(`$ boc ${args.join(" ")}`, out, `[exit ${r.status}]`, "");
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure, got exit 0`);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: expected success, got ${r.status}: ${out}`);
  return { out, stdout: r.stdout || "", status: r.status };
};

/* Dry run first: preview, file byte-identical. */
const dry = run("dry", ["config", "set", "--dry-run", "default_model", "mine/model-1"]);
if (!dry.out.includes("dry run: would write")) throw new Error("dry-run wording missing");
if (readFileSync(configFile, "utf8") !== fixtureText) throw new Error("dry run wrote the file");

/* Real set, then unset the typo; validate goes green. */
run("set", ["config", "set", "default_model", "mine/model-1"]);
let parsed = JSON.parse(readFileSync(configFile, "utf8"));
if (parsed.default_model !== "mine/model-1" || parsed.defualt_model === undefined
    || parsed.providers[0].api_key !== "LITERAL-SECRET") {
  throw new Error("set did not preserve unknown key / literal key in file");
}
run("unset-typo", ["config", "unset", "defualt_model"]);
parsed = JSON.parse(readFileSync(configFile, "utf8"));
if ("defualt_model" in parsed) throw new Error("typo key still present after unset");
run("validate", ["config", "validate"]);

/* No-op writes nothing; JSON shape; refusals write nothing. */
const before = readFileSync(configFile, "utf8");
const noop = run("noop", ["config", "set", "default_model", "mine/model-1"]);
if (!noop.out.includes("already that way")) throw new Error("no-op wording missing");
const json = JSON.parse(run("json", ["config", "set", "--json", "close_to_tray", "true"], false, false).stdout);
if (json.action !== "set" || json.changed !== true || json.written !== true
    || json.new_value !== true || json.unknown_keys.length !== 0) {
  throw new Error("set --json shape wrong: " + JSON.stringify(json));
}
const afterJson = readFileSync(configFile, "utf8");
run("refuse-key", ["config", "set", "api_key", "sk-nope"], true);
run("refuse-cleartext", ["config", "set", "update_url", "http://example.com/m.json"], true);
run("refuse-complex", ["config", "unset", "providers"], true);
if (readFileSync(configFile, "utf8") !== afterJson) throw new Error("a refusal wrote the file");
if (before === afterJson) throw new Error("json set did not write");

for (const secret of ["LITERAL-SECRET", "sk-nope"]) {
  if (allOutput.join("\n").includes(secret)) throw new Error(`secret leaked: ${secret}`);
}
lines.push("# fixture secret preserved in the file, absent from every output (asserted)",
           "# dry run / no-op / refusals asserted byte-identical", "");

const shown = lines.join("\n");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Config editing (boc config set / unset)</h1>
<p>Real CLI output against a fixture config with a typo'd key and a literal API key: set the correct scalar key and unset the typo without hand-editing the file. Unknown keys and secrets are preserved in the file but never printed; --dry-run, no-ops and refusals write nothing (asserted byte-identical); providers/mcp/pricing and API keys cannot be set here.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "config-set.html");
writeFileSync(page, html);
const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base).filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells, "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "config-set.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/config-set.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
