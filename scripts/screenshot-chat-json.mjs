#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-json.png from REAL `boc chat`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 58: chat was the last command with no machine-readable
 * output — a script had to scrape reply text off stdout and
 * tool/usage lines off stderr. `boc chat --json` emits the turn
 * as JSONL on stdout: a session line first, every agent event
 * exactly as core serializes it for the desktop shell
 * (text_delta, tool_call, tool_result with full output, usage,
 * done/error, plus todos/subagent/permission_request), and a
 * result line last — on failure too. Diagnostics stay on
 * stderr; refusals before the turn starts emit no JSON;
 * `--json` inside the prompt is a word, not a flag.
 * This script asserts: turn 1's stdout is parseable line by
 * line (session → tool_call → tool_result carrying the file
 * contents → usage → done → result ok, 4 messages stored);
 * turn 2 continues the session and the provider fails it
 * (401): session line says continued, an error event travels,
 * result ok:false closes the stream, exit is non-zero, and
 * the prompt stays stored; `--json` in a prompt reaches the
 * model verbatim in plain-text mode; a duplicate `--json` is
 * refused with empty stdout and zero requests.
 * Usage: node scripts/screenshot-chat-json.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-chat-json-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "the launch code is ORCHID-7\n");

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
    if (requests.length === 3) {
      // Turn 2: the provider rejects the turn outright.
      res.writeHead(401, { "content-type": "application/json" });
      res.end(JSON.stringify({ error: { message: "invalid api key (fixture)" } }));
      return;
    }
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (requests.length === 1) {
      // Turn 1, step 1: read the file with a real tool call.
      res.end(
        chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_read", type: "function",
          function: { name: "read_file", arguments: "{\"path\":\"notes.txt\"}" } }] }, null) +
        chunk({}, "tool_calls") + usage + "data: [DONE]\n\n",
      );
    } else {
      const reply = requests.length === 2
        ? "The launch code is ORCHID-7."
        : "Plain-text mode: that flag was part of your prompt.";
      const half = Math.ceil(reply.length / 2);
      res.end(
        chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: reply.slice(0, half) }, null) +
        chunk({ content: reply.slice(half) }, null) +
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

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-key-never-shown",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, { expectFail = false } = {}) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 30000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
  lines.push(`$ boc ${args.join(" ")}`);
  if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
  if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
  lines.push(`[exit ${r.status}]`, "");
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  return r;
};
const parseJsonl = (label, stdout) => stdout.trim().split("\n").map((line) => {
  try { return JSON.parse(line); }
  catch { throw new Error(`${label}: stdout line is not JSON: ${line}`); }
});

try {
  // Turn 1: a tool-using turn as JSONL.
  const first = await run("turn1",
    ["chat", "--json", "--yes", "--default", "read", "notes.txt", "and", "tell", "me", "the", "code"]);
  const events = parseJsonl("turn1", first.stdout);
  const types = events.map((e) => e.type);
  if (types[0] !== "session" || types.at(-1) !== "result") {
    throw new Error("turn1 stream not session…result: " + types.join(","));
  }
  for (const want of ["tool_call", "tool_result", "usage", "text_delta", "done"]) {
    if (!types.includes(want)) throw new Error(`turn1 missing ${want}: ` + types.join(","));
  }
  const session = events[0].data;
  if (session.continued !== false || session.provider !== "acme" ||
      session.model !== "acme-1" || session.mode !== "build" || session.prior_messages !== 0) {
    throw new Error("turn1 session line wrong: " + JSON.stringify(session));
  }
  const toolResult = events.find((e) => e.type === "tool_result");
  if (!toolResult.data.output.includes("ORCHID-7") || toolResult.data.is_error !== false) {
    throw new Error("tool_result does not carry the file contents: " + JSON.stringify(toolResult));
  }
  const result = events.at(-1).data;
  if (result.ok !== true || result.session_id !== session.id ||
      result.messages_total !== 4 || result.error !== null) {
    throw new Error("turn1 result wrong: " + JSON.stringify(result));
  }
  if (first.stdout.includes("[provider:") || !first.stderr.includes("[provider:")) {
    throw new Error("diagnostics must stay on stderr, off the JSONL stdout");
  }
  // The tool result really round-tripped to the provider.
  const second = requests[1].messages.map((m) =>
    typeof m.content === "string" ? m.content : JSON.stringify(m.content)).join("\n");
  if (!second.includes("ORCHID-7")) throw new Error("tool output not sent back to the model");

  // Turn 2: continue the session; the provider fails the turn.
  const failed = await run("turn2",
    ["chat", "--json", "--session", session.id, "--default", "and", "again"],
    { expectFail: true });
  const failEvents = parseJsonl("turn2", failed.stdout);
  const failTypes = failEvents.map((e) => e.type);
  if (failTypes[0] !== "session" || !failTypes.includes("error") || failTypes.at(-1) !== "result") {
    throw new Error("turn2 stream wrong: " + failTypes.join(","));
  }
  if (failEvents[0].data.continued !== true || failEvents[0].data.prior_messages !== 4) {
    throw new Error("turn2 session line wrong: " + JSON.stringify(failEvents[0]));
  }
  const failResult = failEvents.at(-1).data;
  if (failResult.ok !== false || !failResult.error || failResult.messages_total !== 5) {
    throw new Error("turn2 result wrong (prompt must stay stored): " + JSON.stringify(failResult));
  }

  // `--json` inside the prompt is a word: plain-text mode, and
  // the model receives it verbatim.
  const plain = await run("prompt-literal", ["chat", "--default", "explain", "--json"]);
  if (plain.stdout.includes('"type":"session"') || !plain.stdout.includes("Plain-text mode")) {
    throw new Error("prompt-literal turn was not plain text: " + plain.stdout);
  }
  const sent = requests[3].messages.map((m) =>
    typeof m.content === "string" ? m.content : JSON.stringify(m.content)).join("\n");
  if (!sent.includes("explain --json")) throw new Error("--json did not reach the model verbatim");

  // Duplicate flag: refused by name, no JSON, nothing contacted.
  const dup = await run("duplicate",
    ["chat", "--json", "--json", "--default", "go"], { expectFail: true });
  if (dup.stdout.trim() !== "" || !dup.stderr.includes("--json given twice")) {
    throw new Error("duplicate refusal wrong: stdout=" + dup.stdout + " stderr=" + dup.stderr);
  }
  if (requests.length !== 4) throw new Error(`expected 4 requests, got ${requests.length}`);
} finally {
  server.close();
}

lines.push("# asserted: stdout parses line by line (session → tool_call →",
           "# tool_result with the file contents → usage → done → result);",
           "# a failed continued turn still closes with result ok:false and",
           "# keeps its prompt stored; --json in a prompt is verbatim text;",
           "# a duplicate --json is refused with empty stdout, zero requests", "");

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
</style><main><h1>Chat as a JSONL event stream (boc chat --json)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. stdout is one JSON object per line — session first, every agent event as the app receives it, result last (on failure too) — while diagnostics stay on stderr. --json inside a prompt is verbatim text; a duplicate is refused before anything runs.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-json.html");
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
const out = join(root, "docs", "screenshots", "chat-json.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1750",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-json.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
