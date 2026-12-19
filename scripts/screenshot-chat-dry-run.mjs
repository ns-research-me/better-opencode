#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-dry-run.png from REAL `boc chat`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint + a fixture MCP stdio server;
 * the developer's real config/keyring are never used).
 * Round 60: every destructive CLI surface had a dry-run preview
 * except the turn itself — the one that spends model calls,
 * spawns MCP servers, runs hooks and stores a session. Now
 * `boc chat --dry-run` resolves and validates everything a turn
 * would use (provider/model/key source, session, slash command,
 * @mentions, images, loaded context, MCP would-connect list,
 * permission posture) and prints that preview instead, sizes
 * and names only — prompt/mention/context content never echoed.
 * This script asserts: a fresh preview creates no sessions.db,
 * contacts the mock zero times and spawns no MCP server
 * (marker file); --json is one preview object (plan mode skips
 * MCP); after one real turn, a continued-session preview stores
 * nothing (message count, request count and spawn count all
 * unchanged); --worktree and duplicate refusals run nothing;
 * API key, MCP env secret, prompt and mention content are
 * absent from every preview.
 * Usage: node scripts/screenshot-chat-dry-run.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-dry-run-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "the launch code is ORCHID-7\n");
writeFileSync(join(project, "AGENTS.md"), "Fixture instructions: be terse.\n");
writeFileSync(join(project, "task.md"),
  "Read @notes.txt and use PROMPT-SECRET-9 in your answer.\n");

