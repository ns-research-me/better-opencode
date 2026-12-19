#!/usr/bin/env node
/* Regenerate docs/screenshots/lsp-tool.png from REAL
 * `boc lsp query` output against a throwaway fixture
 * (the developer's real config is never read).
 * Round 280: the OpenCode `lsp` tool operations
 * (goToDefinition / hover / documentSymbol shown)
 * run on the pooled, config-governed server — here a
 * fake python server named by trusted user config.
 * Outside-root results are counted and omitted;
 * `--query` off workspaceSymbol refuses by name.
 * Usage: node scripts/screenshot-lsp-tool.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-lsp-tool-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(project, "src"), { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "Cargo.toml"), "[package]\nname=\"x\"\n");
writeFileSync(join(project, "src", "main.rs"),
  "fn widget() {}\nfn main() { widget(); }\n");
const fake = join(fixture, "fake_lsp.py");
writeFileSync(fake, `
import json, sys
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
root_uri = None
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        root_uri = msg["params"]["rootUri"]
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/definition":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"targetUri": root_uri + "/src/main.rs",
             "targetRange": {"start": {"line": 0, "character": 0},
                             "end": {"line": 0, "character": 14}},
             "targetSelectionRange": {"start": {"line": 0, "character": 3},
                                      "end": {"line": 0, "character": 9}}},
            {"uri": "file:///elsewhere/dep.rs",
             "range": {"start": {"line": 0, "character": 0},
                       "end": {"line": 0, "character": 1}}}]})
    elif method == "textDocument/hover":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {
            "contents": {"kind": "markdown",
                         "value": "\`\`\`rust\\nfn widget()\\n\`\`\`"}}})
    elif method == "textDocument/documentSymbol":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"name": "widget", "kind": 12,
             "range": {"start": {"line": 0, "character": 0},
                       "end": {"line": 0, "character": 14}},
             "selectionRange": {"start": {"line": 0, "character": 3},
                                "end": {"line": 0, "character": 9}}},
            {"name": "main", "kind": 12,
             "range": {"start": {"line": 1, "character": 0},
                       "end": {"line": 1, "character": 21}},
             "selectionRange": {"start": {"line": 1, "character": 3},
                                "end": {"line": 1, "character": 7}}}]})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
`);
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  lsp: { rust: { command: ["python3", fake] } },
}, null, 2) + "\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => spawnSync(boc, args, { encoding: "utf8", env, cwd: project });

const defRun = run(["lsp", "query", "goToDefinition", "src/main.rs", "2", "13"]);
const hoverRun = run(["lsp", "query", "hover", "src/main.rs", "2", "13"]);
const symRun = run(["lsp", "query", "documentSymbol", "src/main.rs", "--json"]);
const refuseRun = run(["lsp", "query", "hover", "src/main.rs", "2", "13", "--query", "x"]);
const problems = [];
if (defRun.status !== 0) problems.push("definition failed: " + defRun.stderr);
if (!defRun.stdout.includes("src/main.rs:1:4")) problems.push("definition location shown");
if (!defRun.stdout.includes("1 result(s) outside")) problems.push("outside omission stated");
if (defRun.stdout.includes("elsewhere")) problems.push("outside path leaked");
if (hoverRun.status !== 0) problems.push("hover failed: " + hoverRun.stderr);
if (!hoverRun.stdout.includes("fn widget()")) problems.push("hover text shown");
if (!hoverRun.stdout.includes("server-supplied")) problems.push("hover labelled");
if (symRun.status !== 0) problems.push("documentSymbol failed: " + symRun.stderr);
const sym = symRun.status === 0 ? JSON.parse(symRun.stdout) : {};
if (sym.report?.symbols?.length !== 2) problems.push("two symbols in JSON");
if (sym.report?.operation !== "documentSymbol") problems.push("operation in JSON");
if (refuseRun.status === 0) problems.push("--query on hover must refuse");
if (!refuseRun.stderr.includes("only applies to workspaceSymbol")) {
  problems.push("refusal by name: " + refuseRun.stderr);
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc lsp query goToDefinition src/main.rs 2 13",
  defRun.stdout.trim(),
  "",
  "$ boc lsp query hover src/main.rs 2 13",
  hoverRun.stdout.trim(),
  "",
  "$ boc lsp query documentSymbol src/main.rs --json   # report.symbols",
  JSON.stringify(sym.report.symbols, null, 2),
  "",
  "$ boc lsp query hover src/main.rs 2 13 --query x",
  refuseRun.stderr.split(fixture).join("<fixture>").trim(),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>LSP tool operations (boc lsp query)</h1>
<p>Real CLI output against a throwaway fixture. Round 280: goToDefinition / findReferences / hover / documentSymbol / workspaceSymbol run on the pooled, config-governed language server (a fake python server here, named by trusted user config). Outside-root results are counted and omitted; the agent tool is permission-gated like diagnostics.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "lsp-tool.html");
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

const out = join(root, "docs", "screenshots", "lsp-tool.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/lsp-tool.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
