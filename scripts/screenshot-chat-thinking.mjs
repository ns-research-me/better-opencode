#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-thinking.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 87: reasoning text a provider streams
 * (`reasoning_content` deltas) used to be discarded everywhere
 * except the --json event stream. Now core stores it on the
 * assistant message, the app shows it collapsed (/thinking
 * toggles), exports carry it folded, and `boc chat --thinking`
 * prints it on stderr as it streams. It is never sent back to
 * the provider on the next turn.
 * This script asserts: the dry-run preview reports the flag and
 * contacts/creates nothing; a --thinking turn brackets the
 * reasoning on stderr while stdout stays reply-only; a plain
 * turn hides it on stderr but still stores it (Markdown export
 * folds it, JSON export carries the field); continuing the
 * session sends history with no reasoning/reasoning_content
 * keys; a --json turn carries reasoning_delta + done.reasoning
 * without the flag; a duplicate --thinking is refused with
 * zero requests; --thinking inside a prompt stays prompt text;
 * the API key never appears.
 * Usage: node scripts/screenshot-chat-thinking.mjs */
import { execFile, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { createServer } from "node:http";

const execFileAsync = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-thinking-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

const REASONING = "weighing the parser paths before answering";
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
      chunk({ reasoning_content: "weighing the parser " }, null) +
      chunk({ reasoning_content: "paths before answering" }, null) +
      chunk({ content: "Plain reply from the mock." }, null) +
      chunk({}, "stop") + "data: [DONE]\n\n");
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

try {
  // 1. Preview reports the flag; contacts/creates nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--thinking", "--default", "why?"]);
  if (!preview.stdout.includes("thinking: shown on stderr as it streams (--thinking)")) {
    throw new Error("preview thinking line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 2. --thinking: reasoning bracketed on stderr, reply-only stdout.
  const shown = await run("shown",
    ["chat", "--thinking", "--yes", "--no-mcp", "--default", "why?"]);
  if (!shown.stderr.includes(`[thinking] ${REASONING}`) ||
      !shown.stderr.includes("[/thinking]")) {
    throw new Error("stderr thinking bracket wrong: " + shown.stderr);
  }
  if (shown.stdout.includes("weighing") ||
      !shown.stdout.includes("Plain reply from the mock.")) {
    throw new Error("stdout is not reply-only: " + shown.stdout);
  }

  // 3. Continuing sends history WITHOUT the reasoning keys.
  await run("continue",
    ["chat", "--yes", "--no-mcp", "--continue", "--default", "again"], { show: false });
  const wire = requests[requests.length - 1];
  const assistant = (wire.messages || []).filter((m) => m.role === "assistant");
  if (!assistant.length || assistant.some((m) => "reasoning" in m || "reasoning_content" in m)) {
    throw new Error("reasoning was sent back on the wire: " + JSON.stringify(wire.messages));
  }
  lines.push("# (wire check: continued history carries no reasoning keys)", "");

  // 4. Stored either way: Markdown folds it, JSON carries it.
  const list = await run("list", ["sessions", "--json"], { show: false });
  const sessionId = JSON.parse(list.stdout).sessions[0].id;
  const md = await run("export-md", ["sessions", "export", sessionId]);
  if (!md.stdout.includes("<details><summary>Thinking</summary>") ||
      !md.stdout.includes(REASONING)) {
    throw new Error("markdown export missing folded thinking:\n" + md.stdout);
  }
  const js = await run("export-json",
    ["sessions", "export", sessionId, "--format", "json"], { show: false });
  const exported = JSON.parse(js.stdout);
  if (!exported.messages.some((m) => m.reasoning === REASONING)) {
    throw new Error("json export missing reasoning field");
  }
  lines.push("# (json export: assistant message carries \"reasoning\")", "");

  // 5. Plain turn: hidden on stderr. --json: events carry it.
  const hidden = await run("hidden",
    ["chat", "--yes", "--no-mcp", "--default", "quiet please"]);
  if (hidden.stderr.includes("weighing") || hidden.stderr.includes("[thinking]")) {
    throw new Error("plain turn leaked thinking to stderr: " + hidden.stderr);
  }
  const jsonTurn = await run("json",
    ["chat", "--json", "--yes", "--no-mcp", "--default", "json please"], { show: false });
  const events = jsonTurn.stdout.trim().split("\n").map((l) => JSON.parse(l));
  const deltas = events.filter((e) => e.type === "reasoning_delta")
    .map((e) => e.data).join("");
  const done = events.find((e) => e.type === "done");
  if (deltas !== REASONING || !done || done.data.reasoning !== REASONING) {
    throw new Error("json reasoning events wrong: " + jsonTurn.stdout);
  }
  lines.push("$ boc chat --json --yes --no-mcp --default \"json please\"",
    "# reasoning_delta events + done.data.reasoning asserted", "");

  // 6. Duplicate refused before any request; in-prompt is a word.
  const before = requests.length;
  const dup = await run("dup",
    ["chat", "--thinking", "--thinking", "--default", "go"], { expectFail: true });
  if (!dup.stderr.includes("--thinking given twice") || dup.stdout !== "") {
    throw new Error("duplicate refusal wrong: " + dup.stderr);
  }
  if (requests.length !== before) throw new Error("duplicate contacted the model");
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain", "--thinking"], { show: false });
  if (literal.stderr.includes("[thinking]") ||
      !JSON.stringify(requests[requests.length - 1].messages)
        .includes("explain --thinking")) {
    throw new Error("--thinking inside prompt was not verbatim");
  }
  lines.push("# (--thinking inside a prompt reached the model verbatim, hidden)", "");

  // 7. Help knows the flag.
  const help = await run("help", ["help", "chat"], { show: false });
  if (!help.stdout.includes("[--thinking] show the model's reasoning")) {
    throw new Error("help chat missing --thinking");
  }
  lines.push("$ boc help chat", "# [--thinking] block asserted", "");
} finally {
  server.close();
}

lines.push("# asserted: preview reported the flag with 0 requests and no",
           "# sessions.db; --thinking bracketed reasoning on stderr with",
           "# reply-only stdout; continued history sent no reasoning keys;",
           "# Markdown export folded it, JSON carried the field; a plain",
           "# turn hid it; --json carried reasoning_delta + done.reasoning;",
           "# duplicate refused with no request; in-prompt --thinking was",
           "# verbatim; key absent. Reasoning is display/storage only —",
           "# never sent back to the provider.", "");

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
</style><main><h1>Thinking, kept and shown (boc chat --thinking)</h1>
<p>Real CLI output against a fixture config and local mock endpoint streaming reasoning_content. Reasoning is stored on the assistant message, shown collapsed in the app (/thinking toggles), folded in exports, printed on stderr with --thinking — and never sent back to the provider.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-thinking.html");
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
const out = join(root, "docs", "screenshots", "chat-thinking.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,3050",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-thinking.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
