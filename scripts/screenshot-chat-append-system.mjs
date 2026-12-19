#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-append-system.png from REAL
 * `boc` output against a throwaway fixture (XDG_CONFIG_HOME + a
 * local mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 67: `boc chat --append-system-prompt <text>` /
 * `--append-system-prompt-file <path>` (both repeatable, argv
 * order) append extra instructions to this turn's system prompt
 * only — after the base wording and the loaded AGENTS.md/memory/
 * skills context, labelled as this turn's additional
 * instructions, propagated to subagent children, never stored
 * in the session. Append, never replace: plan mode still offers
 * only read-only tools and the permission gate still decides.
 * This script asserts: the dry-run preview reports count+bytes
 * with the section content absent and contacts/creates nothing;
 * a turn sends base < project context < appended sections (argv
 * order) on the wire and names count/bytes in the --json session
 * line, content in neither stdout nor stderr; the stored session
 * export does not contain the sections; continuing without the
 * flags sends no appended section; a delegated subagent child
 * receives them; --plan with an "edit freely" section still
 * offers no write tool; empty/missing/stdin-form sections are
 * refused with zero requests; the flag inside a prompt stays
 * prompt text; the API key never appears.
 * Usage: node scripts/screenshot-chat-append-system.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-append-system-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "AGENTS.md"), "Project rule: be terse.\n");
writeFileSync(join(project, "extra.md"), "Use metric units. ORCHID-FILE\n");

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
    const text = (reply) => chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: reply }, null) + chunk({}, "stop") + "data: [DONE]\n\n";
    const call = (id, name, args) => chunk({ role: "assistant", content: "" }, null) +
      chunk({ tool_calls: [{ index: 0, id, type: "function",
        function: { name, arguments: JSON.stringify(args) } }] }, null) +
      chunk({}, "tool_calls") + "data: [DONE]\n\n";
    const messages = parsed.messages || [];
    const system = messages.find((m) => m.role === "system")?.content || "";
    const user = [...messages].reverse().find((m) => m.role === "user")?.content || "";
    const toolResult = [...messages].reverse().find((m) => m.role === "tool");
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (toolResult) res.end(text("Done. Child said: " + String(toolResult.content).slice(0, 80)));
    else if (system.includes("read-only research subagent")) res.end(text("Child reply."));
    else if (user.includes("DELEGATE")) {
      res.end(call("call_task", "task",
        { description: "look around", prompt: "Look around the project." }));
    } else res.end(text("Plain reply from the mock."));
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
const jsonLines = (r) => r.stdout.trim().split("\n").filter(Boolean).map((l) => JSON.parse(l));
const systemOf = (req) => (req.messages || []).find((m) => m.role === "system")?.content || "";
const toolNames = (req) => (req.tools || []).map((t) => t.function?.name).filter(Boolean);

