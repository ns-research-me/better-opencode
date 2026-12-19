#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-exclude-tools.png from REAL
 * `boc` output against a throwaway fixture (XDG_CONFIG_HOME + a
 * local mock OpenAI-compatible endpoint + a local fixture MCP
 * stdio server; the developer's real config/keyring are never
 * used).
 * Round 68: `--tools` (round 64) names what to keep, but the
 * common unattended case is "everything except bash/web" —
 * naming that as an allowlist is long and silently omits MCP
 * tools the user wanted. Now `boc chat --exclude-tools <a,b>`
 * (repeatable) registers everything except the named tools;
 * excluded tools are absent, neither offered nor executable, a
 * typo'd exclusion refuses by name, an MCP exclusion validates
 * after connect (and refuses with --plan/--no-mcp, where it
 * could never be checked), and subagent children inherit the
 * denylist. It contradicts --tools/--no-tools.
 * This script asserts: the dry-run preview lists the denylist
 * and would_connect with 0 requests/spawns and no sessions.db;
 * a --yes --exclude-tools bash,web_fetch,web_search turn offers
 * write_file + the MCP tool but not bash/web on the wire and
 * names mode/excluded in the --json session line; a mock model
 * that calls bash anyway gets an unknown-tool error and runs
 * nothing; --exclude-tools search delegates to a child offered
 * no search; excluding the MCP tool connects (to validate) and
 * offers everything else; an unknown MCP exclusion refuses
 * with no model request and no new session; bad combinations
 * refuse with zero requests; --exclude-tools inside a prompt
 * stays prompt text; the API key never appears.
 * Usage: node scripts/screenshot-chat-exclude-tools.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-exclude-tools-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "the launch code is ORCHID-7\n");

// Fixture MCP stdio server with a spawn marker, so "connects
// no MCP server" is asserted, not claimed.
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
const spawns = () => existsSync(marker)
  ? readFileSync(marker, "utf8").trim().split("\n").filter(Boolean).length : 0;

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
    const text = (reply) => chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: reply }, null) + chunk({}, "stop") + "data: [DONE]\n\n";
    const call = (id, name, args) => chunk({ role: "assistant", content: "" }, null) +
      chunk({ tool_calls: [{ index: 0, id, type: "function",
        function: { name, arguments: JSON.stringify(args) } }] }, null) +
      chunk({}, "tool_calls") + "data: [DONE]\n\n";
    const messages = parsed.messages || [];
    const system = messages.find((m) => m.role === "system")?.content || "";
    const user = [...messages].reverse().find((m) => m.role === "user")?.content || "";
    const toolResult = [...messages].reverse().find((m) => m.role === "tool");
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (toolResult) {
      const reply = system.includes("research subagent")
        ? "Child found ORCHID-7 via read_file."
        : "Done. Tool result: " + String(toolResult.content).slice(0, 120);
      res.end(text(reply));
    } else if (system.includes("research subagent")) {
      res.end(call("call_read", "read_file", { path: "notes.txt" }));
    } else if (user.includes("DELEGATE")) {
      res.end(call("call_task", "task",
        { description: "find the code", prompt: "Find the launch code." }));
    } else if (user.includes("READ")) {
      res.end(call("call_read", "read_file", { path: "notes.txt" }));
    } else if (user.includes("TRYBASH")) {
      // Deliberately call an excluded tool: the registry must
      // refuse it as unknown, not execute it.
      res.end(call("call_bash", "bash",
        { command: "touch pwned.txt" }));
    } else if (user.includes("ECHO")) {
      res.end(call("call_echo", "mcp__fixture-echo__echo", { text: "ORCHID-7" }));
    } else {
      res.end(text("Plain reply from the mock."));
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
    "fixture-echo": { type: "stdio", command: "python3", args: [serverScript] },
  },
}, null, 2) + "\n");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-key-never-shown",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, { expectFail = false, show = true } = {}) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
    if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
    lines.push(`[exit ${r.status}]`, "");
  }
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  return r;
};
const toolNames = (req) => (req.tools || []).map((t) => t.function?.name);
const sessionCount = async () => {
  const r = await run("sessions", ["sessions", "--json"], { show: false });
  return JSON.parse(r.stdout).count;
};

