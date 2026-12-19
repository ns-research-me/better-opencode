#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-chat.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint + a local fixture MCP stdio
 * server; the developer's real config/keyring are never used).
 * Round 53: a headless turn had no MCP tools at all —
 * `boc mcp connect` installed into mcp.json and only the
 * desktop shell's click-to-connect ever used it. Now build-mode
 * `boc chat` connects every enabled installed server (mcp.json
 * + config.json merged), tools namespaced and permission-gated;
 * plan mode and --no-mcp spawn/contact nothing; a down, broken
 * or unsigned server warns and is skipped.
 * This script asserts: `boc mcp installed` lists enabled /
 * disabled / problem states with secrets counted, not shown;
 * the build turn's tool list (server-side) contains
 * mcp__fixture-echo__echo, the mock model calls it, the tool
 * result round-trips to the second request; the fixture server
 * was spawned exactly once across build + plan + --no-mcp
 * turns (marker file), and neither plan nor --no-mcp offered
 * the MCP tool to the model.
 * Usage: node scripts/screenshot-mcp-chat.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

// Fixture MCP stdio server: appends to a marker file on every
// spawn (so plan/--no-mcp non-spawning is asserted, not
// claimed), then speaks newline JSON-RPC.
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
                                             "properties": {"text": {"type": "string"}},
                                             "required": ["text"]}}]}
    elif method == "tools/call":
        result = {"content": [{"type": "text",
                               "text": "echo: " + msg["params"]["arguments"].get("text", "")}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
`);

const requests = [];
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    const parsed = JSON.parse(body || "{}");
    requests.push(parsed);
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    const usage = "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [], usage: { prompt_tokens: 9, completion_tokens: 4, total_tokens: 13 },
    }) + "\n\n";
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (requests.length === 1) {
      // Build turn, step 1: call the MCP tool.
      res.end(
        chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_echo", type: "function",
          function: { name: "mcp__fixture-echo__echo", arguments: "{\"text\":\"ORCHID-7\"}" } }] }, null) +
        chunk({}, "tool_calls") + usage + "data: [DONE]\n\n",
      );
    } else {
      const reply = requests.length === 2 ? "The echo tool said: echo: ORCHID-7." : "Plain reply, no MCP tools offered.";
      res.end(
        chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: reply }, null) +
        chunk({}, "stop") + usage + "data: [DONE]\n\n",
      );
    }
  });
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

writeFileSync(join(configDir, "config.json"), JSON.stringify({
  default_model: "acme/acme-1",
  providers: [{
    id: "acme", name: "Acme (fixture)",
    base_url: `http://127.0.0.1:${port}/v1`,
    api_key_env: "ACME_API_KEY", models: ["acme-1"],
  }],
}, null, 2) + "\n");
writeFileSync(join(configDir, "mcp.json"), JSON.stringify({
  mcpServers: {
    "fixture-echo": { type: "stdio", command: "python3", args: [serverScript],
                      env: { FIXTURE_KEY: "env-secret-never-shown" } },
    "github": { type: "streamable-http", url: "https://api.githubcopilot.com/mcp/", auth: "oauth" },
    "legacy": { type: "sse", url: "https://example.com/sse" },
    "off": { type: "stdio", command: "never-spawned", enabled: false },
  },
}, null, 2) + "\n");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-key",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  const out = ((r.stderr || "") + (r.stdout || "")).trim();
  lines.push(`$ boc ${args.join(" ")}`, out, `[exit ${r.status}]`, "");
  if (r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${out}`);
  return out;
};
const toolNames = (req) => (req.tools || []).map((t) => t.function?.name);
const spawns = () => existsSync(marker) ? readFileSync(marker, "utf8").trim().split("\n").filter(Boolean).length : 0;

try {
  const installed = await run("installed", ["mcp", "installed"]);
  for (const needle of ["fixture-echo", "enabled", "github", "legacy", "problem", "off", "disabled"]) {
    if (!installed.includes(needle)) throw new Error(`installed list missing ${needle}: ${installed}`);
  }
  if (installed.includes("env-secret-never-shown")) throw new Error("installed list leaked env secret");
  if (spawns() !== 0) throw new Error("installed list spawned a server");

  const build = await run("build", ["chat", "--yes", "--default", "use", "the", "echo", "tool"]);
  if (!build.includes("[mcp: fixture-echo connected — 1 tool(s): mcp__fixture-echo__echo")) {
    throw new Error("connect line missing: " + build);
  }
  if (!build.includes("legacy skipped")) throw new Error("legacy warning missing: " + build);
  if (!build.includes("github skipped")) throw new Error("github unsigned warning missing: " + build);
  if (!build.includes("The echo tool said: echo: ORCHID-7.")) throw new Error("final reply missing: " + build);
  if (!toolNames(requests[0]).includes("mcp__fixture-echo__echo")) {
    throw new Error("MCP tool not offered to model: " + toolNames(requests[0]).join(","));
  }
  const toolMsg = requests[1].messages.find((m) => m.role === "tool");
  if (!toolMsg || !String(toolMsg.content).includes("echo: ORCHID-7")) {
    throw new Error("tool result did not round-trip: " + JSON.stringify(requests[1].messages));
  }
  if (spawns() !== 1) throw new Error(`expected exactly 1 spawn after build, got ${spawns()}`);

  await run("plan", ["chat", "--plan", "--default", "plan", "only"]);
  if (toolNames(requests[2]).some((n) => n.startsWith("mcp__"))) {
    throw new Error("plan mode offered MCP tools");
  }
  await run("no-mcp", ["chat", "--no-mcp", "--default", "plain", "turn"]);
  if (toolNames(requests[3]).some((n) => n.startsWith("mcp__"))) {
    throw new Error("--no-mcp offered MCP tools");
  }
  if (spawns() !== 1) throw new Error(`plan/--no-mcp spawned the server (${spawns()} spawns)`);
  if (requests.length !== 4) throw new Error(`expected 4 requests, got ${requests.length}`);
} finally {
  server.close();
}

lines.push("# asserted server-side: build turn offered mcp__fixture-echo__echo, the tool",
           "# result round-tripped; fixture server spawned exactly once across build +",
           "# plan + --no-mcp (marker file); plan/--no-mcp offered no MCP tools", "");

const shown = lines.join("\n")
  .replaceAll(`127.0.0.1:${port}`, "127.0.0.1:<port>")
  .replaceAll(fixture, "<fixture>")
  .replace(/session [0-9a-f-]{36}/g, "session <id>")
  .replace(/--session [0-9a-f-]{36}/g, "--session <id>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Installed MCP servers in headless chat (boc mcp installed / boc chat)</h1>
<p>Real CLI output against a fixture config, local mock endpoint and a local fixture MCP stdio server. Build mode connects enabled installed servers (tools permission-gated); an unsigned OAuth server and a legacy-SSE entry warn and are skipped; plan mode and --no-mcp spawn nothing (asserted via the server's spawn marker).</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "mcp-chat.html");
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
const out = join(root, "docs", "screenshots", "mcp-chat.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1900",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/mcp-chat.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
