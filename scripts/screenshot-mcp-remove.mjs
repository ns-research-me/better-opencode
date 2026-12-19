#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-remove.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint + a local fixture MCP stdio
 * server; the developer's real config/keyring are never used —
 * --forget-sign-in is only ever previewed here, never run with
 * --yes, so no real keyring is touched).
 * Round 55: uninstalling an MCP server meant hand-editing
 * mcp.json/config.json (files that can hold env/header secrets),
 * and deleting from one file left the twin behind.
 * `boc mcp remove <id>` previews by default, `--yes` removes
 * from every file naming it. This script asserts: the preview
 * writes nothing (file bytes compared) and names what would be
 * lost by count; --yes --json removes from BOTH files, other
 * entries preserved; the next chat turn spawns nothing and
 * offers no MCP tool; a catalog preview names the reinstall
 * route and the sign-in choice; unknown/contradictory refusals.
 * Usage: node scripts/screenshot-mcp-remove.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-remove-shot-"));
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
  const preview = await run("preview", ["mcp", "remove", "fixture-echo"]);
  if (!preview.includes("would remove fixture-echo from mcp.json + config.json") ||
      !preview.includes("1 env value(s), 1 command arg(s) would be deleted") ||
      !preview.includes("custom/imported entry") ||
      !preview.includes("boc mcp remove --yes fixture-echo")) {
    throw new Error("preview wrong: " + preview);
  }
  if (readFileSync(join(configDir, "mcp.json"), "utf8") !== beforeMcp ||
      readFileSync(join(configDir, "config.json"), "utf8") !== beforeCfg) {
    throw new Error("preview wrote a file");
  }

  const done = await run("remove-json", ["mcp", "remove", "--yes", "--json", "fixture-echo"]);
  const edit = JSON.parse(done);
  if (edit.removed !== true || edit.dry_run !== false || edit.catalog !== false ||
      edit.source !== "both" || edit.sign_in !== "kept" ||
      edit.files.filter((f) => f.written).length !== 2) {
    throw new Error("remove --json wrong: " + done);
  }
  if ("fixture-echo" in readJson("mcp.json").mcpServers ||
      "fixture-echo" in readJson("config.json").mcp) {
    throw new Error("entry survived in a file");
  }
  if (!readJson("mcp.json").mcpServers.github) throw new Error("github entry lost");

  await run("installed-after", ["mcp", "installed"]);
  await run("chat-after", ["chat", "--yes", "--default", "hello"]);
  if (spawns() !== 0) throw new Error("removed server was spawned");
  if (toolNames(requests[0]).some((n) => n.startsWith("mcp__"))) {
    throw new Error("removed server's tools were offered");
  }

  // Catalog entry: reinstall route + sign-in choice named.
  // Preview only — --forget-sign-in with --yes would touch the
  // real OS keyring, which this fixture must never do.
  const gh = await run("preview-github", ["mcp", "remove", "--forget-sign-in", "github"]);
  if (!gh.includes("catalog entry") || !gh.includes("boc mcp connect github") ||
      !gh.includes("preview does not read the keyring") ||
      !gh.includes("currently disabled")) {
    throw new Error("github preview wrong: " + gh);
  }
  if (!readJson("mcp.json").mcpServers.github) throw new Error("preview removed github");

  const nope = await run("unknown", ["mcp", "remove", "--yes", "nope"], true);
  if (!nope.includes("not installed") || !nope.includes("github")) {
    throw new Error("unknown-id refusal wrong: " + nope);
  }
  const contra = await run("contradiction", ["mcp", "remove", "--dry-run", "--yes", "github"], true);
  if (!contra.includes("contradict each other")) {
    throw new Error("contradiction refusal wrong: " + contra);
  }
} finally {
  server.close();
}

lines.push("# asserted: preview byte-identical files; --yes removed from both files",
           "# (other entries kept) and the next turn spawned nothing / offered no",
           "# MCP tool; catalog + forget-sign-in preview only (keyring untouched)", "");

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
</style><main><h1>Remove an installed MCP server (boc mcp remove)</h1>
<p>Real CLI output against a fixture config, local mock endpoint and a local fixture MCP stdio server. Remove previews by default (what would be lost, by count); --yes deletes the entry from every file naming it. The turn after removal spawns nothing, asserted via the server's spawn marker and the model-side tool list. --forget-sign-in is previewed only here so no real keyring is touched.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "mcp-remove.html");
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
const out = join(root, "docs", "screenshots", "mcp-remove.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2600",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/mcp-remove.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
