#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-budget.png from REAL `boc chat`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 61: a headless turn had a fixed, invisible step cap (25)
 * and no wall-clock limit at all, so an unattended `--yes` run
 * could spend or hang without bound. Now `--max-steps <n>`
 * (1-200) and `--timeout <secs>` (1-86400) bound the turn, the
 * --dry-run preview and the --json session line report the
 * effective budget, and hitting either limit is an ordinary
 * turn failure (prompt stored, continuable).
 * This script asserts: the preview shows the budget and contacts
 * nothing; a mock that loops tool calls forever is stopped at
 * exactly --max-steps 2 requests with a max_steps error and a
 * result ok:false line; a mock that hangs 10s is cut off by
 * --timeout 1 (elapsed asserted) with a timed-out error;
 * out-of-range/duplicate budgets are refused with zero extra
 * requests; --timeout inside a prompt stays prompt text; the
 * API key never appears.
 * Usage: node scripts/screenshot-chat-budget.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-budget-shot-"));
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
    const text = JSON.stringify(parsed.messages || []);
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    const usage = "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [], usage: { prompt_tokens: 9, completion_tokens: 4, total_tokens: 13 },
    }) + "\n\n";
    const answer = (reply) => {
      res.writeHead(200, { "content-type": "text/event-stream" });
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: reply }, null) + chunk({}, "stop") + usage + "data: [DONE]\n\n");
    };
    if (text.includes("HANG")) {
      // A provider that would take 10s: --timeout 1 must cut it.
      setTimeout(() => { if (!res.destroyed) answer("too late"); }, 10000);
    } else if (text.includes("LOOP")) {
      // A model that asks for the same tool forever.
      res.writeHead(200, { "content-type": "text/event-stream" });
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_read", type: "function",
          function: { name: "read_file", arguments: "{\"path\":\"notes.txt\"}" } }] }, null) +
        chunk({}, "tool_calls") + usage + "data: [DONE]\n\n");
    } else {
      answer("Plain reply from the mock.");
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
  // 1. Preview reports the budget, contacts/creates nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--max-steps", "3", "--timeout", "90", "--default", "do the thing"]);
  if (!preview.stdout.includes("budget: at most 3 step(s), 90s wall-clock")) {
    throw new Error("preview budget line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 2. Looping model stopped at exactly the step budget.
  const loop = await run("loop",
    ["chat", "--json", "--yes", "--no-mcp", "--max-steps", "2", "--default", "LOOP forever"],
    { expectFail: true });
  if (requests.length !== 2) {
    throw new Error(`loop made ${requests.length} requests, want exactly 2`);
  }
  const loopEvents = jsonLines(loop);
  const loopSession = loopEvents[0];
  if (loopSession.type !== "session" || loopSession.data.max_steps !== 2 ||
      loopSession.data.timeout_secs !== null) {
    throw new Error("loop session line budget wrong: " + JSON.stringify(loopSession));
  }
  const loopError = loopEvents.find((e) => e.type === "error");
  if (!loopError || !String(loopError.data).includes("max_steps (2)")) {
    throw new Error("loop error wrong: " + loop.stdout);
  }
  const loopResult = loopEvents[loopEvents.length - 1];
  if (loopResult.type !== "result" || loopResult.data.ok !== false ||
      loopResult.data.messages_total !== 1) {
    throw new Error("loop result wrong (prompt stored, nothing else): " + JSON.stringify(loopResult));
  }

  // 3. Hanging provider cut off by the wall-clock budget.
  const hang = await run("hang",
    ["chat", "--json", "--yes", "--no-mcp", "--timeout", "1", "--default", "HANG please"],
    { expectFail: true });
  if (hang.elapsedMs > 8000) {
    throw new Error(`hang took ${hang.elapsedMs}ms — the deadline did not cut it`);
  }
  if (requests.length !== 3) throw new Error(`hang requests: ${requests.length}, want 3 total`);
  const hangEvents = jsonLines(hang);
  if (hangEvents[0].data.max_steps !== 25 || hangEvents[0].data.timeout_secs !== 1) {
    throw new Error("hang session line budget wrong: " + JSON.stringify(hangEvents[0]));
  }
  const hangError = hangEvents.find((e) => e.type === "error");
  if (!hangError || !String(hangError.data).includes("timed out after 1s")) {
    throw new Error("hang error wrong: " + hang.stdout);
  }
  const hangResult = hangEvents[hangEvents.length - 1];
  if (hangResult.type !== "result" || hangResult.data.ok !== false) {
    throw new Error("hang result wrong: " + JSON.stringify(hangResult));
  }
  lines.push(`# (the hanging turn returned in ${hang.elapsedMs}ms, not the mock's 10s)`, "");

  // 4. Bad budgets refused before anything runs.
  for (const [label, args, want] of [
    ["zero-steps", ["chat", "--max-steps", "0", "--default", "go"], "1 to 200"],
    ["huge-timeout", ["chat", "--timeout", "86401", "--default", "go"], "1 to 86400"],
    ["dup", ["chat", "--timeout", "5", "--timeout", "6", "--default", "go"], "--timeout given twice"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== 3) throw new Error("a refusal contacted the model");

  // 5. Inside the prompt, --timeout is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain", "--timeout", "5"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const lastText = JSON.stringify(requests[requests.length - 1].messages);
  if (!lastText.includes("explain --timeout 5")) {
    throw new Error("prompt did not reach the model verbatim: " + lastText);
  }
} finally {
  server.close();
}

lines.push("# asserted: preview showed the budget with 0 requests and no",
           "# sessions.db; the looping model stopped at exactly 2 requests",
           "# (max_steps error, result ok:false, prompt stored); the 10s hang",
           "# was cut by --timeout 1; bad budgets refused with no requests;",
           "# --timeout inside a prompt reached the model verbatim; key absent", "");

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
</style><main><h1>Bound the turn (boc chat --max-steps / --timeout)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. The step cap and wall-clock deadline bound an unattended turn; the preview and the JSON session line report the effective budget, and hitting a limit fails the turn with the prompt stored and continuable.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-budget.html");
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
const out = join(root, "docs", "screenshots", "chat-budget.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2350",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-budget.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
