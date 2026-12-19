#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-parallel-tool-calls.png
 * from REAL `boc` output against a throwaway fixture
 * (XDG_CONFIG_HOME + a local mock OpenAI-compatible
 * endpoint; the developer's real config/keyring are never
 * used).
 * Round 77: `boc chat --parallel-tool-calls <true|false>`
 * asks whether the model may emit several tool calls in
 * one completion (false = one at a time, for models that
 * mishandle parallel calls); `parallel_tool_calls` in
 * config.json (twelfth settable scalar key) is a standing
 * default the desktop shell honours too, a flag wins.
 * Opt-in only: unset sends no field, because some
 * endpoints reject it; false is a real stored value,
 * distinct from absent. The field rides only calls that
 * offer tools — a --no-tools turn (like a compaction
 * summary) never carries it. Honest limit: it is a
 * request, not local enforcement; a provider may ignore
 * or reject it, and several calls returned anyway run as
 * before. Only the wire field is asserted here.
 * This script asserts: config set false stores false
 * (repeat is a no-op) and show reports it; the dry-run
 * preview reports value+source and contacts nothing; a
 * default turn sends false on the wire (tools offered)
 * and names source "config" in the --json session line;
 * a true flag overrides it; a --no-tools turn sends
 * neither tools nor the field; after unset no field is
 * sent; bad flags (False, no, duplicate) are refused
 * with zero requests; --parallel-tool-calls inside a
 * prompt stays prompt text; the API key never appears.
 * Usage: node scripts/screenshot-chat-parallel-tool-calls.mjs */
import { execFile, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-parallel-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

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
    res.end(chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: "Plain reply from the mock." }, null) +
      chunk({}, "stop") + "data: [DONE]\n\n");
  });
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

const configPath = join(configDir, "config.json");
const writeConfig = (extra) => writeFileSync(configPath, JSON.stringify({
  default_model: "acme/acme-1",
  providers: [{
    id: "acme", name: "Acme (fixture)",
    base_url: `http://127.0.0.1:${port}/v1`,
    api_key_env: "ACME_API_KEY", models: ["acme-1"],
  }],
  ...extra,
}, null, 2) + "\n");
writeConfig({});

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
const jsonLines = (r) => r.stdout.trim().split("\n").filter(Boolean).map((l) => JSON.parse(l));

