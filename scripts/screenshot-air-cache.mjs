#!/usr/bin/env node
/* Regenerate docs/screenshots/air-cache.png
 * from REAL `boc` output against a throwaway
 * fixture (XDG_CONFIG_HOME + a local mock
 * OpenAI-compatible endpoint; the developer's
 * real config/sessions are never read or
 * written). Round 355: the `air` R-formatter
 * identity probe verdict is cached for the
 * process lifetime keyed on the resolved
 * binary's identity, the project root and the
 * configured environment — the mock model
 * writes two `.R` files in one turn, the fake
 * project-local `air` counts its `--help`
 * probes in a file, and exactly one probe runs
 * while both files are formatted. A swapped
 * binary or changed environment re-probing is
 * Rust-tested with fake binaries. Nothing
 * external is contacted; the only server is
 * the local mock.
 * Usage: node scripts/screenshot-air-cache.mjs */
import { execFile, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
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

const fixture = mkdtempSync(join(tmpdir(), "boc-air-cache-shot-"));
const repo = join(fixture, "r-project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(repo, "vendor", "bin"), { recursive: true });
mkdirSync(configDir, { recursive: true });
const counter = join(repo, "probes.txt");
const air = join(repo, "vendor", "bin", "air");
writeFileSync(air,
  "#!/bin/sh\n" +
  "if [ \"$1\" = \"--help\" ]; then\n" +
  `  printf 'probe\\n' >> '${counter}'\n` +
  "  printf 'Air: an R language formatter\\nUsage: air <COMMAND>\\n'\n" +
  "  exit 0\n" +
  "fi\n" +
  "printf '# air-formatted\\n' >> \"$2\"\n");
chmodSync(air, 0o755);

const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    const parsed = JSON.parse(body || "{}");
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    const toolResults = (parsed.messages || []).filter((m) => m.role === "tool");
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (toolResults.length === 0) {
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_a", type: "function",
          function: { name: "write_file",
            arguments: JSON.stringify({ path: "a.R", content: "x <- 1\n" }) } }] }, null) +
        chunk({}, "tool_calls") + "data: [DONE]\n\n");
    } else if (toolResults.length === 1) {
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_b", type: "function",
          function: { name: "write_file",
            arguments: JSON.stringify({ path: "b.R", content: "y <- 2\n" }) } }] }, null) +
        chunk({}, "tool_calls") + "data: [DONE]\n\n");
    } else {
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: "Both files written. Last tool result:\n" +
          String(toolResults[toolResults.length - 1].content) }, null) +
        chunk({}, "stop") + "data: [DONE]\n\n");
    }
  });
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  formatter: true,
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

let chat;
try {
  chat = await execFileAsync(boc,
    ["chat", "--yes", "--no-save", "--tools", "write_file",
      "--default", "write a.R then b.R"],
    { env, encoding: "utf8", cwd: repo, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
} finally {
  server.close();
}
if (chat.status !== 0) {
  throw new Error(`boc chat failed: ${chat.stderr}${chat.stdout}`);
}

const probes = existsSync(counter)
  ? readFileSync(counter, "utf8").split("\n").filter(Boolean).length
  : 0;
const aText = readFileSync(join(repo, "a.R"), "utf8");
const bText = readFileSync(join(repo, "b.R"), "utf8");
const toolLines = chat.stderr.split("\n")
  .filter((line) => line.startsWith("[tool")).join("\n");
const shown = [
  "$ boc chat --yes --no-save --tools write_file --default \"write a.R then b.R\"   # mock writes both .R files in one turn; formatters enabled in user config",
  toolLines,
  chat.stdout.trimEnd(),
  "",
  `# fake air --help probes counted in probes.txt: ${probes} (one probe, two formats)`,
  "# a.R and b.R on disk:",
  "a.R: " + JSON.stringify(aText),
  "b.R: " + JSON.stringify(bText),
].join("\n").split(fixture).join("<fixture>");

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(probes === 1, `exactly one air --help probe (got ${probes})`);
expect(aText.includes("# air-formatted"), "a.R formatted by air");
expect(bText.includes("# air-formatted"), "b.R formatted by air");
expect(shown.includes("formatted with air"), "tool result notes air formatting");
expect(!shown.includes("fixture-key-not-real"), "fixture key never echoed");
expect(!shown.includes(fixture), "fixture path never echoed");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  console.error(shown);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>air formatter — cached identity probe</h1>
<p>Real CLI output against a throwaway fixture with a local mock provider (round 355): two .R files written in one turn are both formatted by the fake project-local air, while its --help identity probe runs exactly once. The completed verdict is cached for the process lifetime keyed on the resolved binary's canonical path, file identity, length and mtime, the project root and a digest of the configured environment, so a swapped binary or changed environment re-probes and never inherits a trusted verdict; a spawn failure or timeout is inconclusive and never cached. Nothing external was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "air-cache.html");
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

const out = join(root, "docs", "screenshots", "air-cache.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/air-cache.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
