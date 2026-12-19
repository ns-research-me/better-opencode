#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-tools.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint + a local fixture MCP stdio
 * server; the developer's real config/keyring are never used).
 * Round 64: an unattended `--yes` turn was offered every
 * built-in plus every connected MCP tool, and the permission
 * gate was the only narrowing. Now `boc chat --tools <a,b>`
 * (repeatable) registers only the named tools — the rest are
 * absent, neither offered nor executable — and `--no-tools`
 * is pure chat. Unknown names refuse by name, a mutating name
 * in plan mode refuses instead of silently dropping, an MCP
 * name validates after connect before the session/model, an
 * allowlist naming no MCP tool connects no MCP server, and
 * the filter narrows subagent children too.
 * This script asserts: the dry-run preview lists the allowlist
 * and skipped_tool_filter with 0 requests/spawns and no
 * sessions.db; a --tools read_file turn offers exactly
 * [read_file] on the wire, names it in the --json session
 * line, and spawns no MCP server; a mock model that calls
 * write_file anyway (not offered) gets an unknown-tool error
 * and writes nothing; --no-tools sends no tools field;
 * --tools task,search delegates to a child offered exactly
 * [search]; --tools mcp__fixture-echo__echo connects and
 * offers exactly that tool; an unknown MCP name refuses
 * after connect with no model request and no new session;
 * bad combinations refuse with zero requests; --tools inside
 * a prompt stays prompt text; the API key never appears.
 * Usage: node scripts/screenshot-chat-tools.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-tools-shot-"));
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
        ? "Child found ORCHID-7 via search."
        : "Done. Tool result: " + String(toolResult.content).slice(0, 120);
      res.end(text(reply));
    } else if (system.includes("research subagent")) {
      res.end(call("call_search", "search", { pattern: "ORCHID" }));
    } else if (user.includes("DELEGATE")) {
      res.end(call("call_task", "task",
        { description: "find the code", prompt: "Find the launch code." }));
    } else if (user.includes("READ")) {
      res.end(call("call_read", "read_file", { path: "notes.txt" }));
    } else if (user.includes("TRYWRITE")) {
      // Deliberately call a tool that was not offered: the
      // registry must refuse it as unknown, not execute it.
      res.end(call("call_write", "write_file",
        { path: "pwned.txt", content: "should never land" }));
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
  // 1. Preview: allowlist + skipped_tool_filter, nothing run.
  const preview = await run("preview",
    ["chat", "--dry-run", "--tools", "read_file,search", "--default", "look around"]);
  if (!preview.stdout.includes("tools: only read_file, search (no MCP server connects") ||
      !preview.stdout.includes("mcp fixture-echo (stdio): skipped_tool_filter")) {
    throw new Error("preview tools lines wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || spawns() !== 0 ||
      existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted/spawned/created something");
  }

  // 2. Allowlisted turn: exactly [read_file] on the wire, the
  //    session line names it, no MCP spawn.
  const read = await run("read",
    ["chat", "--json", "--yes", "--tools", "read_file", "--default", "READ the note"]);
  if (JSON.stringify(toolNames(requests[0])) !== JSON.stringify(["read_file"])) {
    throw new Error("wire tools wrong: " + toolNames(requests[0]).join(","));
  }
  const sessionLine = JSON.parse(read.stdout.trim().split("\n")[0]);
  if (sessionLine.data.tools_restricted !== true ||
      JSON.stringify(sessionLine.data.tools_allowed) !== JSON.stringify(["read_file"])) {
    throw new Error("session line tools wrong: " + JSON.stringify(sessionLine));
  }
  if (!read.stdout.includes("ORCHID-7")) throw new Error("read result missing");
  if (spawns() !== 0) throw new Error("allowlist without MCP spawned a server");
  lines.push("# (wire check: tools offered were exactly [read_file]; MCP spawns: 0)", "");

  // 3. A tool that was not offered cannot execute either.
  const tryWrite = await run("trywrite",
    ["chat", "--yes", "--tools", "search", "--default", "TRYWRITE a file"]);
  if (existsSync(join(project, "pwned.txt"))) {
    throw new Error("write_file executed despite the allowlist");
  }
  if (!tryWrite.stdout.includes("unknown tool")) {
    throw new Error("unknown-tool refusal not fed back: " + tryWrite.stdout);
  }
  lines.push("# (asserted: pwned.txt was not created)", "");

  // 4. --no-tools: no tools field on the wire at all.
  await run("no-tools", ["chat", "--yes", "--no-tools", "--default", "just chat"]);
  const noToolsReq = requests[requests.length - 1];
  if ("tools" in noToolsReq) throw new Error("--no-tools still sent tools");
  if (!JSON.stringify(noToolsReq.messages).includes("No tools are available")) {
    throw new Error("system prompt did not say no tools");
  }
  if (spawns() !== 0) throw new Error("--no-tools spawned a server");
  lines.push("# (wire check: no tools field sent; MCP spawns still 0)", "");

  // 5. Delegation inherits the filter: child offered [search].
  const beforeDelegate = requests.length;
  const delegate = await run("delegate",
    ["chat", "--yes", "--tools", "task,search", "--default", "DELEGATE the search"]);
  const parentReq = requests[beforeDelegate];
  const childReq = requests[beforeDelegate + 1];
  if (JSON.stringify(toolNames(parentReq)) !== JSON.stringify(["search", "task"])) {
    throw new Error("parent wire tools wrong: " + toolNames(parentReq).join(","));
  }
  if (JSON.stringify(toolNames(childReq)) !== JSON.stringify(["search"])) {
    throw new Error("child wire tools wrong: " + toolNames(childReq).join(","));
  }
  if (!delegate.stdout.includes("Child found ORCHID-7")) {
    throw new Error("child report missing: " + delegate.stdout);
  }
  lines.push("# (wire check: parent offered [search, task], child offered exactly [search])", "");

  // 6. Naming an MCP tool connects and offers exactly it.
  const beforeEcho = requests.length;
  await run("echo",
    ["chat", "--yes", "--tools", "mcp__fixture-echo__echo", "--default", "ECHO it"]);
  if (spawns() !== 1) throw new Error(`expected 1 MCP spawn, got ${spawns()}`);
  if (JSON.stringify(toolNames(requests[beforeEcho])) !==
      JSON.stringify(["mcp__fixture-echo__echo"])) {
    throw new Error("echo wire tools wrong: " + toolNames(requests[beforeEcho]).join(","));
  }
  lines.push("# (wire check: tools offered were exactly [mcp__fixture-echo__echo])", "");

  // 7. Unknown MCP name: refused after connect, before the
  //    session/model — no request, no new session.
  const sessionsBefore = await sessionCount();
  const requestsBefore = requests.length;
  const unknownMcp = await run("unknown-mcp",
    ["chat", "--yes", "--tools", "mcp__fixture-echo__nope", "--default", "ECHO it"],
    { expectFail: true });
  if (!unknownMcp.stderr.includes("does not have: mcp__fixture-echo__nope")) {
    throw new Error("unknown MCP refusal wrong: " + unknownMcp.stderr);
  }
  if (requests.length !== requestsBefore) throw new Error("refusal contacted the model");
  if ((await sessionCount()) !== sessionsBefore) throw new Error("refusal created a session");

  // 8. Bad combinations refuse before anything runs.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["typo", ["chat", "--tools", "reed_file", "--default", "go"], "unknown tool"],
    ["alias", ["chat", "--tools", "read", "--default", "go"], "did you mean read_file"],
    ["plan-bash", ["chat", "--plan", "--tools", "bash", "--default", "go"],
      "plan mode never offers"],
    ["contradiction", ["chat", "--no-tools", "--tools", "read_file", "--default", "go"],
      "contradict each other"],
    ["dup", ["chat", "--tools", "search,search", "--default", "go"], "twice"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");

  // 9. Inside the prompt, --tools is a word (unrestricted).
  const literal = await run("literal",
    ["chat", "--yes", "--default", "explain", "--tools", "bash"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const last = requests[requests.length - 1];
  if (!JSON.stringify(last.messages).includes("explain --tools bash") ||
      !toolNames(last).includes("bash") ||
      !toolNames(last).includes("mcp__fixture-echo__echo")) {
    throw new Error("prompt did not reach the model verbatim/unrestricted");
  }
} finally {
  server.close();
}

lines.push("# asserted: preview listed the allowlist + skipped_tool_filter with",
           "# 0 requests/spawns and no sessions.db; --tools read_file offered",
           "# exactly [read_file] and spawned no MCP server; an unoffered",
           "# write_file call was refused as unknown and wrote nothing;",
           "# --no-tools sent no tools field; --tools task,search gave the",
           "# child exactly [search]; naming the MCP tool connected and",
           "# offered exactly it; an unknown MCP name refused with no request",
           "# and no new session; bad combinations refused; --tools in a",
           "# prompt stayed prompt text; key absent", "");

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
</style><main><h1>Tool allowlist (boc chat --tools / --no-tools)</h1>
<p>Real CLI output against a fixture config, local mock endpoint and fixture MCP server. Only the named tools are registered — the rest are absent, neither offered nor executable; naming no MCP tool connects no MCP server, and subagent children inherit the filter.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-tools.html");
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
const out = join(root, "docs", "screenshots", "chat-tools.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4450",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-tools.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
