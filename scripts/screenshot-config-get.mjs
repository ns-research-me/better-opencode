#!/usr/bin/env node
/* Regenerate docs/screenshots/config-get.png from REAL `boc config
 * get` output against a throwaway fixture (XDG_CONFIG_HOME points
 * at the fixture; the developer's real config is never read or
 * written). Round 122: `set`/`unset` could write one key and
 * `show` could dump them all, but a script wanting one value had
 * to parse the whole redacted report. Now `boc config get
 * [--json] <key>` prints the bare effective value on stdout
 * (notes on stderr), exit 1 when nothing is set, with the source
 * (config/env/default/none) in --json; unknown keys are refused
 * with a did-you-mean and never shown, structured keys report
 * the same redacted summaries as `show`. This script asserts all
 * of that against the fixture before rendering.
 * Usage: node scripts/screenshot-config-get.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-config-get-shot-"));
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(configDir, { recursive: true });
const configFile = join(configDir, "config.json");
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const allOutput = [];
const run = (label, args, expectFail, show = true, extraEnv = {}) => {
  const r = spawnSync(boc, args, { env: { ...env, ...extraEnv }, encoding: "utf8", cwd: fixture });
  const out = ((r.stdout || "") + (r.stderr || "")).trim();
  allOutput.push(out);
  if (show) lines.push(`$ boc ${args.join(" ")}`, out, `[exit ${r.status}]`, "");
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure, got exit 0`);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: expected success, got ${r.status}: ${out}`);
  return { out, stdout: r.stdout || "", stderr: r.stderr || "", status: r.status };
};

/* Missing file first: unset scalar exits 1, prints nothing on
 * stdout, and creates nothing. */
const missing = run("missing", ["config", "get", "default_model"], true);
if (missing.stdout !== "") throw new Error("unset get printed on stdout");
if (!missing.stderr.includes("default_model is not set")) throw new Error("not-set note missing");
if (existsSync(configFile)) throw new Error("get created config.json");

const fixtureText = JSON.stringify({
  default_model: "mine/model-1",
  defualt_model: "mine/typo-secret",
  temperature: 0.2,
  parallel_tool_calls: false,
  enable_project_hooks: true,
  providers: [{ id: "mine", base_url: "https://api.example.com/v1?k=QUERYSECRET",
                api_key: "LITERAL-SECRET", models: ["model-1"] }],
}, null, 2) + "\n";
writeFileSync(configFile, fixtureText);

/* Bare values: exactly the value on stdout, nothing else. */
const model = run("model", ["config", "get", "default_model"]);
if (model.stdout !== "mine/model-1\n" || model.stderr !== "") {
  throw new Error("bare value not clean: " + JSON.stringify(model));
}
const temp = run("temp", ["config", "get", "temperature"]);
if (temp.stdout !== "0.2\n") throw new Error("temperature spelling: " + temp.stdout);
const parallel = run("parallel", ["config", "get", "parallel_tool_calls"]);
if (parallel.stdout !== "false\n") throw new Error("stored false not reported");

/* Unset scalar: exit 1, empty stdout; --json still reports. */
const seed = run("seed", ["config", "get", "seed"], true);
if (seed.stdout !== "") throw new Error("unset seed printed on stdout");
const seedJson = JSON.parse(run("seed-json", ["config", "get", "--json", "seed"], true, false).stdout);
if (seedJson.action !== "get" || seedJson.set !== false || seedJson.source !== "none"
    || seedJson.value !== null || seedJson.present_in_file !== false) {
  throw new Error("seed --json shape wrong: " + JSON.stringify(seedJson));
}
/* Defaulted boolean: a value, exit 0, source default in --json. */
const tray = JSON.parse(run("tray", ["config", "get", "--json", "close_to_tray"], false, false).stdout);
if (tray.set !== false || tray.source !== "default" || tray.value !== false) {
  throw new Error("close_to_tray --json shape wrong: " + JSON.stringify(tray));
}

/* Env override wins; stdout stays the bare value, note on stderr. */
const hooks = run("hooks", ["config", "get", "enable_project_hooks"], false, true,
  { BOC_ENABLE_PROJECT_HOOKS: "off" });
if (hooks.stdout !== "false\n" || !hooks.stderr.includes("overrides")) {
  throw new Error("env override not sourced: " + JSON.stringify(hooks));
}
lines[lines.length - 4] = "$ BOC_ENABLE_PROJECT_HOOKS=off boc config get enable_project_hooks";

/* Structured key: redacted summary; unknown key refused by name. */
const providers = run("providers", ["config", "get", "providers"]);
if (!providers.stdout.includes('"has_literal_api_key": true')) {
  throw new Error("providers summary missing presence flag");
}
const typo = run("typo", ["config", "get", "defualt_model"], true);
if (!typo.out.includes('did you mean "default_model"')) throw new Error("did-you-mean missing");
run("dry-run", ["config", "get", "--dry-run", "seed"], true, false);
run("extra", ["config", "get", "seed", "--json"], true, false);

if (readFileSync(configFile, "utf8") !== fixtureText) {
  throw new Error("get changed the fixture file");
}
for (const secret of ["LITERAL-SECRET", "QUERYSECRET", "typo-secret"]) {
  if (allOutput.join("\n").includes(secret)) throw new Error(`secret leaked: ${secret}`);
}
lines.push("# fixture file byte-identical after every get (asserted)",
           "# literal key / URL query / typo value absent from every output (asserted)", "");

const shown = lines.join("\n");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Config single-value read (boc config get)</h1>
<p>Real CLI output against a fixture config: one key's effective value bare on stdout for scripts, exit 1 when nothing is set, env overrides sourced with the note on stderr, structured keys as the same redacted summaries show reports, and an unknown typo'd key refused with a did-you-mean — its value never shown. Read-only; the fixture file is asserted byte-identical and its secrets absent from every output.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "config-get.html");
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
const out = join(root, "docs", "screenshots", "config-get.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1550",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/config-get.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
