#!/usr/bin/env node
/* Regenerate docs/screenshots/lsp-calls.png from REAL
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

const fixture = mkdtempSync(join(tmpdir(), "boc-lsp-calls-shot-"));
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
        caps = msg["params"]["capabilities"]["textDocument"]
        assert "implementation" in caps and "callHierarchy" in caps, caps
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/implementation":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"uri": root_uri + "/src/main.rs",
             "range": {"start": {"line": 0, "character": 3},
                       "end": {"line": 0, "character": 9}}},
            {"uri": "file:///elsewhere/impl.rs",
             "range": {"start": {"line": 0, "character": 0},
                       "end": {"line": 0, "character": 1}}}]})
    elif method == "textDocument/prepareCallHierarchy":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"name": "widget", "kind": 12, "detail": "fn widget()",
             "uri": root_uri + "/src/main.rs",
             "range": {"start": {"line": 0, "character": 0},
                       "end": {"line": 0, "character": 14}},
             "selectionRange": {"start": {"line": 0, "character": 3},
                                "end": {"line": 0, "character": 9}},
             "data": {"token": "opaque"}}]})
    elif method == "callHierarchy/incomingCalls":
        assert "position" not in msg["params"], msg["params"]
        assert msg["params"]["item"]["data"] == {"token": "opaque"}
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"from": {"name": "main", "kind": 12,
                      "uri": root_uri + "/src/main.rs",
                      "range": {"start": {"line": 1, "character": 0},
                                "end": {"line": 1, "character": 21}},
                      "selectionRange": {"start": {"line": 1, "character": 3},
                                         "end": {"line": 1, "character": 7}}},
             "fromRanges": [{"start": {"line": 1, "character": 12},
                             "end": {"line": 1, "character": 18}}]},
            {"from": {"name": "dep_caller", "kind": 12,
                      "uri": "file:///elsewhere/dep.rs",
                      "range": {"start": {"line": 0, "character": 0},
                                "end": {"line": 0, "character": 1}},
                      "selectionRange": {"start": {"line": 0, "character": 0},
                                         "end": {"line": 0, "character": 1}}},
             "fromRanges": []}]})
    elif method == "callHierarchy/outgoingCalls":
        assert msg["params"]["item"]["name"] == "widget"
        send({"jsonrpc": "2.0", "id": msg["id"], "result": [
            {"to": {"name": "helper", "kind": 12,
                    "uri": root_uri + "/src/main.rs",
                    "range": {"start": {"line": 0, "character": 0},
                              "end": {"line": 0, "character": 14}},
                    "selectionRange": {"start": {"line": 0, "character": 3},
                                       "end": {"line": 0, "character": 9}}},
             "fromRanges": [{"start": {"line": 0, "character": 10},
                             "end": {"line": 0, "character": 12}}]}]})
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

const implRun = run(["lsp", "query", "goToImplementation", "src/main.rs", "1", "4"]);
const prepRun = run(["lsp", "query", "prepareCallHierarchy", "src/main.rs", "1", "4"]);
const inRun = run(["lsp", "query", "incomingCalls", "src/main.rs", "1", "4", "--json"]);
const outRun = run(["lsp", "query", "outgoingCalls", "src/main.rs", "1", "4"]);
const refuseRun = run(["lsp", "query", "incomingCalls", "src/main.rs"]);
const problems = [];
if (implRun.status !== 0) problems.push("implementation failed: " + implRun.stderr);
if (!implRun.stdout.includes("src/main.rs:1:4")) problems.push("implementation location shown");
if (!implRun.stdout.includes("1 result(s) outside")) problems.push("outside omission stated");
if (implRun.stdout.includes("elsewhere")) problems.push("outside path leaked");
if (prepRun.status !== 0) problems.push("prepare failed: " + prepRun.stderr);
if (!prepRun.stdout.includes("widget (function)")) problems.push("prepared item shown");
if (prepRun.stdout.includes("opaque")) problems.push("opaque data leaked");
if (inRun.status !== 0) problems.push("incoming failed: " + inRun.stderr);
const incoming = inRun.status === 0 ? JSON.parse(inRun.stdout) : {};
if (incoming.report?.operation !== "incomingCalls") problems.push("operation in JSON");
if (incoming.report?.calls?.length !== 1) problems.push("one caller in JSON");
if (incoming.report?.calls?.[0]?.call_sites?.[0]?.path !== "src/main.rs") problems.push("call site path in JSON");
if (incoming.report?.outside_root_omitted !== 1) problems.push("outside caller counted");
if (inRun.stdout.includes("elsewhere") || inRun.stdout.includes("opaque")) problems.push("outside/data leaked in JSON");
if (outRun.status !== 0) problems.push("outgoing failed: " + outRun.stderr);
if (!outRun.stdout.includes("helper (function)")) problems.push("callee shown");
if (!outRun.stdout.includes("call at src/main.rs:1:11")) problems.push("outgoing call site shown");
if (refuseRun.status === 0) problems.push("incomingCalls without position must refuse");
if (!refuseRun.stderr.includes("needs a 1-based line")) {
  problems.push("refusal by name: " + refuseRun.stderr);
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc lsp query goToImplementation src/main.rs 1 4",
  implRun.stdout.trim(),
  "",
  "$ boc lsp query prepareCallHierarchy src/main.rs 1 4",
  prepRun.stdout.trim(),
  "",
  "$ boc lsp query incomingCalls src/main.rs 1 4 --json   # report.calls",
  JSON.stringify(incoming.report.calls, null, 2),
  "",
  "$ boc lsp query outgoingCalls src/main.rs 1 4",
  outRun.stdout.trim(),
  "",
  "$ boc lsp query incomingCalls src/main.rs",
  refuseRun.stderr.split(fixture).join("<fixture>").trim(),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>LSP implementation + call hierarchy (boc lsp query)</h1>
<p>Real CLI output against a throwaway fixture. Round 282: goToImplementation and call hierarchy (prepare/incoming/outgoing) run on the pooled, config-governed language server (a fake python server here, named by trusted user config). Incoming/outgoing prepare the item internally and send it back verbatim; outside-root results are counted and omitted; the agent tool is permission-gated like diagnostics.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "lsp-calls.html");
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

const out = join(root, "docs", "screenshots", "lsp-calls.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1700",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/lsp-calls.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
