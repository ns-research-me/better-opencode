#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-add.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * fixture MCP stdio server; the developer's real config/keyring
 * are never used).
 * Round 57: a custom (non-catalog) MCP server could only be
 * installed by hand-editing mcp.json. `boc mcp add` writes it
 * validated. This script asserts: --dry-run creates no file;
 * a stdio add with --env <NAME> copies the value from the
 * environment (never argv, never printed) and the added server
 * then passes `boc mcp check`; a remote --oauth --disabled
 * --json add records auth with no token; catalog id, already-
 * installed id, NAME=value, missing env var and an unsafe URL
 * are all refused with nothing written.
 * Usage: node scripts/screenshot-mcp-add.mjs */
import { execFile, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-add-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

const serverScript = join(fixture, "echo_mcp.py");
writeFileSync(serverScript, `
import json, sys
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    if "id" not in msg:
        continue
    method = msg.get("method")
    if method == "initialize":
        result = {"protocolVersion": "2024-11-05",
                  "serverInfo": {"name": "fixture-echo", "version": "0.1"},
                  "capabilities": {"tools": {}}}
    elif method == "tools/list":
        result = {"tools": [{"name": "echo", "description": "Echo text back",
                             "inputSchema": {"type": "object",
                                             "properties": {"text": {"type": "string"}}},
                             "annotations": {"readOnlyHint": True}}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
`);

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config"),
              FIXTURE_KEY: "env-secret-never-shown" };
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, expectFail = false) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  const out = ((r.stderr || "") + (r.stdout || "")).trim();
  lines.push(`$ boc ${args.join(" ")}`, out, `[exit ${r.status}]`, "");
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${out}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure: ${out}`);
  if (out.includes("env-secret-never-shown")) throw new Error(`${label} leaked the env secret`);
  return out;
};
const mcpJson = join(configDir, "mcp.json");

// Dry run first: validates, creates nothing.
const dry = await run("dry-run", ["mcp", "add", "--dry-run", "--env", "FIXTURE_KEY",
                                  "fixture-echo", "--", "python3", serverScript]);
if (!dry.includes("would add fixture-echo") || !dry.includes("nothing written")) {
  throw new Error("dry-run wrong: " + dry);
}
if (existsSync(mcpJson)) throw new Error("dry run created mcp.json");

// Real stdio add; the value comes from the environment.
const added = await run("add-stdio", ["mcp", "add", "--env", "FIXTURE_KEY",
                                      "fixture-echo", "--", "python3", serverScript]);
if (!added.includes("added fixture-echo (stdio, python3 (1 arg(s)")) {
  throw new Error("stdio add wrong: " + added);
}
const stored = JSON.parse(readFileSync(mcpJson, "utf8"));
if (stored.mcpServers["fixture-echo"].env.FIXTURE_KEY !== "env-secret-never-shown") {
  throw new Error("env value not stored: " + JSON.stringify(stored));
}

// The added server actually connects (round 56's probe).
const checked = await run("check-added", ["mcp", "check", "fixture-echo"]);
if (!checked.includes("ok      fixture-echo") ||
    !checked.includes("tools: mcp__fixture-echo__echo")) {
  throw new Error("check of added server wrong: " + checked);
}

// Remote OAuth, added disabled, as JSON: auth recorded, no token.
const remote = await run("add-remote", ["mcp", "add", "--json", "--disabled", "--oauth",
                                        "work-remote", "--url", "https://mcp.example.com/mcp"]);
const report = JSON.parse(remote);
if (report.added !== true || report.transport !== "streamable-http" ||
    report.auth !== "oauth" || report.enabled !== false ||
    report.has_bearer_token !== false || report.secrets_written !== false) {
  throw new Error("remote add --json wrong: " + remote);
}
const afterRemote = readFileSync(mcpJson, "utf8");

// Refusals: catalog id, already installed, value-in-argv,
// missing env var, unsafe URL. Nothing written by any of them.
const catalog = await run("catalog", ["mcp", "add", "github", "--", "npx", "x"], true);
if (!catalog.includes("catalog entry") || !catalog.includes("boc mcp connect github")) {
  throw new Error("catalog refusal wrong: " + catalog);
}
const again = await run("again", ["mcp", "add", "fixture-echo", "--", "python3", "other.py"], true);
if (!again.includes("already installed")) throw new Error("re-add refusal wrong: " + again);
const inArgv = await run("argv-secret", ["mcp", "add", "--env", "FIXTURE_KEY=sekrit",
                                         "other", "--", "npx", "x"], true);
if (!inArgv.includes("NAME=value")) throw new Error("argv refusal wrong: " + inArgv);
const missing = await run("missing-env", ["mcp", "add", "--env", "BOC_NO_SUCH_VAR_XYZ",
                                          "other", "--", "npx", "x"], true);
if (!missing.includes("is not set")) throw new Error("missing-env refusal wrong: " + missing);
const unsafe = await run("unsafe-url", ["mcp", "add", "other", "--url",
                                        "http://mcp.example.com/mcp"], true);
if (!unsafe.includes("not safe to connect to")) throw new Error("unsafe refusal wrong: " + unsafe);
if (readFileSync(mcpJson, "utf8") !== afterRemote) {
  throw new Error("a refusal wrote mcp.json");
}

lines.push("# asserted: dry run created no file; env value copied from the",
           "# environment and never printed; the added server passes",
           "# `boc mcp check`; refusals wrote nothing", "");

const shown = lines.join("\n")
  .replaceAll(fixture, "<fixture>")
  .replace(/\(\d+ ms/g, "(<ms> ms");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Add a custom MCP server (boc mcp add)</h1>
<p>Real CLI output against a fixture config and a local fixture MCP stdio server. Custom servers no longer mean hand-editing mcp.json: stdio command after -- or a remote --url, validated with the connect path's rules; secret values come from named environment variables, never argv, and are never printed.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "mcp-add.html");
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
const out = join(root, "docs", "screenshots", "mcp-add.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1950",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/mcp-add.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
