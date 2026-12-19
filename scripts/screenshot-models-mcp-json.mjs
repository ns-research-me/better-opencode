#!/usr/bin/env node
/* Regenerate docs/screenshots/models-mcp-json.png from REAL
 * `boc models` / `boc mcp` output. Round 41: both commands
 * used to ignore every argument — `boc models --json` and
 * `boc mcp --json` printed the human list, a typo'd
 * provider/subcommand did too, and extra arguments after
 * `boc mcp connect <id>` were ignored while the entry was
 * installed anyway. Now models speaks
 * `[provider-id] [--json] [--free]`, mcp speaks
 * `[list] [--json]` / `connect <id> [--json]`, and unknown
 * providers/subcommands/flags/extras are refused by name
 * before anything is written (asserted: the refused connect
 * leaves the fixture config empty). Connect runs against a
 * throwaway fixture config only.
 * Usage: node scripts/screenshot-models-mcp-json.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-models-mcp-shot-"));
const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};
const runFail = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status === 0) throw new Error(`boc ${args.join(" ")} unexpectedly succeeded`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc models --free   # only known-free static models", run(["models", "--free"]));
const freeJson = run(["models", "--free", "--json"]);
show("boc models --free --json", freeJson);
const mcpJson = run(["mcp", "--json"]);
show("boc mcp --json   # first entries (full catalog asserted)", 
  mcpJson.split("\n").slice(0, 26).join("\n") + "\n  …");
const badProvider = runFail(["models", "inferwy"]);
show("boc models inferwy   # refused, known ids named", badProvider);
const badSub = runFail(["mcp", "bogus"]);
show("boc mcp bogus   # refused, not the catalog", badSub);
const extra = runFail(["mcp", "connect", "github", "notion"]);
show("boc mcp connect github notion   # refused BEFORE installing", extra);
const configPath = join(fixture, "config", "better-opencode", "mcp.json");
const existedAfterRefusal = existsSync(configPath);
const connectJson = run(["mcp", "connect", "github", "--json"]);
show("boc mcp connect github --json   # fixture config only", connectJson);

const problems = [];
const free = JSON.parse(freeJson);
if (free.count !== 3 || free.model_count !== 4 || free.free_only !== true) problems.push("free json counts");
if (free.providers.map((p) => p.id).join() !== "inferway,uncensoredlabs,experiential-labs") problems.push("free providers");
if (!free.note.includes("no endpoint was contacted")) problems.push("honest note");
const all = JSON.parse(run(["models", "--json"]));
const custom = all.providers.find((p) => p.id === "custom");
if (custom.base_url !== null) problems.push("custom base_url null");
const zen = all.providers.find((p) => p.id === "opencode-zen");
if (zen.models.length !== 0) problems.push("zen static empty present");
const explicit = JSON.parse(run(["models", "openrouter", "--free", "--json"]));
if (explicit.count !== 1 || explicit.model_count !== 0) problems.push("explicit provider kept");
const catalog = JSON.parse(mcpJson);
if (catalog.count !== catalog.servers.length || catalog.count < 1) problems.push("mcp count");
const github = catalog.servers.find((s) => s.id === "github");
if (github.transport !== "streamable-http" || github.auth !== "oauth" || github.command !== null) {
  problems.push("github entry shape");
}
if (JSON.parse(connectJson).entry_id !== "github") problems.push("connect json");
// The refusal really wrote nothing: no mcp.json existed until
// the well-formed connect ran.
if (existedAfterRefusal) problems.push("refused connect wrote mcp.json");
if (!existsSync(configPath)) problems.push("connect wrote fixture mcp.json");
if (!badProvider.includes("unknown provider")) problems.push("provider wording");
if (!badSub.includes("unknown mcp subcommand")) problems.push("subcommand wording");
if (!extra.includes("more than one catalog id")) problems.push("extra wording");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["(free)", '"free_only": true', '"model_count": 4',
                      '"transport": "streamable-http"', "unknown provider",
                      "unknown mcp subcommand", "more than one catalog id",
                      '"entry_id": "github"']) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Models + MCP catalog as JSON (boc models / boc mcp)</h1>
<p>Real CLI output (connect against a throwaway fixture config): both commands used to ignore every argument, so --json printed the human list and extra connect arguments installed anyway. Now models takes [provider-id] [--json] [--free] and mcp takes [list] [--json] / connect &lt;id&gt; [--json]; unknown providers, subcommands, flags and extras are refused by name before anything is written. The models list is the static preset list only — no endpoint is contacted, and an empty list means live discovery in the app.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "models-mcp-json.html");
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
const out = join(root, "docs", "screenshots", "models-mcp-json.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,3150",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/models-mcp-json.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
