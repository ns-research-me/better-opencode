#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-deny-asks.png from REAL
 * `boc` output against a throwaway fixture (XDG_CONFIG_HOME
 * + a local mock OpenAI-compatible endpoint; the developer's
 * real config/keyring are never used).
 * Round 74: `boc chat --deny-asks` — the safe unattended
 * posture. Until now an ask decision headlessly either was
 * auto-approved (--yes) or blocked reading stdin (a stdin
 * prompt left it at EOF, so the ask denied by accident).
 * Now ask decisions are denied immediately: no stdin read,
 * no permission_request line, never blocks. Persisted allow
 * rules and default-allow reads still run; persisted deny
 * rules still refuse. Contradicts --yes; duplicate refused;
 * inside a prompt it is a word. Preview and the --json
 * session line report deny_asks + ask_behavior. CLI-only.
 * This script asserts: preview posture with 0 requests and
 * no sessions.db; a --json --deny-asks write turn completing
 * with stdin held OPEN (proving nothing reads it), the write
 * denied and the file absent, no permission_request line; a
 * persisted allow rule still writing under --deny-asks; a
 * default-allow read still working; a stdin prompt with no
 * EOF warning and the write still denied; --deny-asks inside
 * a prompt staying prompt text; --yes/duplicate refusals
 * with zero requests and no session stored; key absent.
 * Usage: node scripts/screenshot-chat-deny-asks.mjs */
import { execFile, execFileSync, spawn } from "node:child_process";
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
const fixture = mkdtempSync(join(tmpdir(), "boc-deny-asks-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "fixture notes\n");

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
    const text = (reply) => chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: reply }, null) + chunk({}, "stop") + usage + "data: [DONE]\n\n";
    const call = (id, name, args) => chunk({ role: "assistant", content: "" }, null) +
      chunk({ tool_calls: [{ index: 0, id, type: "function",
        function: { name, arguments: JSON.stringify(args) } }] }, null) +
      chunk({}, "tool_calls") + usage + "data: [DONE]\n\n";
    const messages = parsed.messages || [];
    const user = [...messages].reverse().find((m) => m.role === "user")?.content || "";
    const toolResult = [...messages].reverse().find((m) => m.role === "tool");
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (toolResult) {
      res.end(text("Done. Tool result: " + String(toolResult.content).slice(0, 120)));
    } else if (user.includes("WRITE-DENIED")) {
      res.end(call("call_write", "write_file",
        { path: "denied.txt", content: "should never land" }));
    } else if (user.includes("WRITE-ALLOWED")) {
      res.end(call("call_write", "write_file",
        { path: "allowed.txt", content: "allowed by rule\n" }));
    } else if (user.includes("READ")) {
      res.end(call("call_read", "read_file", { path: "notes.txt" }));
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

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-key-never-shown",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const record = (label, args, r) => {
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
  lines.push(`$ boc ${args.join(" ")}`);
  if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
  if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
  lines.push(`[exit ${r.status}]`, "");
};
const run = async (label, args, { expectFail = false, show = true, input } = {}) => {
  const child = execFileAsync(boc, args,
    { env, encoding: "utf8", cwd: project, timeout: 60000 });
  child.child.stdin.end(input ?? "");
  const r = await child
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
  if (show) record(label, args, r);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  return r;
};
/* Run with stdin held open and never written: if the turn
 * tried to prompt on stdin it would block and time out —
 * completing proves --deny-asks reads nothing. */
const runOpenStdin = (label, args) => new Promise((resolve, reject) => {
  const child = spawn(boc, args, { env, cwd: project });
  let stdout = "", stderr = "";
  const timer = setTimeout(() => {
    child.kill("SIGKILL");
    reject(new Error(`${label}: blocked (stdin prompt?) — stdout: ${stdout} stderr: ${stderr}`));
  }, 30000);
  child.stdout.on("data", (d) => { stdout += d; });
  child.stderr.on("data", (d) => { stderr += d; });
  child.on("error", (e) => { clearTimeout(timer); reject(e); });
  child.on("close", (status) => {
    clearTimeout(timer);
    const r = { stdout, stderr, status: status ?? 1 };
    record(label, args, r);
    if (r.status !== 0) reject(new Error(`${label}: exit ${r.status}: ${stderr}`));
    else resolve(r);
  });
});
const sessions = async () =>
  JSON.parse((await run("sessions", ["sessions", "--json"], { show: false })).stdout);
const jsonLines = (r) => r.stdout.trim().split("\n").map((l) => JSON.parse(l));

