#!/usr/bin/env node
/* Regenerate docs/screenshots/config.png from REAL `boc config`
 * output against a throwaway fixture (XDG_CONFIG_HOME points at
 * the fixture; the developer's real config is never read).
 * Round 49: serde ignores unknown fields, so a typo'd key
 * (`defualt_model`, `enable_project_hook`, a provider's
 * `baseUrl`) silently did nothing. Now `boc config
 * [show|validate|path] [--json]` names every unknown key with a
 * did-you-mean, shows the effective config with secrets
 * redacted (literal keys by presence only, MCP args counted,
 * URL query/credentials stripped), and reports env overrides.
 * This script asserts the shapes, the exit codes (show 0,
 * validate 1 on unknown keys), that no fixture secret appears
 * in any output, that config.json is byte-identical afterwards,
 * and that a missing file creates nothing.
 * Usage: node scripts/screenshot-config.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-config-shot-"));
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(configDir, { recursive: true });
const configFile = join(configDir, "config.json");
const fixtureText = JSON.stringify({
  default_model: "mine/model-1",
  defualt_model: "mine/typo-that-never-loaded",
  enable_project_hook: true,
  providers: [{
    id: "mine", name: "Mine",
    base_url: "https://api.example.com/v1?key=QUERY-SECRET",
    api_key: "LITERAL-SECRET",
    models: ["model-1"],
  }, {
    id: "envy", baseUrl: "https://envy.example.com/v1",
    api_key_env: "ENVY_KEY", models: [],
  }],
  mcp: { local: { type: "stdio", command: "npx",
                  args: ["-y", "server", "--api-key", "ARG-SECRET"], enabled: true } },
}, null, 2) + "\n";
writeFileSync(configFile, fixtureText);
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config"),
              ENVY_KEY: "env-secret-value", BOC_ENABLE_PROJECT_HOOKS: "1" };
delete env.BOC_UPDATE_URL;
const lines = [];
const allOutput = [];
const run = (label, args, expectFail, show = true, runEnv = env) => {
  const r = spawnSync(boc, args, { env: runEnv, encoding: "utf8", cwd: fixture });
  const out = ((r.stdout || "") + (r.stderr || "")).trim();
  allOutput.push(out);
  if (show) lines.push(`$ boc ${args.join(" ")}`, out, `[exit ${r.status}]`, "");
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure, got exit 0`);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: expected success, got ${r.status}: ${out}`);
  return { out, stdout: r.stdout || "", status: r.status };
};

/* Show: effective config, typos named, secrets redacted, exit 0. */
const show = run("show", ["config"]);
for (const needle of ["did you mean \"default_model\"", "did you mean \"enable_project_hooks\"",
                      "did you mean \"base_url\"", "literal key in file (value not shown)",
                      "args=4 (not shown)", "?[redacted]", "env ENVY_KEY (set)",
                      "BOC_ENABLE_PROJECT_HOOKS overrides: yes"]) {
  if (!show.out.includes(needle)) throw new Error(`show missing ${needle}:\n${show.out}`);
}

/* Validate is the gate: same problems, exit 1. JSON parses. */
run("validate", ["config", "validate"], true);
const validateJson = JSON.parse(run("validate-json", ["config", "validate", "--json"], true, false).stdout);
if (validateJson.action !== "validate" || validateJson.ok !== false || !validateJson.parse_ok
    || validateJson.unknown_keys.length !== 3
    || validateJson.config.providers[0].has_literal_api_key !== true
    || validateJson.config.mcp[0].args_count !== 4
    || validateJson.environment.project_hooks_effective !== true) {
  throw new Error("validate --json shape wrong: " + JSON.stringify(validateJson));
}
lines.push("# validate --json asserted: ok=false, 3 unknown keys, secrets absent", "");

/* Path, refusals, and a clean config passing validate. */
run("path", ["config", "path"]);
run("bogus", ["config", "bogus"], true);
run("twice", ["config", "show", "validate"], true);
const cleanHome = join(fixture, "clean");
mkdirSync(join(cleanHome, "better-opencode"), { recursive: true });
writeFileSync(join(cleanHome, "better-opencode", "config.json"),
              JSON.stringify({ default_model: "mine/model-1" }) + "\n");
const cleanEnv = { ...env, XDG_CONFIG_HOME: cleanHome };
delete cleanEnv.BOC_ENABLE_PROJECT_HOOKS;
run("clean-validate", ["config", "validate"], false, true, cleanEnv);

/* Missing file: defaults, ok, and nothing is created. */
const emptyHome = join(fixture, "empty");
const missing = run("missing", ["config", "validate", "--json"], false, false,
                    { ...cleanEnv, XDG_CONFIG_HOME: emptyHome });
const missingJson = JSON.parse(missing.stdout);
if (missingJson.exists !== false || missingJson.ok !== true || missingJson.config === null) {
  throw new Error("missing-file shape wrong: " + missing.stdout);
}
if (existsSync(emptyHome)) throw new Error("inspection created the config dir");
lines.push("# missing config.json: defaults, validate OK, nothing created (asserted)", "");

/* No secret anywhere; the file is untouched. */
for (const secret of ["QUERY-SECRET", "LITERAL-SECRET", "ARG-SECRET", "env-secret-value"]) {
  if (allOutput.join("\n").includes(secret)) throw new Error(`secret leaked: ${secret}`);
}
if (readFileSync(configFile, "utf8") !== fixtureText) {
  throw new Error("config.json was rewritten");
}
lines.push("# fixture secrets absent from every output; config.json byte-identical (asserted)", "");

const shown = lines.join("\n");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Config inspection (boc config)</h1>
<p>Real CLI output against a fixture config with three typo'd keys: unknown keys are named with a did-you-mean instead of silently doing nothing, the effective config is shown with secrets redacted (literal key by presence only, MCP args counted, URL query stripped), env overrides report their source, and validate exits 1 until the typos are fixed. Read-only — the file is asserted byte-identical and a missing file creates nothing.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "config.html");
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
const out = join(root, "docs", "screenshots", "config.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1750",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/config.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