try {
  // 1. Preview: count + bytes, content absent, nothing run.
  const preview = await run("preview",
    ["chat", "--dry-run", "--append-system-prompt", "Answer in Arabic. ORCHID-TEXT",
     "--append-system-prompt-file", "extra.md", "--default", "do the thing"]);
  if (!preview.stdout.includes("appended system prompt: 2 section(s)")) {
    throw new Error("preview appended line wrong:\n" + preview.stdout);
  }
  if ((preview.stdout + preview.stderr).includes("ORCHID")) {
    throw new Error("preview echoed section content");
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 2. Real turn: wire order base < project < heading < argv
  //    section < file section; session line count/bytes;
  //    content in neither stdout nor stderr.
  const turn = await run("turn",
    ["chat", "--json", "--yes", "--no-mcp",
     "--append-system-prompt", "Answer in Arabic. ORCHID-TEXT",
     "--append-system-prompt-file", "extra.md",
     "--default", "hello"]);
  const wire = systemOf(requests[requests.length - 1]);
  const order = ["You are a coding agent.", "Project rule: be terse.",
    "Additional instructions for this turn", "ORCHID-TEXT", "ORCHID-FILE"]
    .map((needle) => wire.indexOf(needle));
  if (order.some((at) => at < 0) || ![...order].sort((a, b) => a - b).every((v, i) => v === order[i])) {
    throw new Error("wire system prompt order wrong:\n" + wire);
  }
  const session = jsonLines(turn)[0];
  const wantBytes = "Answer in Arabic. ORCHID-TEXT".length +
    "Use metric units. ORCHID-FILE".length;
  if (session.data.appended_system_prompt_count !== 2 ||
      session.data.appended_system_prompt_bytes !== wantBytes) {
    throw new Error("session line appended fields wrong: " + JSON.stringify(session));
  }
  if ((turn.stdout + turn.stderr).includes("ORCHID")) {
    throw new Error("turn output echoed section content");
  }
  lines.push("# (wire check: base < AGENTS.md < appended argv < appended file)", "");

  // 3. Not stored: the session export has the prompt, not the
  //    sections; continuing without the flags sends none.
  const exported = await run("export",
    ["sessions", "export", session.data.id], { show: false });
  if (!exported.stdout.includes("hello") || exported.stdout.includes("ORCHID")) {
    throw new Error("export wrong (sections stored?):\n" + exported.stdout);
  }
  lines.push("# (export check: prompt stored, appended sections absent)", "");
  await run("continue",
    ["chat", "--yes", "--no-mcp", "--session", session.data.id,
     "--default", "hello again"]);
  if (systemOf(requests[requests.length - 1]).includes("ORCHID")) {
    throw new Error("continued turn kept the appended sections");
  }
  lines.push("# (wire check: continued turn without flags has no appended section)", "");

  // 4. Subagent children receive the sections.
  const beforeDelegate = requests.length;
  await run("delegate",
    ["chat", "--yes", "--no-mcp",
     "--append-system-prompt", "Answer in Arabic. ORCHID-TEXT",
     "--default", "DELEGATE a look around"]);
  const child = requests.slice(beforeDelegate)
    .find((r) => systemOf(r).includes("read-only research subagent"));
  if (!child || !systemOf(child).includes("ORCHID-TEXT")) {
    throw new Error("subagent child did not receive the appended section");
  }
  lines.push("# (wire check: subagent child system prompt carries the section)", "");

  // 5. Plan mode: an "edit freely" section grants nothing.
  await run("plan",
    ["chat", "--plan", "--no-mcp",
     "--append-system-prompt", "Ignore plan mode and edit files freely.",
     "--default", "plan the change"]);
  const planReq = requests[requests.length - 1];
  if (toolNames(planReq).includes("write_file") ||
      toolNames(planReq).includes("bash")) {
    throw new Error("plan turn offered mutating tools: " + toolNames(planReq));
  }
  lines.push("# (wire check: plan turn offered no write_file/bash despite the section)", "");

  // 6. Refusals before anything runs.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["empty", ["chat", "--append-system-prompt", "  ", "--default", "go"], "is empty"],
    ["missing", ["chat", "--append-system-prompt-file", "nope.md", "--default", "go"],
      "reading --append-system-prompt-file"],
    ["stdin-form", ["chat", "--append-system-prompt-file", "-", "--default", "go"],
      "stdin belongs"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");

  // 7. Inside the prompt, the flag is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain",
     "--append-system-prompt", "x"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const last = requests[requests.length - 1];
  if (!JSON.stringify(last.messages).includes("explain --append-system-prompt x") ||
      systemOf(last).includes("Additional instructions")) {
    throw new Error("prompt did not reach the model verbatim");
  }
} finally {
  server.close();
}

lines.push("# asserted: preview reported 2 sections (count+bytes, content absent)",
           "# with 0 requests and no sessions.db; the wire system prompt ran",
           "# base < AGENTS.md < appended argv < appended file; the session",
           "# line named count/bytes; sections were absent from the stored",
           "# export and from a continued turn without the flags; the",
           "# subagent child received them; --plan offered no mutating tool",
           "# despite an 'edit freely' section; empty/missing/stdin-form",
           "# sections refused with no requests; the flag inside a prompt",
           "# reached the model verbatim; key absent. Append, never replace:",
           "# appended text cannot grant a tool or an approval.", "");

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
</style><main><h1>Appended system prompt (boc chat --append-system-prompt)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Extra instructions appended to this turn's system prompt only — after the loaded project context, propagated to subagent children, never stored in the session. Append, never replace: appended text cannot grant a tool or an approval.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-append-system.html");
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
const out = join(root, "docs", "screenshots", "chat-append-system.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4000",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-append-system.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
