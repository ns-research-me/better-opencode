#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-check.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * fixture MCP stdio server; the developer's real config/keyring
 * are never used — no OAuth server is probed here).
 * Round 56: the only way to learn whether an installed MCP
 * server actually connects was a chat turn. `boc mcp check`
 * probes initialize + tools/list through the same client chat
 * builds. This script asserts: check-all exits 1 with ok /
 * problem / error / skipped_disabled side by side and spawns
 * ONLY the enabled stdio server (marker file), calling no tool
 * (method log); --json shape for one server; a named disabled
 * server is probed once and stays disabled; unknown id and
 * bad/misplaced --timeout refused; config files byte-identical
 * after every check; the env secret never appears.
 * Usage: node scripts/screenshot-mcp-check.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-check-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

const marker = join(fixture, "spawns.txt");
const methods = join(fixture, "methods.txt");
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
    with open(${JSON.stringify(methods)}, "a") as f:
        f.write(str(msg.get("method")) + "\\n")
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

// One of each state: enabled stdio (env secret), disabled stdio
// (same script — a spawn would prove the off switch was ignored),
// broken (no command), down (missing binary), remote-down
// (loopback port nothing listens on, no auth/keyring involved).
writeFileSync(join(configDir, "mcp.json"), JSON.stringify({
  mcpServers: {
    "fixture-echo": { type: "stdio", command: "python3", args: [serverScript],
                      env: { FIXTURE_KEY: "env-secret-never-shown" } },
    "off": { type: "stdio", command: "python3", args: [serverScript], enabled: false },
    "broken": { type: "stdio" },
    "down": { type: "stdio", command: "/nonexistent/boc-no-such-server" },
    "remote-down": { type: "streamable-http", url: "http://127.0.0.1:9/mcp" },
  },
}, null, 2) + "\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, expectFail = false, runEnv = env) => {
  const r = await execFileAsync(boc, args, { env: runEnv, encoding: "utf8", cwd: project, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  const out = ((r.stderr || "") + (r.stdout || "")).trim();
  lines.push(`$ boc ${args.join(" ")}`, out, `[exit ${r.status}]`, "");
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${out}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure: ${out}`);
  if (out.includes("env-secret-never-shown")) throw new Error(`${label} leaked the env secret`);
  return out;
};
const spawns = () => existsSync(marker) ? readFileSync(marker, "utf8").trim().split("\n").filter(Boolean).length : 0;
const before = readFileSync(join(configDir, "mcp.json"), "utf8");

const all = await run("check-all", ["mcp", "check"], true);
for (const needle of ["ok      fixture-echo", "tools: mcp__fixture-echo__echo",
                      "problem broken", "error   down", "error   remote-down",
                      "skip    off", "checked 5 server(s): 1 ok, 3 failed, 1 skipped",
                      "no tool was called"]) {
  if (!all.includes(needle)) throw new Error(`check-all missing ${needle}: ${all}`);
}
if (spawns() !== 1) throw new Error(`check-all spawned ${spawns()} servers, expected only fixture-echo`);

const one = await run("check-json", ["mcp", "check", "--json", "--timeout", "30", "fixture-echo"]);
const report = JSON.parse(one);
if (report.action !== "check" || report.ok !== true || report.timeout_secs !== 30 ||
    report.servers[0].status !== "ok" || report.servers[0].server.name !== "fixture-echo" ||
    report.servers[0].tools[0].agent_name !== "mcp__fixture-echo__echo" ||
    report.servers[0].tools[0].read_only_hint !== true) {
  throw new Error("check --json wrong: " + one);
}
if (spawns() !== 2) throw new Error("named check did not spawn exactly once");

// Naming a disabled server probes it once — and it stays disabled.
const off = await run("check-off", ["mcp", "check", "off"]);
if (!off.includes("stays disabled") || !off.includes("boc mcp enable off")) {
  throw new Error("named disabled check wrong: " + off);
}
if (spawns() !== 3) throw new Error("named disabled check did not spawn exactly once");
const installed = await run("installed-after", ["mcp", "installed"]);
if (!/off\s+stdio\s+disabled/.test(installed)) throw new Error("off no longer disabled: " + installed);

const nope = await run("unknown", ["mcp", "check", "nope"], true);
if (!nope.includes("not installed") || !nope.includes("fixture-echo")) {
  throw new Error("unknown-id refusal wrong: " + nope);
}
const badTimeout = await run("bad-timeout", ["mcp", "check", "--timeout", "0"], true);
if (!badTimeout.includes("between 1 and 300")) throw new Error("timeout refusal wrong: " + badTimeout);
const misplaced = await run("misplaced-timeout", ["mcp", "installed", "--timeout", "5"], true);
if (!misplaced.includes("--timeout only applies")) throw new Error("misplaced refusal wrong: " + misplaced);
if (spawns() !== 3) throw new Error("a refusal spawned a server");

// Empty library: labelled zero, exit 0.
const emptyEnv = { ...env, HOME: join(fixture, "empty"), XDG_CONFIG_HOME: join(fixture, "empty-config") };
mkdirSync(join(fixture, "empty-config", "better-opencode"), { recursive: true });
const empty = await run("check-empty", ["mcp", "check", "--json"], false, emptyEnv);
const emptyReport = JSON.parse(empty);
if (emptyReport.count !== 0 || emptyReport.ok !== true) throw new Error("empty check wrong: " + empty);

if (readFileSync(join(configDir, "mcp.json"), "utf8") !== before) {
  throw new Error("a check wrote mcp.json");
}
const called = readFileSync(methods, "utf8");
if (called.includes("tools/call")) throw new Error("check called a tool: " + called);
if (!called.includes("initialize") || !called.includes("tools/list")) {
  throw new Error("check did not handshake/list: " + called);
}

lines.push("# asserted: check-all spawned only the enabled stdio server, no",
           "# tools/call in the method log; named disabled probed once and stayed",
           "# disabled; refusals spawned nothing; mcp.json byte-identical", "");

const shown = lines.join("\n")
  .replaceAll(fixture, "<fixture>")
  .replace(/\(\d+ ms/g, "(<ms> ms")
  .replace(/"elapsed_ms": \d+/g, '"elapsed_ms": <ms>');
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Probe installed MCP servers (boc mcp check)</h1>
<p>Real CLI output against a fixture config and a local fixture MCP stdio server. Check runs initialize + tools/list through the same client chat builds — no tool called, no model contacted, nothing written. Disabled servers are skipped in a bulk check and probed once when named; exit 1 when any checked server fails.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "mcp-check.html");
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
const out = join(root, "docs", "screenshots", "mcp-check.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,3400",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/mcp-check.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