try {
  // 1. Standing default via boc config set: false is
  //    stored (absent would send no field at all), a
  //    repeat is a no-op, show reports it.
  await run("set-false", ["config", "set", "parallel_tool_calls", "false"]);
  const { readFileSync } = await import("node:fs");
  if (!readFileSync(configPath, "utf8").includes('"parallel_tool_calls": false')) {
    throw new Error("config set false did not store false");
  }
  const repeat = await run("set-false-again",
    ["config", "set", "parallel_tool_calls", "false"]);
  if (!repeat.stdout.includes("already that way")) {
    throw new Error("repeat set false was not a no-op: " + repeat.stdout);
  }
  const show = await run("show", ["config", "show"]);
  if (!show.stdout.includes("parallel_tool_calls: false")) {
    throw new Error("config show parallel line wrong:\n" + show.stdout);
  }

  // 2. Preview reports value + source, contacts/creates
  //    nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--default", "do the thing"]);
  if (!preview.stdout.includes("parallel_tool_calls false (from config)")) {
    throw new Error("preview parallel line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 3. Default turn: false on the wire (tools offered) +
  //    session line source config.
  const fromConfig = await run("from-config",
    ["chat", "--json", "--yes", "--no-mcp", "--default", "hello"]);
  const wire1 = requests[requests.length - 1];
  if (wire1.parallel_tool_calls !== false || !Array.isArray(wire1.tools)) {
    throw new Error("config false not on the wire with tools: " + JSON.stringify(wire1));
  }
  const session1 = jsonLines(fromConfig)[0];
  if (session1.data.parallel_tool_calls !== false ||
      session1.data.parallel_tool_calls_source !== "config") {
    throw new Error("session line parallel wrong: " + JSON.stringify(session1));
  }

  // 4. A true flag overrides the config false for one turn.
  const fromFlag = await run("from-flag",
    ["chat", "--json", "--yes", "--no-mcp",
     "--parallel-tool-calls", "true",
     "--default", "hello again"]);
  const wire2 = requests[requests.length - 1];
  if (wire2.parallel_tool_calls !== true) {
    throw new Error("flag true not on the wire: " + JSON.stringify(wire2));
  }
  const session2 = jsonLines(fromFlag)[0];
  if (session2.data.parallel_tool_calls !== true ||
      session2.data.parallel_tool_calls_source !== "flag") {
    throw new Error("session line flag parallel wrong: " + JSON.stringify(session2));
  }

  // 5. No tools offered: neither tools nor the field is
  //    sent, even with an explicit false flag (the
  //    compaction-summary shape).
  await run("no-tools",
    ["chat", "--yes", "--no-mcp", "--no-tools",
     "--parallel-tool-calls", "false",
     "--default", "pure chat"]);
  const wire3 = requests[requests.length - 1];
  if ("tools" in wire3 || "parallel_tool_calls" in wire3) {
    throw new Error("no-tools turn carried tools/parallel field: " + JSON.stringify(wire3));
  }
  lines.push("# (wire check: no tools offered, so no parallel_tool_calls field sent)", "");

  // 6. After unset, no field is sent (opt-in), tools stay.
  await run("unset", ["config", "unset", "parallel_tool_calls"]);
  await run("unset-turn", ["chat", "--yes", "--no-mcp", "--default", "hello once more"]);
  const wire4 = requests[requests.length - 1];
  if ("parallel_tool_calls" in wire4 || !Array.isArray(wire4.tools)) {
    throw new Error("unset parallel still on the wire: " + JSON.stringify(wire4));
  }
  lines.push("# (wire check: tools offered, no parallel_tool_calls field sent)", "");

  // 7. Bad flags refused before anything runs.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["capitalised", ["chat", "--parallel-tool-calls", "False", "--default", "go"],
      "needs true or false"],
    ["invented", ["chat", "--parallel-tool-calls=no", "--default", "go"],
      "needs true or false"],
    ["dup", ["chat", "--parallel-tool-calls", "false",
             "--parallel-tool-calls", "true", "--default", "go"],
      "--parallel-tool-calls given twice"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");

  // 8. Inside the prompt, --parallel-tool-calls is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain",
     "--parallel-tool-calls", "false"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const last = requests[requests.length - 1];
  if (!JSON.stringify(last.messages).includes("explain --parallel-tool-calls false") ||
      "parallel_tool_calls" in last) {
    throw new Error("prompt did not reach the model verbatim: " + JSON.stringify(last));
  }
} finally {
  server.close();
}

lines.push("# asserted: config set false stored false (repeat a no-op) and show",
           "# reported it; preview showed value+source with 0 requests and no",
           "# sessions.db; config false and a true flag override each reached the",
           "# wire (tools offered) and the --json session line with the right",
           "# source; a --no-tools turn sent neither tools nor the field; after",
           "# unset no field was sent; bad flags refused with no requests;",
           "# --parallel-tool-calls inside a prompt reached the model verbatim;",
           "# key absent. It is a request, not local enforcement — a provider",
           "# may ignore or reject it; only the wire field is claimed.",
           "");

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
</style><main><h1>Parallel tool calls (boc chat --parallel-tool-calls)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Whether the model may emit several tool calls in one completion — false asks for one at a time (per-turn flag or standing config default, where false is stored, distinct from absent). Opt-in only, and sent only when tools are offered. A request, not local enforcement: a provider may ignore or reject it.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-parallel-tool-calls.html");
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
const out = join(root, "docs", "screenshots", "chat-parallel-tool-calls.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4000",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-parallel-tool-calls.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
