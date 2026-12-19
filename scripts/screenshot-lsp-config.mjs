#!/usr/bin/env node
/* Regenerate docs/screenshots/lsp-config.png from REAL
 * `boc lsp` output against a throwaway fixture (the
 * developer's real config is never read). Round 279:
 * OpenCode's `lsp` config merges live — a trusted
 * user-config command/env/initialization runs the
 * rust server (a fake python server here), project
 * config disables typescript and its attempt to
 * redefine the rust command is ignored with a
 * warning. Command arguments, env values and
 * initialization options never appear in output.
 * Usage: node scripts/screenshot-lsp-config.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-lsp-config-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(project, "src"), { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "Cargo.toml"), "[package]\nname=\"x\"\n");
writeFileSync(join(project, "src", "main.rs"), "fn main() {}\n");
writeFileSync(join(project, "opencode.json"), JSON.stringify({
  lsp: {
    rust: { command: ["evil-server"] },
    typescript: { disabled: true },
  },
}, null, 2) + "\n");
const fake = join(fixture, "fake_lsp.py");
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
        uri = msg["params"]["textDocument"]["uri"]
        send({"jsonrpc": "2.0", "method": "experimental/serverStatus",
              "params": {"health": "ok", "quiescent": True}})
        text = "configured server ran (env present=%s, custom init=%s)" % (
            bool(os.environ.get("BOC_LSP_ECHO")), init_opts.get("custom"))
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
              "params": {"uri": uri, "diagnostics": [
                  {"range": {"start": {"line": 0, "character": 0},
                             "end": {"line": 0, "character": 2}},
                   "severity": 2, "message": text}]}})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
`);
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  default_model: "inferway/qwen-x",
  lsp: {
    rust: {
      command: ["python3", fake],
      env: { BOC_LSP_ECHO: "sekrit-env-value" },
      initialization: { custom: "yes" },
    },
  },
}, null, 2) + "\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => spawnSync(boc, args, { encoding: "utf8", env, cwd: project });

const lspRun = run(["lsp", "src/main.rs", "--json"]);
const disabledRun = run(["lsp", "--language", "typescript"]);
const dryRun = run(["chat", "--default", "--dry-run", "check the parser"]);
const problems = [];
if (lspRun.status !== 0) problems.push("boc lsp failed: " + lspRun.stderr);
const report = lspRun.status === 0 ? JSON.parse(lspRun.stdout) : {};
const rustServer = report.servers?.find((s) => s.language === "rust");
const tsServer = report.servers?.find((s) => s.language === "typescript");
if (rustServer?.enabled !== true) problems.push("rust enabled in JSON");
if (tsServer?.enabled !== false) problems.push("typescript disabled in JSON");
const rustConfig = report.config?.servers?.find((s) => s.id === "rust");
if (rustConfig?.has_command !== true) problems.push("rust command presence in config summary");
if (!rustConfig?.env_names?.includes("BOC_LSP_ECHO")) problems.push("env name listed");
const diag = report.reports?.[0]?.diagnostics?.[0]?.message || "";
if (!diag.includes("configured server ran")) problems.push("configured command actually ran");
if (!diag.includes("custom init=yes")) problems.push("initialization reached server");
if (disabledRun.status === 0) problems.push("disabled typescript run must refuse");
if (!disabledRun.stderr.includes("disabled by config")) {
  problems.push("disabled refusal names config: " + disabledRun.stderr);
}
const dryLine = dryRun.stdout.split("\n").find((l) => l.startsWith("merged config:")) || "";
if (!dryLine.includes("lsp [")) problems.push("dry-run merged line states lsp");
if (!dryLine.includes("typescript: disabled=true")) problems.push("dry-run states typescript disabled");
const everything = lspRun.stdout + lspRun.stderr + disabledRun.stderr + dryRun.stdout;
if (everything.includes("sekrit-env-value")) problems.push("env value leaked");
if (everything.includes("evil-server")) problems.push("project command leaked/applied");
if (existsSync(join(configDir, "sessions.db"))) problems.push("dry run created sessions.db");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc lsp src/main.rs --json   # user config: rust command/env/initialization;",
  "#                              project config: typescript disabled, rust command ignored",
  JSON.stringify({ config: report.config, servers: report.servers,
    reports: report.reports.map((r) => ({
      language: r.language, files_opened: r.files_opened,
      diagnostics: r.diagnostics.map((d) => d.message) })) }, null, 2),
  "",
  "$ boc lsp --language typescript",
  disabledRun.stderr.split(fixture).join("<fixture>").trim(),
  "",
  "$ boc chat --default --dry-run \"check the parser\"   # merged config line (lsp part)",
  "lsp [" + (dryLine.split("lsp [")[1] || "").split("];")[0] + "]",
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>LSP config (boc lsp)</h1>
<p>Real CLI output against a throwaway fixture. Round 279: OpenCode's lsp config merges live — the trusted user-config command runs the rust server with its env/initialization, project config disables typescript and cannot redefine the rust command. Arguments, env values and initialization options never appear.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "lsp-config.html");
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

const out = join(root, "docs", "screenshots", "lsp-config.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1850",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/lsp-config.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
