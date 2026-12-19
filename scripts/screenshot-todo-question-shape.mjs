#!/usr/bin/env node
/* Regenerate docs/screenshots/todo-question-shape.png
 * from REAL `boc` output against a throwaway
 * fixture (XDG_CONFIG_HOME + a local mock
 * OpenAI-compatible endpoint; the developer's
 * real config/sessions are never read or
 * written). Round 352: todowrite/question shape —
 * the mock model writes a valid task list with the
 * real todo_write tool, then sends an unknown item
 * key and conflicting content spellings and the
 * real tool refuses both by name with values
 * un-echoed; `boc permissions check` names the
 * todowrite/question gates (non-granular: the gate
 * resource is a count, never contents/question
 * text). Question `custom:false` is unit/UI-tested
 * (no terminal in this fixture). Nothing external
 * is contacted; the only server is the local mock.
 * Usage: node scripts/screenshot-todo-question-shape.mjs */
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
if (!existsSync(boc)) {
  const cargo = join(homedir(), ".cargo", "bin", "cargo");
  execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
    { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-todo-shot-"));
const repo = join(fixture, "parser");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(repo, { recursive: true });
mkdirSync(configDir, { recursive: true });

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
    const toolResult = [...(parsed.messages || [])].reverse()
      .find((m) => m.role === "tool");
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (toolResult) {
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: "Tool result:\n" + String(toolResult.content) }, null) +
        chunk({}, "stop") + "data: [DONE]\n\n");
    } else {
      const prompt = [...(parsed.messages || [])].reverse()
        .find((m) => m.role === "user")?.content || "";
      const args = String(prompt).includes("unknown")
        ? { todos: [{ content: "inspect", status: "in_progress", activeForm: "inspecting" }] }
        : String(prompt).includes("conflict")
          ? { todos: [{ content: "inspect", text: "something else", status: "pending" }] }
          : { todos: [
              { content: "inspect the parser", status: "in_progress", priority: "high" },
              { content: "fix the parser", status: "pending" },
              { content: "run the tests", status: "pending" },
            ] };
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_todo", type: "function",
          function: { name: "todo_write",
            arguments: JSON.stringify(args) } }] }, null) +
        chunk({}, "tool_calls") + "data: [DONE]\n\n");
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
  ACME_API_KEY: "fixture-key-not-real",
};
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;
const run = async (args) => {
  const r = await execFileAsync(boc, args,
    { env, encoding: "utf8", cwd: repo, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")}: ${r.stderr}`);
  return r;
};

const lines = [];
try {
  const chat = await run(["chat", "--yes", "--no-save", "--tools", "todo_write",
    "--default", "plan the work"]);
  const toolLine = chat.stderr.split("\n")
    .filter((line) => line.startsWith("[tool")).join("\n");
  lines.push("$ boc chat --yes --no-save --tools todo_write --default \"plan the work\"   # mock model calls todo_write with 3 items",
    toolLine, chat.stdout.trimEnd(), "");
  const unknown = await run(["chat", "--yes", "--no-save", "--tools", "todo_write",
    "--default", "unknown key please"]);
  lines.push("$ boc chat --yes --no-save --tools todo_write --default \"unknown key please\"   # item carries unknown key activeForm",
    unknown.stdout.trimEnd(), "");
  const conflict = await run(["chat", "--yes", "--no-save", "--tools", "todo_write",
    "--default", "conflict please"]);
  lines.push("$ boc chat --yes --no-save --tools todo_write --default \"conflict please\"   # content and text disagree",
    conflict.stdout.trimEnd(), "");
  const offered = (requests[0]?.tools || []).map((t) => t.function?.name);
  if (JSON.stringify(offered) !== JSON.stringify(["todo_write"])) {
    throw new Error("wire tools wrong: " + offered.join(","));
  }
  const perm = await run(["permissions", "check", "todowrite", "todo_write (3 item(s))"]);
  lines.push("$ boc permissions check todowrite \"todo_write (3 item(s))\"   # non-granular gate: a count, never the contents",
    (perm.stderr + perm.stdout).trimEnd(), "");
  const permQ = await run(["permissions", "check", "question", "question (1 question(s))"]);
  lines.push("$ boc permissions check question \"question (1 question(s))\"   # same for question; custom:false restricts answers to listed labels",
    (permQ.stderr + permQ.stdout).trimEnd(), "");
} finally {
  server.close();
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "[tool] todo_write",
  "Tasks (0/3 done):",
  "inspect the parser (high priority)",
  "unknown key 'activeForm'",
  "content spellings disagree",
  "allow — rule: allow todo_write [default]",
  "allow — rule: allow question [default]",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("fixture-key-not-real") || shown.includes(fixture)) {
  console.error("fixture path or key echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Todowrite and question shape</h1>
<p>Real CLI output against a throwaway fixture with a local mock provider (round 352): todo_write takes the documented todos list, unknown or conflicting arguments refuse by name with values never echoed, and the todowrite/question permission gates are non-granular — the gate resource is a count, never checklist contents or question text. The question tool also takes OpenCode's custom flag (default true; custom:false restricts answers to the listed labels, dismissing still cancels). Nothing external was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "todo-question-shape.html");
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
  .filter(Boolean)
  .find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }

const out = join(root, "docs", "screenshots", "todo-question-shape.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/todo-question-shape.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
