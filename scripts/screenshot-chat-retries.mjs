#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-retries.png from REAL `boc chat`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 62: a transient provider failure — above all a 429 rate
 * limit on a free lane — failed the whole turn on the first try.
 * Now `boc chat --retries <n>` (0-5, default 0: a chat POST is
 * not idempotent, so retries are opt-in) re-issues 408/429/5xx
 * and connect failures that happen before any content streams,
 * with exponential backoff and Retry-After honoured; each retry
 * is announced as a `retrying` event / stderr note, and a
 * mid-stream failure is never retried.
 * This script asserts: the preview reports the retry posture and
 * contacts nothing; a mock answering 429 (Retry-After: 1) then
 * 503 then success completes under --retries 3 with two retrying
 * events and exactly 3 requests; without the flag the same 429
 * fails after exactly 1 request; a 401 is never retried even
 * with --retries 3; an always-429 mock under --retries 1 fails
 * with "(after 1 retry)" after exactly 2 requests; out-of-range
 * and duplicate flags are refused with zero extra requests;
 * --retries inside a prompt stays prompt text; the API key
 * never appears.
 * Usage: node scripts/screenshot-chat-retries.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-retries-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

const requests = [];
const counts = {};
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    const parsed = JSON.parse(body || "{}");
    requests.push(parsed);
    const text = JSON.stringify(parsed.messages || []);
    const marker = ["FLAKY", "ALWAYS429", "AUTHFAIL", "PLAIN429"]
      .find((m) => text.includes(m)) || "OTHER";
    counts[marker] = (counts[marker] || 0) + 1;
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    const answer = (reply) => {
      res.writeHead(200, { "content-type": "text/event-stream" });
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: reply }, null) + chunk({}, "stop") + "data: [DONE]\n\n");
    };
    const fail = (status, headers = {}) => {
      res.writeHead(status, { "content-type": "application/json", ...headers });
      res.end(JSON.stringify({ error: { message: "fixture failure " + status } }));
    };
    if (marker === "FLAKY" && counts.FLAKY === 1) fail(429, { "retry-after": "1" });
    else if (marker === "FLAKY" && counts.FLAKY === 2) fail(503);
    else if (marker === "FLAKY") answer("Recovered after the rate limit.");
    else if (marker === "ALWAYS429" || marker === "PLAIN429") fail(429, { "retry-after": "0" });
    else if (marker === "AUTHFAIL") fail(401);
    else answer("Plain reply from the mock.");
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
const run = async (label, args, { expectFail = false, show = true } = {}) => {
  const started = Date.now();
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 30000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  r.elapsedMs = Date.now() - started;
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
  // 1. Preview reports the retry posture, contacts/creates nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--retries", "3", "--default", "do the thing"]);
  if (!preview.stdout.includes("up to 3 retries per provider call")) {
    throw new Error("preview retry line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 2. 429 (Retry-After: 1) then 503 then success.
  const flaky = await run("flaky",
    ["chat", "--json", "--yes", "--no-mcp", "--retries", "3", "--default", "FLAKY please"]);
  if (counts.FLAKY !== 3) throw new Error(`FLAKY requests: ${counts.FLAKY}, want exactly 3`);
  if (flaky.elapsedMs < 1900) {
    throw new Error(`flaky returned in ${flaky.elapsedMs}ms — Retry-After/backoff not waited`);
  }
  const events = jsonLines(flaky);
  if (events[0].type !== "session" || events[0].data.retries !== 3) {
    throw new Error("session line retries wrong: " + JSON.stringify(events[0]));
  }
  const retrying = events.filter((e) => e.type === "retrying");
  if (retrying.length !== 2 ||
      retrying[0].data.attempt !== 1 || retrying[0].data.delay_ms !== 1000 ||
      !retrying[0].data.reason.includes("429") ||
      retrying[1].data.attempt !== 2 || !retrying[1].data.reason.includes("503")) {
    throw new Error("retrying events wrong: " + JSON.stringify(retrying));
  }
  if (!events.some((e) => e.type === "text_delta" &&
        String(e.data).includes("Recovered after the rate limit"))) {
    throw new Error("recovered reply missing: " + flaky.stdout);
  }
  const result = events[events.length - 1];
  if (result.type !== "result" || result.data.ok !== true) {
    throw new Error("flaky result wrong: " + JSON.stringify(result));
  }
  lines.push(`# (429 waited the provider's Retry-After: 1, then 503 backoff;` +
    ` turn done in ${flaky.elapsedMs}ms)`, "");

  // 3. Without the flag, the same 429 fails after one request.
  const plain = await run("plain",
    ["chat", "--yes", "--no-mcp", "--default", "PLAIN429 please"], { expectFail: true });
  if (counts.PLAIN429 !== 1) throw new Error(`PLAIN429 requests: ${counts.PLAIN429}, want 1`);
  if (!plain.stderr.includes("429") || plain.stderr.includes("after")) {
    throw new Error("plain failure wrong: " + plain.stderr);
  }

  // 4. A 401 is never retried, even with --retries 3.
  const auth = await run("auth",
    ["chat", "--yes", "--no-mcp", "--retries", "3", "--default", "AUTHFAIL please"],
    { expectFail: true });
  if (counts.AUTHFAIL !== 1) throw new Error(`AUTHFAIL requests: ${counts.AUTHFAIL}, want 1`);
  if (!auth.stderr.includes("401")) throw new Error("auth failure wrong: " + auth.stderr);

  // 5. Budget spent: error names the spent retry, prompt stored.
  const exhausted = await run("exhausted",
    ["chat", "--json", "--yes", "--no-mcp", "--retries", "1", "--default", "ALWAYS429 please"],
    { expectFail: true });
  if (counts.ALWAYS429 !== 2) throw new Error(`ALWAYS429 requests: ${counts.ALWAYS429}, want 2`);
  const exEvents = jsonLines(exhausted);
  if (exEvents.filter((e) => e.type === "retrying").length !== 1) {
    throw new Error("exhausted retrying count wrong: " + exhausted.stdout);
  }
  const exError = exEvents.find((e) => e.type === "error");
  if (!exError || !String(exError.data).includes("(after 1 retry)")) {
    throw new Error("exhausted error wrong: " + exhausted.stdout);
  }
  const exResult = exEvents[exEvents.length - 1];
  if (exResult.type !== "result" || exResult.data.ok !== false) {
    throw new Error("exhausted result wrong: " + JSON.stringify(exResult));
  }

  // 6. Bad retry counts refused before anything runs.
  const before = requests.length;
  for (const [label, args, want] of [
    ["too-many", ["chat", "--retries", "6", "--default", "go"], "0 to 5"],
    ["dup", ["chat", "--retries", "1", "--retries", "2", "--default", "go"],
      "--retries given twice"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== before) throw new Error("a refusal contacted the model");

  // 7. Inside the prompt, --retries is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain", "--retries", "3"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const lastText = JSON.stringify(requests[requests.length - 1].messages);
  if (!lastText.includes("explain --retries 3")) {
    throw new Error("prompt did not reach the model verbatim: " + lastText);
  }
} finally {
  server.close();
}

lines.push("# asserted: preview showed the retry posture with 0 requests and no",
           "# sessions.db; 429 (Retry-After: 1) then 503 recovered under --retries 3",
           "# with two retrying events and exactly 3 requests; without the flag the",
           "# 429 failed after 1 request; a 401 was never retried; --retries 1 against",
           "# an always-429 mock failed '(after 1 retry)' after exactly 2 requests;",
           "# bad counts refused with no requests; --retries inside a prompt reached",
           "# the model verbatim; key absent", "");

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
</style><main><h1>Retry transient provider failures (boc chat --retries)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. A 429 rate limit no longer fails the turn on the first try when you opt in: retries wait out Retry-After/backoff, announce themselves, and never re-issue after content has streamed. Default is still no retries.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-retries.html");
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
const out = join(root, "docs", "screenshots", "chat-retries.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2600",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-retries.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
