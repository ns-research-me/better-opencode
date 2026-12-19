#!/usr/bin/env node
/* Regenerate docs/screenshots/search-shape.png
 * from REAL `boc` output against a throwaway
 * fixture (XDG_CONFIG_HOME + a local mock
 * OpenAI-compatible endpoint; the developer's
 * real config/sessions are never read or
 * written). Round 354: strict argument shape
 * for the remaining tools — the mock model
 * sends `regex: true` to search, `env` to bash
 * (command would create ran.txt) and
 * `cached: true` to git_diff, and the real
 * tools refuse each by name changing nothing
 * (ran.txt is not created); a documented grep
 * then succeeds, and `boc permissions check`
 * names the search gate by pattern. Gate
 * pinning for bash/git/LSP/MCP is unit-tested.
 * Nothing external is contacted; the only
 * server is the local mock.
 * Usage: node scripts/screenshot-search-shape.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-tool-shot-"));
const repo = join(fixture, "parser");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(repo, { recursive: true });
mkdirSync(configDir, { recursive: true });
mkdirSync(join(repo, "src"), { recursive: true });
writeFileSync(join(repo, "src", "a.txt"), "needle here\n");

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
      const promptText = String(prompt);
      const call = promptText.includes("regex")
        ? { name: "search", args: { pattern: "needle", regex: true } }
        : promptText.includes("environment")
          ? { name: "bash", args: { command: "touch ran.txt", env: { A: "1" } } }
          : promptText.includes("cached")
            ? { name: "git_diff", args: { cached: true } }
            : { name: "grep", args: { pattern: "needle", path: "src" } };
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_fixture", type: "function",
          function: { name: call.name,
            arguments: JSON.stringify(call.args) } }] }, null) +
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
  const search = await run(["chat", "--yes", "--no-save", "--tools", "search",
    "--default", "search with regex"]);
  lines.push("$ boc chat --yes --no-save --tools search --default \"search with regex\"   # mock sends regex:true; refused, nothing searched",
    search.stdout.trimEnd(), "");
  const bash = await run(["chat", "--yes", "--no-save", "--tools", "bash",
    "--default", "run with environment"]);
  if (existsSync(join(repo, "ran.txt"))) {
    throw new Error("env refusal still ran the bash command");
  }
  lines.push("$ boc chat --yes --no-save --tools bash --default \"run with environment\"   # mock sends env; refused, command not run",
    bash.stdout.trimEnd(), "");
  const diff = await run(["chat", "--yes", "--no-save", "--tools", "git_diff",
    "--default", "cached diff"]);
  lines.push("$ boc chat --yes --no-save --tools git_diff --default \"cached diff\"   # mock sends cached:true; refused by name (staged is the spelling)",
    diff.stdout.trimEnd(), "");
  const grep = await run(["chat", "--yes", "--no-save", "--tools", "grep",
    "--default", "grep the needle"]);
  const toolLine = grep.stderr.split("\n")
    .filter((line) => line.startsWith("[tool")).join("\n");
  lines.push("$ boc chat --yes --no-save --tools grep --default \"grep the needle\"   # documented shape, unchanged",
    toolLine, grep.stdout.trimEnd(), "");
  const perm = await run(["permissions", "check", "grep", "needle"]);
  lines.push("$ boc permissions check grep needle   # gate resource is the pattern, never a label or the arguments JSON",
    (perm.stderr + perm.stdout).trimEnd(), "");
} finally {
  server.close();
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "search: unknown argument 'regex'",
  "bash: unknown argument 'env'",
  "git_diff: unknown argument 'cached'",
  "[tool] grep",
  "src/a.txt:1: needle here",
  "search",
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
</style><main><h1>Search, git, bash, web, LSP and MCP tool shape</h1>
<p>Real CLI output against a throwaway fixture with a local mock provider (round 354): search, glob, grep, git_status, git_diff, bash, web_search and lsp_diagnostics refuse unknown or junk arguments by name with values never echoed, changing nothing — a non-string path no longer widens silently to the whole project, junk limits no longer fall back to defaults, and an env key does not run a bash command without it. Gate resources are pinned for every remaining tool too: the bash command, the git path, the LSP operation/file and diagnostics path/language, and the MCP tool name (catalog uri/prompt name), so a benign description cannot smuggle a denied call past a pattern rule. Nothing external was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "search-shape.html");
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

const out = join(root, "docs", "screenshots", "search-shape.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/search-shape.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
