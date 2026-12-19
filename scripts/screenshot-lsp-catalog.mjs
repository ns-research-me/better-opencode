#!/usr/bin/env node
/* Regenerate docs/screenshots/lsp-catalog.png from REAL
 * `boc lsp` output against a throwaway fixture (the
 * developer's real config is never read).
 * Round 283: 28 built-in catalog definitions;
 * round 308: 32 (csharp/fsharp/julials/oxlint
 * added, eslint/razor custom-only);
 * installed commands only, never downloaded — a scan
 * skips + names uninstalled catalog servers, a
 * file-target run errors with the install hint.
 * Usage: node scripts/screenshot-lsp-catalog.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-lsp-catalog-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(project, "src"), { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "src", "app.py"),
  "def widget():\n    return 'no'\n");
writeFileSync(join(project, "src", "main.rs"), "fn main() {}\n");
writeFileSync(join(project, "src", "app.gleam"), "pub fn main() { Nil }\n");
writeFileSync(join(project, "src", "Program.cs"), "class P {}\n");
writeFileSync(join(project, "src", "Program.fs"), "let x = 1\n");
writeFileSync(join(project, "src", "main.jl"), "x = 1\n");
const fake = join(fixture, "fake_lsp.txt");
writeFileSync(fake, `
import json, os, sys
def read_msg():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        if line.lower().startswith(b"content-length:"):
            length = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(length))
def send(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\\r\\n\\r\\n" % len(body) + body)
    sys.stdout.buffer.flush()
init_opts = {}
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        init_opts = msg["params"].get("initializationOptions") or {}
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/didOpen":
        doc = msg["params"]["textDocument"]
        send({"jsonrpc": "2.0", "method": "experimental/serverStatus",
              "params": {"health": "ok", "quiescent": True}})
        text = "fake-server diagnostic (languageId=%s)" % doc.get("languageId")
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
              "params": {"uri": doc["uri"], "diagnostics": [
                  {"range": {"start": {"line": 1, "character": 11},
                             "end": {"line": 1, "character": 15}},
                   "severity": 1, "source": "fake", "message": text}]}})
    elif method == "textDocument/hover":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {
            "contents": {"kind": "markdown", "value": "def widget() -> int"}}})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
`);
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  lsp: { rust: { command: ["python3", fake] } },
}, null, 2) + "\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config"),
  BOC_GLEAM: "/nonexistent/boc-gleam", BOC_PYRIGHT: "/nonexistent/boc-pyright",
  BOC_CSHARP_LS: "/nonexistent/boc-csharp-ls",
  BOC_FSAUTOCOMPLETE: "/nonexistent/boc-fsautocomplete",
  BOC_JULIA: "/nonexistent/boc-julia" };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args, extraEnv = {}) => spawnSync(boc, args,
  { encoding: "utf8", env: { ...env, ...extraEnv }, cwd: project });

const scanRun = run(["lsp", "--timeout", "20"]);
/* No env override for the file run, so the real
 * install hint shows (PATH kept minimal so no
 * csharp-ls can be found). */
const fileEnv = { PATH: "/usr/bin:/bin" };
const fileRun = (() => {
  const saved = env.BOC_CSHARP_LS;
  delete env.BOC_CSHARP_LS;
  const result = run(["lsp", "src/Program.cs", "--timeout", "20"], fileEnv);
  env.BOC_CSHARP_LS = saved;
  return result;
})();
const jsonRun = run(["lsp", "--language", "rust", "--json", "--timeout", "20"]);

const problems = [];
if (scanRun.status !== 0) problems.push("scan failed: " + scanRun.stderr);
if (!scanRun.stderr.includes("not installed (skipped in scans, never downloaded")) {
  problems.push("not-installed line: " + scanRun.stderr);
}
if (!scanRun.stdout.includes("rust via rust-analyzer")) problems.push("rust report header");
if (!scanRun.stdout.includes("skipped csharp, fsharp, gleam, julials, pyright")) {
  problems.push("skipped named in report: " + scanRun.stdout);
}
if (fileRun.status === 0) problems.push("uninstalled csharp file run must error");
if (!fileRun.stderr.includes("csharp: csharp-ls NOT found")
    && !fileRun.stderr.includes("BOC_CSHARP_LS is set")) {
  problems.push("install hint: " + fileRun.stderr);
}
if (!fileRun.stderr.includes("dotnet tool install --global csharp-ls")) {
  problems.push("csharp install route: " + fileRun.stderr);
}
const payload = jsonRun.status === 0 ? JSON.parse(jsonRun.stdout) : {};
const catalog = (payload.servers || []).filter((s) => !s.custom);
if (catalog.length !== 32) problems.push("catalog servers in JSON: " + catalog.length);
for (const id of ["csharp", "fsharp", "julials", "oxlint"]) {
  if (!catalog.some((s) => s.language === id)) problems.push("missing catalog " + id);
}
for (const id of ["eslint", "razor"]) {
  if (catalog.some((s) => s.language === id)) problems.push(id + " must stay custom-only");
}
const pyright = catalog.find((s) => s.language === "pyright");
if (!pyright || pyright.custom || pyright.available) problems.push("pyright catalog entry");
if (JSON.stringify(payload).includes("fake_lsp")) problems.push("command leaked in JSON");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const clean = (text) => text.split(fixture).join("<fixture>").trim();
const shown = [
  "$ boc lsp        # .rs + .gleam + .py + .cs + .fs + .jl; only rust installed",
  clean(scanRun.stderr),
  scanRun.stdout.trim(),
  "",
  "$ boc lsp src/Program.cs        # file-target run of an uninstalled catalog server",
  clean(fileRun.stderr),
  "",
  "$ boc lsp --language rust --json   # servers[]: 32 catalog entries, pyright shown",
  JSON.stringify(pyright, null, 2),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Built-in LSP catalog (boc lsp)</h1>
<p>Real CLI output against a throwaway fixture. Round 308: 32 of OpenCode's 34 built-in LSP servers defined (csharp/fsharp/julials/oxlint added; eslint/razor custom-only) — definitions only, a server spawns only when its command is already installed and is never downloaded. A scan skips and names uninstalled catalog servers; a file-target run errors with the install hint, never as "no problems".</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "lsp-catalog.html");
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

const out = join(root, "docs", "screenshots", "lsp-catalog.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/lsp-catalog.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