try {
  // 1. Preview: denylist + would_connect, nothing run.
  const preview = await run("preview",
    ["chat", "--dry-run", "--exclude-tools", "bash,web_fetch,web_search",
     "--default", "fix it, but no shell or web"]);
  if (!preview.stdout.includes("tools: all except bash, web_fetch, web_search (every other") ||
      !preview.stdout.includes("mcp fixture-echo (stdio): would_connect")) {
    throw new Error("preview tools lines wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || spawns() !== 0 ||
      existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted/spawned/created something");
  }

  // 2. Denylisted --yes turn: bash/web absent on the wire,
  //    write_file + MCP tool still offered, session line
  //    reports mode/excluded, MCP server connected.
  const read = await run("read",
    ["chat", "--json", "--yes", "--exclude-tools", "bash,web_fetch,web_search",
     "--default", "READ the note"]);
  const wire = toolNames(requests[0]);
  for (const absent of ["bash", "web_fetch", "web_search"]) {
    if (wire.includes(absent)) throw new Error(absent + " offered despite exclusion");
  }
  for (const present of ["read_file", "write_file", "task", "mcp__fixture-echo__echo"]) {
    if (!wire.includes(present)) throw new Error(present + " missing from wire: " + wire);
  }
  const sessionLine = JSON.parse(read.stdout.trim().split("\n")[0]);
  if (sessionLine.data.tools_mode !== "denylist" ||
      sessionLine.data.tools_allowed !== null ||
      JSON.stringify(sessionLine.data.tools_excluded) !==
        JSON.stringify(["bash", "web_fetch", "web_search"])) {
    throw new Error("session line tools wrong: " + JSON.stringify(sessionLine));
  }
  if (!read.stdout.includes("ORCHID-7")) throw new Error("read result missing");
  if (spawns() !== 1) throw new Error("denylist turn did not connect MCP");
  lines.push("# (wire check: bash/web_fetch/web_search absent; write_file, task", "#  and mcp__fixture-echo__echo offered; MCP spawns: 1)", "");

  // 3. An excluded tool cannot execute either.
  const tryBash = await run("trybash",
    ["chat", "--yes", "--exclude-tools", "bash", "--default", "TRYBASH a file"]);
  if (existsSync(join(project, "pwned.txt"))) {
    throw new Error("bash executed despite the denylist");
  }
  if (!tryBash.stdout.includes("unknown tool")) {
    throw new Error("unknown-tool refusal not fed back: " + tryBash.stdout);
  }
  lines.push("# (asserted: pwned.txt was not created)", "");

  // 4. Delegation inherits the denylist: child has no search.
  const beforeDelegate = requests.length;
  const delegate = await run("delegate",
    ["chat", "--yes", "--exclude-tools", "search", "--default", "DELEGATE the lookup"]);
  const parentWire = toolNames(requests[beforeDelegate]);
  const childWire = toolNames(requests[beforeDelegate + 1]);
  if (parentWire.includes("search") || !parentWire.includes("task")) {
    throw new Error("parent wire tools wrong: " + parentWire.join(","));
  }
  if (childWire.includes("search") || !childWire.includes("read_file")) {
    throw new Error("child wire tools wrong: " + childWire.join(","));
  }
  if (!delegate.stdout.includes("Child found ORCHID-7")) {
    throw new Error("child report missing: " + delegate.stdout);
  }
  lines.push("# (wire check: parent and child both offered no search;", "#  child still offered read_file)", "");

  // 5. Excluding the MCP tool connects to validate it, then
  //    offers everything else (bash included).
  const spawnsBefore = spawns();
  const beforeExcludeMcp = requests.length;
  await run("exclude-mcp",
    ["chat", "--yes", "--exclude-tools", "mcp__fixture-echo__echo",
     "--default", "just chat"]);
  if (spawns() !== spawnsBefore + 1) throw new Error("MCP exclusion did not connect to validate");
  const excludeWire = toolNames(requests[beforeExcludeMcp]);
  if (excludeWire.includes("mcp__fixture-echo__echo") || !excludeWire.includes("bash")) {
    throw new Error("exclude-mcp wire wrong: " + excludeWire.join(","));
  }
  lines.push("# (wire check: mcp__fixture-echo__echo absent, bash offered)", "");

  // 6. Unknown MCP exclusion: refused after connect, before
  //    the session/model — no request, no new session. A typo
  //    here must never silently leave the tool registered.
  const sessionsBefore = await sessionCount();
  const requestsBefore = requests.length;
  const unknownMcp = await run("unknown-mcp",
    ["chat", "--yes", "--exclude-tools", "mcp__fixture-echo__nope",
     "--default", "ECHO it"],
    { expectFail: true });
  if (!unknownMcp.stderr.includes("--exclude-tools names tool(s) this turn does not have: mcp__fixture-echo__nope")) {
    throw new Error("unknown MCP refusal wrong: " + unknownMcp.stderr);
  }
  if (requests.length !== requestsBefore) throw new Error("refusal contacted the model");
  if ((await sessionCount()) !== sessionsBefore) throw new Error("refusal created a session");

  // 7. Bad combinations refuse before anything runs; plan +
  //    mutating exclusion is fine (absent either way).
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["typo", ["chat", "--exclude-tools", "bas", "--default", "go"], "unknown tool"],
    ["alias", ["chat", "--exclude-tools", "read", "--default", "go"], "did you mean read_file"],
    ["plan-mcp", ["chat", "--plan", "--exclude-tools", "mcp__fixture-echo__echo",
      "--default", "go"], "could never be checked"],
    ["contradiction", ["chat", "--tools", "read_file", "--exclude-tools", "bash",
      "--default", "go"], "contradicts --tools/--no-tools"],
    ["dup", ["chat", "--exclude-tools", "bash,bash", "--default", "go"], "twice"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  const planPreview = await run("plan-preview",
    ["chat", "--dry-run", "--plan", "--exclude-tools", "bash", "--default", "look only"]);
  if (!planPreview.stdout.includes("tools: all except bash")) {
    throw new Error("plan preview wrong: " + planPreview.stdout);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");

  // 8. Inside the prompt, --exclude-tools is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--default", "explain", "--exclude-tools", "bash"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const last = requests[requests.length - 1];
  if (!JSON.stringify(last.messages).includes("explain --exclude-tools bash") ||
      !toolNames(last).includes("bash")) {
    throw new Error("prompt did not reach the model verbatim/unrestricted");
  }
} finally {
  server.close();
}

lines.push("# asserted: preview listed the denylist + would_connect with",
           "# 0 requests/spawns and no sessions.db; --exclude-tools",
           "# bash,web_fetch,web_search offered write_file/task/MCP but",
           "# not bash/web, session line mode=denylist; an excluded bash",
           "# call was refused as unknown and ran nothing; the child",
           "# inherited the denylist (no search); excluding the MCP tool",
           "# connected to validate and offered everything else; an",
           "# unknown MCP exclusion refused with no request/session;",
           "# bad combinations refused, plan+bash exclusion previewed;",
           "# --exclude-tools in a prompt stayed prompt text; key absent", "");

const shown = lines.join("\n")
  .replaceAll(`127.0.0.1:${port}`, "127.0.0.1:<port>")
  .replaceAll(fixture, "<fixture>")
  .replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "<session-id>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Tool denylist (boc chat --exclude-tools)</h1>
<p>Real CLI output against a fixture config, local mock endpoint and fixture MCP server. Everything except the named tools is registered — excluded tools are absent, neither offered nor executable; MCP exclusions validate after connect, and subagent children inherit the denylist.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-exclude-tools.html");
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
const out = join(root, "docs", "screenshots", "chat-exclude-tools.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4200",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-exclude-tools.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
