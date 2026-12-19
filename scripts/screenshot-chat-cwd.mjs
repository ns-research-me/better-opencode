#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-cwd.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 70: a headless turn always rooted at the process
 * folder, so a script driving several checkouts had to spawn
 * boc with a changed working directory per project — and a
 * relative --prompt-file/--image silently moved with it. Now
 * `boc chat --cwd <path>` roots the turn explicitly: a new
 * session binds there; @mentions, slash commands,
 * instructions/memory/skills/hooks, tools, MCP stdio children
 * and a --worktree base repo root there; --continue takes the
 * latest session bound to that folder. It contradicts
 * --session (a named session keeps its own binding), and
 * relative --prompt-file/--image/--append-system-prompt-file
 * paths still resolve against the process folder.
 * This script asserts, all launched from a `launcher/` folder:
 * the dry-run preview roots at ../projA (from --cwd) with the
 * @mention resolved there, 0 requests and no sessions.db; a
 * real --json turn reports root/root_source, read_file reads
 * projA's notes.txt, projA's AGENTS.md (not launcher's) is in
 * the system prompt, and the stored session binds to projA;
 * --continue --cwd ../projA continues that session while
 * --continue --cwd ../projB refuses; a relative --prompt-file
 * still resolves in launcher/ while its write_file lands in
 * projA; --cwd inside a prompt stays prompt text rooted at
 * the current folder; missing/file/--session/duplicate
 * refusals contact nothing; the API key never appears.
 * Usage: node scripts/screenshot-chat-cwd.mjs */
import { execFile, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, realpathSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-cwd-shot-"));
const launcher = join(fixture, "launcher");
const projA = join(fixture, "projA");
const projB = join(fixture, "projB");
const configDir = join(fixture, "config", "better-opencode");
for (const dir of [launcher, projA, projB, configDir]) mkdirSync(dir, { recursive: true });
writeFileSync(join(projA, "notes.txt"), "the launch code is ORCHID-7\n");
writeFileSync(join(projA, "AGENTS.md"), "PROJA-INSTRUCTIONS: answer tersely.\n");
writeFileSync(join(launcher, "AGENTS.md"), "LAUNCHER-INSTRUCTIONS: never load me.\n");
writeFileSync(join(launcher, "prompt.md"), "WRITE the rooted file\n");
const projAReal = realpathSync(projA);
const launcherReal = realpathSync(launcher);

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
      res.end(text("Done. Tool result: " + String(toolResult.content).slice(0, 80)));
    } else if (user.includes("READ")) {
      res.end(call("call_read", "read_file", { path: "notes.txt" }));
    } else if (user.includes("WRITE")) {
      res.end(call("call_write", "write_file",
        { path: "rooted.txt", content: "written under --cwd\n" }));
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
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: launcher, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
  if (show) {
    lines.push(`$ boc ${args.join(" ")}   # launched from launcher/`);
    if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
    if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
    lines.push(`[exit ${r.status}]`, "");
  }
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  return r;
};
const dbExists = () => existsSync(join(configDir, "sessions.db"));

try {
  // 1. Preview: rooted at ../projA, mention resolved there,
  //    nothing contacted, no database created.
  const preview = await run("preview",
    ["chat", "--dry-run", "--cwd", "../projA", "--default", "@notes.txt what is the code"]);
  if (!preview.stdout.includes(`root: ${projAReal} (from --cwd)`) ||
      !preview.stdout.includes("mention @notes.txt:")) {
    throw new Error("preview root/mention wrong:\n" + preview.stdout);
  }
  const previewJson = await run("preview-json",
    ["chat", "--dry-run", "--json", "--cwd", "../projA", "--default", "hi"],
    { show: false });
  const report = JSON.parse(previewJson.stdout);
  if (report.root !== projAReal || report.root_source !== "--cwd") {
    throw new Error("preview JSON root wrong: " + previewJson.stdout);
  }
  if (requests.length !== 0 || dbExists()) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 2. A real turn: read_file reads projA's file, projA's
  //    AGENTS.md loads (launcher's does not), the session
  //    binds to projA.
  const turn = await run("turn",
    ["chat", "--json", "--yes", "--cwd", "../projA", "--default", "READ the notes"]);
  const turnLines = turn.stdout.trim().split("\n").map((l) => JSON.parse(l));
  const sessionLine = turnLines[0];
  if (sessionLine.data.root !== projAReal ||
      sessionLine.data.root_source !== "--cwd" ||
      sessionLine.data.continued !== false) {
    throw new Error("session line root wrong: " + JSON.stringify(sessionLine));
  }
  if (!turn.stdout.includes("ORCHID-7")) {
    throw new Error("read_file did not read projA/notes.txt: " + turn.stdout);
  }
  const system = JSON.stringify(requests[0].messages.filter((m) => m.role === "system"));
  if (!system.includes("PROJA-INSTRUCTIONS") || system.includes("LAUNCHER-INSTRUCTIONS")) {
    throw new Error("instructions rooted wrong: " + system.slice(0, 400));
  }
  const list = JSON.parse((await run("sessions", ["sessions", "--json"], { show: false })).stdout);
  if (list.count !== 1 || list.sessions[0].project_path !== projAReal) {
    throw new Error("session binding wrong: " + JSON.stringify(list));
  }
  lines.push("# (asserted: session bound to projA; projA AGENTS.md loaded,",
             "#  launcher AGENTS.md not loaded)", "");

  // 3. --continue --cwd picks the session bound to that
  //    folder; the other folder has none and refuses.
  const cont = await run("continue",
    ["chat", "--json", "--yes", "--continue", "--cwd", "../projA", "--default", "and again"]);
  const contLine = JSON.parse(cont.stdout.trim().split("\n")[0]);
  if (contLine.data.id !== sessionLine.data.id ||
      contLine.data.continued !== true ||
      contLine.data.root_source !== "session binding") {
    throw new Error("continue line wrong: " + JSON.stringify(contLine));
  }
  const beforeBad = requests.length;
  const noCont = await run("continue-b",
    ["chat", "--yes", "--continue", "--cwd", "../projB", "--default", "anyone here"],
    { expectFail: true });
  if (!noCont.stderr.includes("no active session is bound")) {
    throw new Error("continue projB refusal wrong: " + noCont.stderr);
  }
  if (requests.length !== beforeBad) throw new Error("refused continue contacted the model");

  // 4. Relative --prompt-file resolves in launcher/ (the
  //    process folder); its write_file lands in projA.
  await run("prompt-file",
    ["chat", "--yes", "--cwd", "../projA", "--default", "--prompt-file", "prompt.md"]);
  if (!existsSync(join(projA, "rooted.txt")) || existsSync(join(launcher, "rooted.txt"))) {
    throw new Error("write_file did not land under --cwd");
  }
  lines.push("# (asserted: prompt.md read from launcher/, rooted.txt written in projA/)", "");

  // 5. --cwd inside the prompt is prompt text: rooted at
  //    the current folder, bound to launcher/.
  const literal = await run("literal",
    ["chat", "--json", "--yes", "--default", "explain", "--cwd", "projA"]);
  const literalLine = JSON.parse(literal.stdout.trim().split("\n")[0]);
  if (literalLine.data.root !== launcherReal ||
      literalLine.data.root_source !== "current folder") {
    throw new Error("literal --cwd rooted wrong: " + JSON.stringify(literalLine));
  }
  if (!JSON.stringify(requests[requests.length - 1].messages)
      .includes("explain --cwd projA")) {
    throw new Error("prompt did not reach the model verbatim");
  }

  // 6. Refusals by name, zero requests, empty stdout.
  const beforeRefusals = requests.length;
  for (const [label, args, want] of [
    ["missing", ["chat", "--cwd", "../missing", "--default", "go"],
      "name an existing folder"],
    ["file", ["chat", "--cwd", "../projA/notes.txt", "--default", "go"],
      "is not a folder"],
    ["session", ["chat", "--cwd", "../projA", "--session", "abc", "--default", "go"],
      "--cwd contradicts --session"],
    ["dup", ["chat", "--cwd", "../projA", "--cwd", "../projB", "--default", "go"],
      "--cwd given twice"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeRefusals) throw new Error("a refusal contacted the model");
} finally {
  server.close();
}

lines.push("# asserted: preview rooted at projA (from --cwd) with 0 requests",
           "# and no sessions.db; the real turn read projA/notes.txt, loaded",
           "# projA AGENTS.md only, and bound its session to projA;",
           "# --continue --cwd continued it, --continue --cwd ../projB",
           "# refused; a launcher-relative --prompt-file wrote into projA;",
           "# --cwd in a prompt stayed prompt text (current folder);",
           "# missing/file/--session/duplicate refused with zero requests;",
           "# key absent", "");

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
</style><main><h1>Root a turn elsewhere (boc chat --cwd)</h1>
<p>Real CLI output against a fixture config and local mock endpoint, every command launched from launcher/. The session, mentions, instructions and tools root at --cwd; relative prompt/image paths still resolve where boc was launched.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-cwd.html");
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
const out = join(root, "docs", "screenshots", "chat-cwd.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4600",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-cwd.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