// Fixture MCP stdio server: marker file on every spawn, so
// "preview spawned nothing" is asserted, not claimed.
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
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
`);
const spawns = () => existsSync(marker)
  ? readFileSync(marker, "utf8").split("\n").filter(Boolean).length : 0;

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
    const usage = "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [], usage: { prompt_tokens: 9, completion_tokens: 4, total_tokens: 13 },
    }) + "\n\n";
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(
      chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: "Hi from the mock." }, null) +
      chunk({}, "stop") + usage + "data: [DONE]\n\n",
    );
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
    "legacy": { type: "sse", url: "https://example.com/sse" },
    "off": { type: "stdio", command: "never-spawned", enabled: false },
  },
}, null, 2) + "\n");
const configBefore = readFileSync(join(configDir, "config.json"), "utf8");
const mcpBefore = readFileSync(join(configDir, "mcp.json"), "utf8");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-key-never-shown",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, { expectFail = false, show = true } = {}) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 30000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  for (const secret of ["fixture-key-never-shown", "env-secret-never-shown"]) {
    if ((r.stdout + r.stderr).includes(secret)) throw new Error(`${label} leaked ${secret}`);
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
const assertPreviewClean = (label, r) => {
  for (const content of ["ORCHID-7", "PROMPT-SECRET-9", "Fixture instructions"]) {
    if (r.stdout.includes(content)) {
      throw new Error(`${label} echoed content ${content} in the preview`);
    }
  }
};

try {
  // 1. Fresh preview: no database, no request, no spawn.
  const fresh = await run("fresh",
    ["chat", "--dry-run", "--default", "--prompt-file", "task.md"]);
  assertPreviewClean("fresh", fresh);
  for (const want of ["dry run — nothing was contacted",
      "provider: acme/acme-1", "key: env ACME_API_KEY",
      "mention @notes.txt: included", "session: would create",
      "mcp fixture-echo (stdio): would_connect",
      "mcp legacy (sse): skipped_problem",
      "mcp off (stdio): skipped_disabled",
      "permissions: ask decisions prompt on stdin"]) {
    if (!fresh.stdout.includes(want)) throw new Error(`fresh preview missing ${want}:\n${fresh.stdout}`);
  }
  if (existsSync(join(configDir, "sessions.db"))) {
    throw new Error("fresh preview created sessions.db");
  }
  if (requests.length !== 0 || spawns() !== 0) {
    throw new Error(`fresh preview contacted/spawned: ${requests.length} requests, ${spawns()} spawns`);
  }

  // 2. --json preview: one object, plan mode skips MCP.
  const plan = await run("plan",
    ["chat", "--json", "--dry-run", "--plan", "--default", "plan the fix"]);
  assertPreviewClean("plan", plan);
  const preview = JSON.parse(plan.stdout);
  if (preview.dry_run !== true || preview.mode !== "plan" ||
      preview.contacted_model !== false || preview.spawned_mcp !== false ||
      preview.stored_session !== false || preview.ran_hooks !== false) {
    throw new Error("plan preview flags wrong: " + plan.stdout);
  }
  const echo = preview.mcp.servers.find((s) => s.id === "fixture-echo");
  if (echo.action !== "skipped_plan_mode") {
    throw new Error("plan preview MCP action wrong: " + JSON.stringify(echo));
  }
  if (requests.length !== 0 || spawns() !== 0 ||
      existsSync(join(configDir, "sessions.db"))) {
    throw new Error("plan preview contacted/spawned/created something");
  }

  // 3. One real turn, so there is a session to continue.
  await run("real", ["chat", "--yes", "--default", "say hi"], { show: false });
  if (requests.length !== 1 || spawns() !== 1) {
    throw new Error(`real turn: ${requests.length} requests, ${spawns()} spawns`);
  }
  const listed = JSON.parse((await run("list", ["sessions", "--json"], { show: false })).stdout);
  const session = listed.sessions[0];
  if (!session || session.messages !== 2) {
    throw new Error("unexpected session list: " + JSON.stringify(listed));
  }
  lines.push("# (one real turn ran: 1 request, 1 MCP spawn, session stored with 2 messages)", "");

  // 4. Continued preview stores nothing.
  const cont = await run("continue",
    ["chat", "--json", "--dry-run", "--session", session.id,
     "--default", "next step, PROMPT-SECRET-9"]);
  assertPreviewClean("continue", cont);
  const contPreview = JSON.parse(cont.stdout);
  if (contPreview.session.action !== "continue" ||
      contPreview.session.id !== session.id ||
      contPreview.session.prior_messages !== 2) {
    throw new Error("continue preview wrong: " + cont.stdout);
  }
  const relisted = JSON.parse((await run("relist", ["sessions", "--json"], { show: false })).stdout);
  if (relisted.sessions.length !== 1 || relisted.sessions[0].messages !== 2) {
    throw new Error("continue preview stored something: " + JSON.stringify(relisted));
  }
  if (requests.length !== 1 || spawns() !== 1) {
    throw new Error("continue preview contacted/spawned something");
  }

  // 5. Refusals run nothing.
  const worktree = await run("worktree",
    ["chat", "--dry-run", "--worktree", "x", "--default", "go"],
    { expectFail: true });
  if (!worktree.stderr.includes("--dry-run cannot combine with --worktree")) {
    throw new Error("worktree refusal wrong: " + worktree.stderr);
  }
  const dup = await run("dup",
    ["chat", "--dry-run", "--dry-run", "--default", "go"],
    { expectFail: true });
  if (!dup.stderr.includes("--dry-run given twice")) {
    throw new Error("duplicate refusal wrong: " + dup.stderr);
  }
  if (requests.length !== 1 || spawns() !== 1) {
    throw new Error("a refusal contacted/spawned something");
  }
  if (readFileSync(join(configDir, "config.json"), "utf8") !== configBefore ||
      readFileSync(join(configDir, "mcp.json"), "utf8") !== mcpBefore) {
    throw new Error("config/mcp files changed");
  }
} finally {
  server.close();
}

lines.push("# asserted: fresh preview created no sessions.db, 0 requests,",
           "# 0 MCP spawns; --json preview is one object, plan skips MCP;",
           "# continued preview stored nothing (2 messages, counts unchanged);",
           "# worktree/duplicate refused; key/env-secret/prompt/mention/",
           "# instruction content absent from every preview", "");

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
</style><main><h1>Preview a turn before it runs (boc chat --dry-run)</h1>
<p>Real CLI output against a fixture config, local mock endpoint and fixture MCP server. The preview resolves provider/model/key source, prompt expansion, mentions, session, context, MCP would-connect list and permission posture — contacting, spawning, running and storing nothing, and echoing no prompt or file content.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-dry-run.html");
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
const out = join(root, "docs", "screenshots", "chat-dry-run.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-dry-run.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
