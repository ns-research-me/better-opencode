#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-no-save.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 69: every headless turn used to create a stored session
 * (prompt, transcript, task list, usage) even for a one-off
 * scripted question. Now `boc chat --no-save` runs an ephemeral
 * turn against an in-memory store dropped at exit: no session,
 * transcript, task list or usage is written, and no sessions.db
 * is created if none exists. It contradicts
 * --session/--continue/--worktree. Honest limit: not a sandbox —
 * tools still act, hooks still run, an "always" permission
 * answer still persists; only the session record is ephemeral.
 * This script asserts: the dry-run preview says ephemeral with
 * 0 requests and no sessions.db; a --json --no-save turn reports
 * saved:false on session+result lines and still creates no
 * sessions.db; a saved turn then creates exactly one session
 * (the flag inside its prompt stays prompt text); further
 * --no-save turns (todo_write, write_file, provider failure)
 * leave session count and usage calls unchanged, the ephemeral
 * id cannot be shown/continued, the write_file effect is real
 * (not a sandbox), and bad combinations refuse with zero
 * requests; the API key never appears.
 * Usage: node scripts/screenshot-chat-no-save.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-no-save-shot-"));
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
    const text = (reply) => chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: reply }, null) + chunk({}, "stop") + usage + "data: [DONE]\n\n";
    const call = (id, name, args) => chunk({ role: "assistant", content: "" }, null) +
      chunk({ tool_calls: [{ index: 0, id, type: "function",
        function: { name, arguments: JSON.stringify(args) } }] }, null) +
      chunk({}, "tool_calls") + usage + "data: [DONE]\n\n";
    const messages = parsed.messages || [];
    const user = [...messages].reverse().find((m) => m.role === "user")?.content || "";
    const toolResult = [...messages].reverse().find((m) => m.role === "tool");
    if (user.includes("FAILME") && !toolResult) {
      res.writeHead(500, { "content-type": "application/json" });
      res.end(JSON.stringify({ error: { message: "fixture provider failure" } }));
      return;
    }
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (toolResult) {
      res.end(text("Done. Tool result: " + String(toolResult.content).slice(0, 80)));
    } else if (user.includes("TODO")) {
      res.end(call("call_todo", "todo_write",
        { items: [{ content: "ephemeral task", status: "in_progress" }] }));
    } else if (user.includes("WRITE")) {
      res.end(call("call_write", "write_file",
        { path: "ephemeral-effect.txt", content: "written by a --no-save turn\n" }));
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
const dbExists = () => existsSync(join(configDir, "sessions.db"));
const sessionCount = async () => {
  const r = await run("sessions", ["sessions", "--json"], { show: false });
  return JSON.parse(r.stdout).count;
};
const usageCalls = async () => {
  const r = await run("usage", ["usage", "--json"], { show: false });
  return JSON.parse(r.stdout).all.calls;
};

try {
  // 1. Preview: ephemeral, nothing run, no database created.
  const preview = await run("preview",
    ["chat", "--dry-run", "--no-save", "--default", "one-off question"]);
  if (!preview.stdout.includes("session: ephemeral (--no-save)") ||
      !preview.stdout.includes("create no sessions.db")) {
    throw new Error("preview session line wrong:\n" + preview.stdout);
  }
  const previewJson = await run("preview-json",
    ["chat", "--dry-run", "--json", "--no-save", "--default", "one-off question"],
    { show: false });
  const previewReport = JSON.parse(previewJson.stdout);
  if (previewReport.session.action !== "ephemeral" ||
      previewReport.session.saved !== false ||
      previewReport.stored_session !== false) {
    throw new Error("preview JSON session wrong: " + previewJson.stdout);
  }
  if (requests.length !== 0 || dbExists()) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 2. A real --no-save turn: saved:false on both JSON lines,
  //    and still no sessions.db afterwards.
  const eph = await run("ephemeral",
    ["chat", "--json", "--yes", "--no-save", "--default", "one-off question"]);
  const ephLines = eph.stdout.trim().split("\n").map((l) => JSON.parse(l));
  const ephSession = ephLines[0];
  const ephResult = ephLines[ephLines.length - 1];
  if (ephSession.type !== "session" || ephSession.data.saved !== false ||
      ephSession.data.continued !== false) {
    throw new Error("ephemeral session line wrong: " + JSON.stringify(ephSession));
  }
  if (ephResult.type !== "result" || ephResult.data.saved !== false ||
      ephResult.data.ok !== true ||
      ephResult.data.session_id !== ephSession.data.id) {
    throw new Error("ephemeral result line wrong: " + JSON.stringify(ephResult));
  }
  if (!eph.stderr.includes("not saved (--no-save")) {
    throw new Error("ephemeral stderr wrong: " + eph.stderr);
  }
  if (dbExists()) throw new Error("--no-save turn created sessions.db");
  lines.push("# (asserted: no sessions.db exists after the ephemeral turn)", "");

  // 3. A saved turn creates exactly one session — and the
  //    --no-save inside its prompt is prompt text, so this
  //    turn IS saved.
  const saved = await run("saved",
    ["chat", "--yes", "--default", "explain", "--no-save", "please"]);
  if (!saved.stderr.includes("saved (") || !dbExists()) {
    throw new Error("saved turn wrong: " + saved.stderr);
  }
  if (!JSON.stringify(requests[requests.length - 1].messages)
      .includes("explain --no-save please")) {
    throw new Error("prompt did not reach the model verbatim");
  }
  if ((await sessionCount()) !== 1) throw new Error("saved turn did not create 1 session");
  const callsBefore = await usageCalls();
  if (callsBefore < 1) throw new Error("saved turn recorded no usage");

  // 4. Ephemeral todo_write + write_file turns: task list and
  //    usage are dropped, session count unchanged — but the
  //    file effect is real (not a sandbox).
  const todo = await run("todo",
    ["chat", "--json", "--yes", "--no-save", "--default", "TODO plan it"]);
  if (!todo.stdout.includes("ephemeral task")) {
    throw new Error("todo line missing: " + todo.stdout);
  }
  await run("write",
    ["chat", "--yes", "--no-save", "--default", "WRITE the file"]);
  if (!existsSync(join(project, "ephemeral-effect.txt"))) {
    throw new Error("write_file effect missing — --no-save must not sandbox tools");
  }
  lines.push("# (asserted: ephemeral-effect.txt was really written —",
             "#  --no-save is not a sandbox; only the session record is dropped)", "");
  if ((await sessionCount()) !== 1) throw new Error("ephemeral turns added a session");
  if ((await usageCalls()) !== callsBefore) {
    throw new Error("ephemeral turns recorded usage");
  }

  // 5. The ephemeral id cannot be shown or continued.
  const show = await run("show-eph",
    ["sessions", "show", ephSession.data.id], { expectFail: true });
  if (!/no session|not found|unknown/i.test(show.stderr)) {
    throw new Error("show ephemeral refusal wrong: " + show.stderr);
  }

  // 6. A failed ephemeral turn stores nothing either and
  //    says so instead of naming a session to continue.
  const failed = await run("failed",
    ["chat", "--yes", "--no-save", "--default", "FAILME now"],
    { expectFail: true });
  if (!failed.stderr.includes("not saved (--no-save") ||
      failed.stderr.includes("continue it with")) {
    throw new Error("failed ephemeral stderr wrong: " + failed.stderr);
  }
  if ((await sessionCount()) !== 1) throw new Error("failed ephemeral turn added a session");

  // 7. Bad combinations refuse before anything runs.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["session", ["chat", "--no-save", "--session", "abc", "--default", "go"],
      "--no-save contradicts --session/--continue"],
    ["continue", ["chat", "--continue", "--no-save", "--default", "go"],
      "--no-save contradicts --session/--continue"],
    ["worktree", ["chat", "--no-save", "--worktree", "feat", "--default", "go"],
      "--no-save contradicts --worktree"],
    ["dup", ["chat", "--no-save", "--no-save", "--default", "go"],
      "--no-save given twice"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");
  if ((await sessionCount()) !== 1) throw new Error("a refusal added a session");
} finally {
  server.close();
}

lines.push("# asserted: preview said ephemeral with 0 requests and no",
           "# sessions.db; the --json --no-save turn reported saved:false",
           "# and created no sessions.db; a saved turn (flag in prompt =",
           "# prompt text) created exactly 1 session with usage; ephemeral",
           "# todo/write/failure turns left session count + usage calls",
           "# unchanged, the file write was real (not a sandbox), the",
           "# ephemeral id could not be shown, bad combinations refused",
           "# with zero requests; key absent", "");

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
</style><main><h1>Ephemeral turn (boc chat --no-save)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. The session, transcript, task list and usage live in memory and are dropped at exit — no sessions.db is created. Tools still act: this is not a sandbox.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-no-save.html");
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
const out = join(root, "docs", "screenshots", "chat-no-save.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4200",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-no-save.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
