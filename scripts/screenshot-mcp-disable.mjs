#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-disable.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint + a local fixture MCP stdio
 * server; the developer's real config/keyring are never used).
 * Round 54: round 53 made every enabled installed server
 * connect automatically in headless chat, but stopping one
 * meant hand-editing mcp.json/config.json (files that can hold
 * env/header secrets). `boc mcp disable|enable <id>` is the
 * reversible switch, written into every file naming the server.
 * This script asserts: --dry-run writes nothing (file bytes
 * compared); disable writes "enabled": false into BOTH files
 * and the next chat turn spawns nothing and offers no MCP tool
 * (marker file + server-side tool list); reinstalling a
 * disabled catalog entry keeps it disabled; enable --json
 * clears both files without leaking the env secret, and the
 * following turn connects again (exactly one spawn); an
 * unknown id is refused naming the installed ones.
 * Usage: node scripts/screenshot-mcp-disable.mjs */
import { execFile, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-disable-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

const marker = join(fixture, "spawns.txt");
const serverScript = join(fixture, "echo_mcp.py");
writeFileSync(serverScript, `
import json, sys
with open(${JSON.stringify(marker)}, "a") as f:
    f.write("spawn\\n")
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
                                             "properties": {"text": {"type": "string"}}}}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
`);

const requests = [];
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    requests.push(JSON.parse(body || "{}"));
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(
      chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: "Plain reply." }, null) +
      chunk({}, "stop") + "data: [DONE]\n\n",
    );
  });
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

// fixture-echo is named in BOTH files (mcp.json entry + the
// config.json twin), github starts disabled in mcp.json.
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  default_model: "acme/acme-1",
  providers: [{
    id: "acme", name: "Acme (fixture)",
    base_url: `http://127.0.0.1:${port}/v1`,
    api_key_env: "ACME_API_KEY", models: ["acme-1"],
  }],
  mcp: { "fixture-echo": { type: "local", command: "python3" } },
}, null, 2) + "\n");
writeFileSync(join(configDir, "mcp.json"), JSON.stringify({
  mcpServers: {
    "fixture-echo": { type: "stdio", command: "python3", args: [serverScript],
                      env: { FIXTURE_KEY: "env-secret-never-shown" } },
    "github": { type: "streamable-http", url: "https://api.githubcopilot.com/mcp/",
                auth: "oauth", enabled: false },
  },
}, null, 2) + "\n");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-key",
};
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
const readJson = (name) => JSON.parse(readFileSync(join(configDir, name), "utf8"));
const spawns = () => existsSync(marker) ? readFileSync(marker, "utf8").trim().split("\n").filter(Boolean).length : 0;
const toolNames = (req) => (req.tools || []).map((t) => t.function?.name);

try {
  await run("installed", ["mcp", "installed"]);

  const beforeMcp = readFileSync(join(configDir, "mcp.json"), "utf8");
  const beforeCfg = readFileSync(join(configDir, "config.json"), "utf8");
  const dry = await run("dry-run", ["mcp", "disable", "--dry-run", "fixture-echo"]);
  if (!dry.includes("would disable fixture-echo (mcp.json + config.json would be rewritten)")) {
    throw new Error("dry-run line wrong: " + dry);
  }
  if (readFileSync(join(configDir, "mcp.json"), "utf8") !== beforeMcp ||
      readFileSync(join(configDir, "config.json"), "utf8") !== beforeCfg) {
    throw new Error("--dry-run wrote a file");
  }

  const off = await run("disable", ["mcp", "disable", "fixture-echo"]);
  if (!off.startsWith("disabled fixture-echo (mcp.json + config.json)")) {
    throw new Error("disable line wrong: " + off);
  }
  if (readJson("mcp.json").mcpServers["fixture-echo"].enabled !== false ||
      readJson("config.json").mcp["fixture-echo"].enabled !== false) {
    throw new Error("disable did not land in both files");
  }
  if (readJson("mcp.json").mcpServers["fixture-echo"].env.FIXTURE_KEY !== "env-secret-never-shown") {
    throw new Error("disable dropped the env entry");
  }

  await run("chat-disabled", ["chat", "--yes", "--default", "hello"]);
  if (spawns() !== 0) throw new Error("disabled server was spawned");
  if (toolNames(requests[0]).some((n) => n.startsWith("mcp__"))) {
    throw new Error("disabled server's tools were offered");
  }

  // Reinstalling a disabled catalog entry must not re-enable it.
  const reinstall = await run("connect-github", ["mcp", "connect", "github"]);
  if (!reinstall.includes("was disabled and stays disabled")) {
    throw new Error("preserved-disable note missing: " + reinstall);
  }
  if (readJson("mcp.json").mcpServers.github.enabled !== false) {
    throw new Error("reinstall silently re-enabled github");
  }

  const on = await run("enable-json", ["mcp", "enable", "--json", "fixture-echo"]);
  const edit = JSON.parse(on);
  if (edit.enabled !== true || edit.previous_enabled !== false || edit.changed !== true ||
      edit.source !== "both" || edit.files.filter((f) => f.written).length !== 2) {
    throw new Error("enable --json wrong: " + on);
  }
  if ("enabled" in readJson("mcp.json").mcpServers["fixture-echo"] ||
      "enabled" in readJson("config.json").mcp["fixture-echo"]) {
    throw new Error("enable left an enabled key behind");
  }

  const chat = await run("chat-enabled", ["chat", "--yes", "--default", "hello", "again"]);
  if (!chat.includes("[mcp: fixture-echo connected")) {
    throw new Error("re-enabled server did not connect: " + chat);
  }
  if (spawns() !== 1) throw new Error(`expected exactly 1 spawn after enable, got ${spawns()}`);
  if (!toolNames(requests[1]).includes("mcp__fixture-echo__echo")) {
    throw new Error("re-enabled server's tool not offered");
  }

  const nope = await run("unknown", ["mcp", "disable", "nope"], true);
  if (!nope.includes("not installed") || !nope.includes("fixture-echo")) {
    throw new Error("unknown-id refusal wrong: " + nope);
  }
} finally {
  server.close();
}

lines.push("# asserted: --dry-run byte-identical files; disable landed in both files",
           "# and the next turn spawned nothing / offered no MCP tool; reinstalling",
           "# disabled github kept it disabled; enable --json cleared both files and",
           "# the next turn connected (exactly one spawn, marker file)", "");

const shown = lines.join("\n")
  .replaceAll(`127.0.0.1:${port}`, "127.0.0.1:<port>")
  .replaceAll(fixture, "<fixture>")
  .replace(/session [0-9a-f-]{36}/g, "session <id>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Disable / enable an installed MCP server (boc mcp disable|enable)</h1>
<p>Real CLI output against a fixture config, local mock endpoint and a local fixture MCP stdio server. Disable stops automatic connection in headless chat (written into every file naming the server, entry and sign-in kept); enable undoes it. A disabled turn spawns nothing, asserted via the server's spawn marker and the model-side tool list.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "mcp-disable.html");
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
const out = join(root, "docs", "screenshots", "mcp-disable.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2450",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/mcp-disable.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