try {
  // 1. Preview: the deny posture, nothing contacted or stored.
  const preview = await run("preview",
    ["chat", "--dry-run", "--deny-asks", "--default", "WRITE-DENIED please"]);
  if (!preview.stdout.includes(
        "permissions: ask decisions denied without prompting (--deny-asks)")) {
    throw new Error("preview posture wrong:\n" + preview.stdout);
  }
  const previewJson = JSON.parse((await run("preview-json",
    ["chat", "--dry-run", "--json", "--deny-asks", "--default", "WRITE-DENIED please"],
    { show: false })).stdout);
  if (previewJson.permissions.deny_asks !== true ||
      previewJson.permissions.yes !== false ||
      previewJson.stored_session !== false) {
    throw new Error("preview JSON wrong: " + JSON.stringify(previewJson.permissions));
  }
  if (requests.length !== 0) throw new Error("preview contacted the model");
  if (existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview created sessions.db");
  }
  lines.push("# (asserted: preview JSON deny_asks=true, yes=false,",
             "#  0 requests, no sessions.db)", "");

  // 2. The denied write, stdin held open: completes without
  //    prompting, no permission_request line, file absent.
  const denied = await runOpenStdin("denied",
    ["chat", "--json", "--deny-asks", "--default", "WRITE-DENIED please"]);
  const deniedLines = jsonLines(denied);
  const sessionLine = deniedLines[0];
  const resultLine = deniedLines[deniedLines.length - 1];
  const toolResult = deniedLines.find((l) => l.type === "tool_result");
  if (sessionLine.data.deny_asks !== true ||
      !sessionLine.data.ask_behavior.includes("--deny-asks") ||
      deniedLines.some((l) => l.type === "permission_request") ||
      !toolResult || toolResult.data.is_error !== true ||
      !JSON.stringify(toolResult).includes("denied") ||
      resultLine.data.ok !== true) {
    throw new Error("denied turn wrong: " + JSON.stringify(deniedLines));
  }
  if (existsSync(join(project, "denied.txt"))) {
    throw new Error("denied write landed on disk");
  }
  lines.push("# (asserted: stdin held open, turn completed — nothing",
             "#  prompted; no permission_request line; denied.txt absent)", "");

  // 3. A persisted allow rule still runs under --deny-asks:
  //    only ask decisions are denied.
  await run("allow-rule",
    ["permissions", "allow", "write_file", "--pattern", "allowed.txt"]);
  const allowed = await run("allowed",
    ["chat", "--json", "--deny-asks", "--default", "WRITE-ALLOWED please"]);
  const allowedResult = jsonLines(allowed).find((l) => l.type === "tool_result");
  if (!allowedResult || allowedResult.data.is_error !== false ||
      readFileSync(join(project, "allowed.txt"), "utf8") !== "allowed by rule\n") {
    throw new Error("allow-rule write wrong: " + allowed.stdout);
  }
  lines.push("# (asserted: allowed.txt written — the rule decided,",
             "#  --deny-asks never saw an ask)", "");

  // 4. A default-allow read still works.
  const read = await run("read",
    ["chat", "--json", "--deny-asks", "--default", "READ the notes"]);
  const readResult = jsonLines(read).find((l) => l.type === "tool_result");
  if (!readResult || readResult.data.is_error !== false ||
      !JSON.stringify(readResult).includes("fixture notes")) {
    throw new Error("read turn wrong: " + read.stdout);
  }

  // 5. A stdin prompt no longer warns about EOF asks, and
  //    the write is still denied.
  const stdinTurn = await run("stdin",
    ["chat", "--deny-asks", "--default", "--prompt-file", "-"],
    { input: "WRITE-DENIED from stdin\n" });
  if (stdinTurn.stderr.includes("at EOF") ||
      existsSync(join(project, "denied.txt"))) {
    throw new Error("stdin turn wrong: " + stdinTurn.stderr);
  }
  lines.push("# (asserted: no EOF warning; denied.txt still absent)", "");

  // 6. --deny-asks inside the prompt is prompt text.
  await run("literal", ["chat", "--yes", "--default", "explain", "--deny-asks"]);
  const list = await sessions();
  if (!list.sessions.some((s) => s.title === "explain --deny-asks")) {
    throw new Error("literal --deny-asks title wrong: " + JSON.stringify(list));
  }

  // 7. Refusals by name, zero requests, no session stored.
  const beforeRefusals = requests.length;
  const countBefore = (await sessions()).count;
  for (const [label, args, want] of [
    ["yes-and-deny", ["chat", "--yes", "--deny-asks", "--default", "go"],
      "--yes and --deny-asks contradict"],
    ["dup", ["chat", "--deny-asks", "--deny-asks", "--default", "go"],
      "--deny-asks given twice"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeRefusals) throw new Error("a refusal contacted the model");
  if ((await sessions()).count !== countBefore) throw new Error("a refusal stored a session");
} finally {
  server.close();
}

lines.push("# asserted: preview denied-asks with 0 requests and no",
           "# sessions.db; the write turn completed with stdin held open,",
           "# denied, no permission_request, file absent; a persisted",
           "# allow rule and a default-allow read still ran; stdin prompt",
           "# warned nothing; --deny-asks in a prompt stayed text;",
           "# --yes/duplicate refused with zero requests; key absent", "");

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
</style><main><h1>Deny asks without prompting (boc chat --deny-asks)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Ask decisions are denied immediately — allowed rules still run, nothing blocks on stdin.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-deny-asks.html");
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
const out = join(root, "docs", "screenshots", "chat-deny-asks.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4400",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-deny-asks.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
