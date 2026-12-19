#!/usr/bin/env node
/* Regenerate docs/screenshots/read-paging.png
 * from REAL `boc` output against a throwaway
 * fixture (XDG_CONFIG_HOME + a local mock
 * OpenAI-compatible endpoint; the developer's
 * real config/sessions are never read or
 * written). Round 347: OpenCode `read`
 * numbered file pages — the mock model calls
 * read_file with offset/limit, the real tool
 * returns a numbered page, and the mock echoes
 * the tool result it received so the page is
 * visible in CLI stdout; a second call with
 * neither argument shows the exact whole-file
 * read staying unnumbered, and `boc
 * permissions check read src/config.txt` names
 * the existing read gate. Nothing external is
 * contacted; the only server is the local
 * fixture mock.
 * Usage: node scripts/screenshot-read-paging.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-read-paging-shot-"));
const repo = join(fixture, "parser");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(repo, "src"), { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(repo, "src", "config.txt"),
  "host = example\nport = 8080\ntimeout = 30\nretries = 3\n" +
  "region = eu\ndebug = false\n");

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
      const args = String(prompt).includes("whole")
        ? { path: "src/config.txt" }
        : { path: "src/config.txt", offset: 2, limit: 3 };
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_read", type: "function",
          function: { name: "read_file",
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
  const chat = await run(["chat", "--yes", "--no-save", "--tools", "read_file",
    "--default", "read the config page"]);
  const toolLine = chat.stderr.split("\n")
    .filter((line) => line.startsWith("[tool")).join("\n");
  lines.push("$ boc chat --yes --no-save --tools read_file --default \"read the config page\"   # mock model calls read_file {path:\"src/config.txt\", offset:2, limit:3}",
    toolLine, chat.stdout.trimEnd(), "");
  const whole = await run(["chat", "--yes", "--no-save", "--tools", "read_file",
    "--default", "read the whole config"]);
  lines.push("$ boc chat --yes --no-save --tools read_file --default \"read the whole config\"   # neither offset nor limit: exact whole file, no number prefixes",
    whole.stdout.trimEnd(), "");
  const offered = (requests[0]?.tools || []).map((t) => t.function?.name);
  if (JSON.stringify(offered) !== JSON.stringify(["read_file"])) {
    throw new Error("wire tools wrong: " + offered.join(","));
  }
  const perm = await run(["permissions", "check", "read", "src/config.txt"]);
  lines.push("$ boc permissions check read src/config.txt   # a paged read checks the existing read gate, path as resource",
    (perm.stderr + perm.stdout).trimEnd(), "");
} finally {
  server.close();
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "[tool] read_file",
  "src/config.txt (file, 6 lines)",
  "3: timeout = 30",
  "4: retries = 3",
  "5: region = eu",
  "showing lines 3-5 of 6; use offset=5 to continue",
  "host = example",
  "debug = false",
  "allow",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("1: host = example") ||
    shown.includes("fixture-key-not-real") || shown.includes(fixture)) {
  console.error("fixture path or key echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Read tool numbered file page (read_file)</h1>
<p>Real CLI output against a throwaway fixture with a local mock provider (round 347): read_file with offset/limit returns an OpenCode-style numbered page — header with the project-relative file and line count, 1-based "N: " prefixes that are not part of the file, at most 2000 lines and 50 KiB per page (header and note counted in tool_output), lines shortened after 2000 characters, and an honest showing/continue note. With neither argument the read stays the exact whole-file content with no prefixes, so edit_file/apply_patch exact text is safe — the stated deviation from OpenCode, whose every text read is numbered. Offset stays 0-based, no image/PDF pass-through, and the permission gate is the existing read gate with the path as resource. Nothing external was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "read-paging.html");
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

const out = join(root, "docs", "screenshots", "read-paging.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,760",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/read-paging.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
