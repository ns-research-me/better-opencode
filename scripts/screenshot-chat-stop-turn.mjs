#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-stop-turn.png from REAL `boc chat`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 90: a running turn could not be stopped — the app locked
 * the composer with no Stop button, Esc only closed panels, and
 * Ctrl+C killed boc outright (no cancelled event, no clean exit
 * code, MCP children left to notice EOF). Now core has a
 * CancelToken: the app's Stop button / Esc and the CLI's Ctrl+C
 * pull it, the in-flight call is dropped, a terminal `cancelled`
 * event ends the stream, the prompt stays stored and continuable,
 * and the CLI exits 130.
 * This script asserts, with real SIGINTs to real boc processes:
 * a --json turn whose provider hangs 30s stops in well under that
 * with exit 130, exactly one cancelled event, no error/done, and
 * a result ok:false line; continuing that session then works and
 * the stopped prompt is in its history; a plain-text turn stopped
 * the same way prints [stopped by user] on stderr, exit 130; a
 * normal turn is unaffected (exit 0); the API key never appears.
 * Usage: node scripts/screenshot-chat-stop-turn.mjs */
import { execFile, execFileSync, spawn } from "node:child_process";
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
const fixture = mkdtempSync(join(tmpdir(), "boc-stop-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

const requests = [];
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    const parsed = JSON.parse(body || "{}");
    requests.push(parsed);
    const msgs = parsed.messages || [];
    const lastUser = [...msgs].reverse().find((m) => m.role === "user");
    const text = typeof lastUser?.content === "string" ? lastUser.content : "";
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    const usage = "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [], usage: { prompt_tokens: 9, completion_tokens: 4, total_tokens: 13 },
    }) + "\n\n";
    if (text.includes("HANG")) {
      /* Stream a partial reply, then hang 30s: only the stop
       * switch (not the provider, not a timeout — none is set)
       * can end this turn promptly. */
      res.writeHead(200, { "content-type": "text/event-stream" });
      res.write(chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: "Partial reply that never finishes" }, null));
      setTimeout(() => {
        if (!res.destroyed) {
          res.end(chunk({}, "stop") + usage + "data: [DONE]\n\n");
        }
      }, 30000);
    } else {
      res.writeHead(200, { "content-type": "text/event-stream" });
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: "Plain reply from the mock." }, null) +
        chunk({}, "stop") + usage + "data: [DONE]\n\n");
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
const checkKey = (label, r) => {
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
};
const show = (label, args, r) => {
  lines.push(`$ boc ${args.join(" ")}   # then Ctrl+C`);
  if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
  if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
  lines.push(`[exit ${r.status}]`, "");
};
/* Run boc, wait until the mock has the request (the turn is
 * genuinely in flight), then send a real SIGINT. */
const runStopped = async (label, args) => {
  const before = requests.length;
  const started = Date.now();
  const child = spawn(boc, args, { env, cwd: project });
  let stdout = "", stderr = "";
  child.stdout.on("data", (d) => { stdout += d; });
  child.stderr.on("data", (d) => { stderr += d; });
  const deadline = Date.now() + 15000;
  while (requests.length === before) {
    if (Date.now() > deadline) throw new Error(`${label}: mock never got the request`);
    await new Promise((r) => setTimeout(r, 25));
  }
  await new Promise((r) => setTimeout(r, 300));
  child.kill("SIGINT");
  const status = await new Promise((resolve) => child.on("close", resolve));
  const r = { stdout, stderr, status, elapsedMs: Date.now() - started };
  checkKey(label, r);
  show(label, args, r);
  return r;
};
const run = async (label, args) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 30000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  checkKey(label, r);
  lines.push(`$ boc ${args.join(" ")}`);
  if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
  if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
  lines.push(`[exit ${r.status}]`, "");
  return r;
};
const jsonLines = (r) => r.stdout.trim().split("\n").filter(Boolean).map((l) => JSON.parse(l));

