#!/usr/bin/env node
/* Regenerate docs/screenshots/lsp-custom.png from REAL
 * `boc lsp` output against a throwaway fixture (the
 * developer's real config is never read).
 * Round 281: a custom language server defined in
 * trusted user config (command + extensions) runs for
 * diagnostics and lsp operations; project config may
 * disable it by name but cannot define its own.
 * Usage: node scripts/screenshot-lsp-custom.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-lsp-custom-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(project, "src"), { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "src", "app.py"),
  "def widget():\n    return 'no'\n");
const fake = join(fixture, "fake_py_lsp.py");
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
        text = "incompatible return type (env=%s, strict=%s, languageId=%s)" % (
            os.environ.get("BOC_PY_ECHO", ""), init_opts.get("strict"),
            doc.get("languageId"))
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
              "params": {"uri": doc["uri"], "diagnostics": [
                  {"range": {"start": {"line": 1, "character": 11},
                             "end": {"line": 1, "character": 15}},
                   "severity": 1, "source": "pyright", "message": text}]}})
    elif method == "textDocument/hover":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {
            "contents": {"kind": "markdown", "value": "def widget() -> int"}}})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
`);
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  lsp: { pyright: {
    command: ["python3", fake, "--stdio"],
    extensions: [".py"],
    env: { BOC_PY_ECHO: "from-config" },
    initialization: { strict: true },
  } },
}, null, 2) + "\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => spawnSync(boc, args, { encoding: "utf8", env, cwd: project });

const diagRun = run(["lsp", "src/app.py", "--timeout", "20"]);
const hoverRun = run(["lsp", "query", "hover", "src/app.py", "1", "5", "--timeout", "20"]);
const jsonRun = run(["lsp", "--language", "pyright", "--json", "--timeout", "20"]);
// Project config: disable pyright by name (tighten-only
// works) and try to define its own server (refused).
writeFileSync(join(project, "opencode.json"), JSON.stringify({
  lsp: {
    pyright: { disabled: true },
    evil: { command: ["evil-server"], extensions: [".py"] },
  },
}, null, 2) + "\n");
const refuseRun = run(["lsp", "src/app.py", "--timeout", "20"]);

const problems = [];
if (diagRun.status !== 0) problems.push("diagnostics failed: " + diagRun.stderr);
if (!diagRun.stderr.includes("pyright: custom server, extensions [.py]")) {
  problems.push("custom listing: " + diagRun.stderr);
}
if (!diagRun.stdout.includes("pyright via pyright")) problems.push("report header");
if (!diagRun.stdout.includes("env=from-config")) problems.push("env reached server");
if (!diagRun.stdout.includes("languageId=python")) problems.push("languageId mapped");
if (hoverRun.status !== 0) problems.push("hover failed: " + hoverRun.stderr);
if (!hoverRun.stdout.includes("def widget() -> int")) problems.push("hover text shown");
const payload = jsonRun.status === 0 ? JSON.parse(jsonRun.stdout) : {};
const custom = (payload.servers || []).find((s) => s.language === "pyright");
if (!custom?.custom || !custom?.usable) problems.push("custom entry in JSON servers");
if (JSON.stringify(payload).includes("fake_py_lsp")) problems.push("command leaked in JSON");
if (refuseRun.status === 0) problems.push("project-disabled run must refuse");
if (!refuseRun.stderr.includes("disabled by config")) {
  problems.push("disable refusal by name: " + refuseRun.stderr);
}
if (!refuseRun.stderr.includes("lsp.evil.command")) {
  problems.push("project define warning: " + refuseRun.stderr);
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const clean = (text) => text.split(fixture).join("<fixture>").trim();
const shown = [
  "$ boc lsp src/app.py        # user config: lsp.pyright {command, extensions [.py], env, initialization}",
  clean(diagRun.stderr),
  diagRun.stdout.trim(),
  "",
  "$ boc lsp query hover src/app.py 1 5",
  hoverRun.stdout.trim(),
  "",
  "$ boc lsp --language pyright --json   # servers[] custom entry",
  JSON.stringify(custom, null, 2),
  "",
  "$ boc lsp src/app.py        # project opencode.json disables pyright, tries to define evil",
  clean(refuseRun.stderr),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Custom LSP servers (boc lsp)</h1>
<p>Real CLI output against a throwaway fixture. Round 281: a custom server defined in trusted user config (command + extensions, here a fake python server as "pyright" for .py) runs for diagnostics and lsp operations, permission-gated in the agent like the built-ins. Project config may disable it by name but cannot define or remap a server; command arguments are never shown.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "lsp-custom.html");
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

const out = join(root, "docs", "screenshots", "lsp-custom.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1650",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/lsp-custom.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