try {
  /* 1. --json turn, provider hangs: Ctrl+C stops it, exit 130,
   * one cancelled event, no error/done, result ok:false. */
  const stopped = await runStopped("json-stop",
    ["chat", "--json", "--yes", "--no-mcp", "--default", "HANG please"]);
  if (stopped.status !== 130) {
    throw new Error(`json-stop exit ${stopped.status}, want 130:\n${stopped.stderr}`);
  }
  if (stopped.elapsedMs > 10000) {
    throw new Error(`json-stop took ${stopped.elapsedMs}ms — the stop did not cut the 30s hang`);
  }
  const events = jsonLines(stopped);
  const cancelled = events.filter((e) => e.type === "cancelled");
  if (cancelled.length !== 1) {
    throw new Error(`want exactly one cancelled event: ${stopped.stdout}`);
  }
  if (events.some((e) => e.type === "error" || e.type === "done")) {
    throw new Error(`a stopped turn emitted error/done: ${stopped.stdout}`);
  }
  if (!events.some((e) => e.type === "text_delta" &&
      String(e.data).includes("Partial reply"))) {
    throw new Error(`partial reply never streamed: ${stopped.stdout}`);
  }
  const result = events[events.length - 1];
  if (result.type !== "result" || result.data.ok !== false ||
      result.data.messages_total !== 1) {
    throw new Error(`result line wrong (prompt stored, nothing else): ${JSON.stringify(result)}`);
  }
  const sessionId = events[0].data.session_id || events[0].data.id;
  lines.push(`# (the hanging turn stopped in ${stopped.elapsedMs}ms, not the mock's 30s)`, "");

  /* 2. The stopped session continues; its history carries the
   * stopped prompt and no finished partial reply. */
  const continued = await run("continue",
    ["chat", "--yes", "--no-mcp", "--session", sessionId, "--default", "carry on"]);
  if (continued.status !== 0 || !continued.stdout.includes("Plain reply")) {
    throw new Error(`continue failed: ${continued.stdout} ${continued.stderr}`);
  }
  const history = JSON.stringify(requests[requests.length - 1].messages);
  if (!history.includes("HANG please") || !history.includes("carry on")) {
    throw new Error(`continued history missing the stopped prompt: ${history}`);
  }
  if (history.includes("Partial reply that never finishes")) {
    throw new Error(`partial reply was persisted as finished: ${history}`);
  }

  /* 3. Plain-text turn stopped the same way. */
  const plain = await runStopped("text-stop",
    ["chat", "--yes", "--no-mcp", "--default", "HANG again"]);
  if (plain.status !== 130) {
    throw new Error(`text-stop exit ${plain.status}, want 130:\n${plain.stderr}`);
  }
  if (!plain.stderr.includes("[stopped by user]")) {
    throw new Error(`text-stop stderr missing [stopped by user]: ${plain.stderr}`);
  }
  if (!plain.stdout.includes("Partial reply")) {
    throw new Error(`text-stop stdout missing the partial reply: ${plain.stdout}`);
  }

  /* 4. A normal turn is unaffected. */
  const normal = await run("normal",
    ["chat", "--yes", "--no-mcp", "--default", "hello"]);
  if (normal.status !== 0 || !normal.stdout.includes("Plain reply")) {
    throw new Error(`normal turn broke: ${normal.stdout} ${normal.stderr}`);
  }
} finally {
  server.close();
}

lines.push("# asserted: real SIGINT stopped a 30s-hanging --json turn",
           "# (exit 130, one cancelled event, no error/done, result",
           "# ok:false, prompt stored); the session then continued with",
           "# the stopped prompt in history and no partial reply saved;",
           "# plain-text stop printed [stopped by user], exit 130;",
           "# a normal turn still exits 0; key absent", "");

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
</style><main><h1>Stop a running turn (Ctrl+C / Stop button)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Ctrl+C pulls the core cancel token: the in-flight call is dropped, a terminal cancelled event ends the JSON stream, the prompt stays stored and continuable, and boc exits 130. Completed tool effects are not rolled back.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-stop-turn.html");
writeFileSync(page, html);
const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base)
      .filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells,
  "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "chat-stop-turn.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1900",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-stop-turn.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
