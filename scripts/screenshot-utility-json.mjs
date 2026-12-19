#!/usr/bin/env node
/* Regenerate docs/screenshots/utility-json.png from REAL
 * `boc doctor|worktrees|diff|web|lsp|update|import` output.
 * Round 43: these seven were the last CLI surfaces that ignored
 * arguments they did not recognise — `doctor --bogus extra` ran
 * anyway, `worktrees bogus` listed, `worktrees create --json
 * <name>` baked the flag into the name, `diff a b --bogus`
 * diffed, `web search --json <q>` dropped the token from the
 * query, `lsp --json` took the flag as a path, `update
 * anything` checked, and `import file extra` imported anyway.
 * Now each parses strictly (unknown subcommands/flags,
 * duplicates and extras refused by name before anything runs
 * or is written) and speaks --json; plain text is unchanged.
 * Everything runs against a throwaway fixture: a real git repo,
 * a local HTTP server (fetch + a SearXNG-shaped search reply,
 * via --allow-private), and a fake language server speaking
 * just enough LSP. The imported API key is asserted absent
 * from stdout. Usage: node scripts/screenshot-utility-json.mjs */
import { execFile, execFileSync, spawnSync } from "node:child_process";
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
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}
const fixture = mkdtempSync(join(tmpdir(), "boc-utility-shot-"));
const project = join(fixture, "parser");
const configHome = join(fixture, "config");
mkdirSync(join(project, "src"), { recursive: true });
const write = (rel, text) => {
  const path = join(project, rel);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
};
write("README.md", "# Parser fixture\n");
write("Cargo.toml", "[package]\nname = \"parser\"\nversion = \"0.1.0\"\n");
write("src/main.rs", "fn main() { let x: i32 = \"no\"; }\n");
write("old.txt", "one\ntwo\nthree\n");
write("new.txt", "one\nTWO\nthree\nfour\n");
write("opencode.json", JSON.stringify({
  model: "acme/big",
  provider: {
    acme: {
      name: "Acme",
      options: { baseURL: "https://api.example.com", apiKey: "sk-fixture-secret" },
      models: { big: {} },
    },
  },
  mcp: { docs: { type: "remote", url: "https://mcp.example.com" } },
}, null, 2));
const git = (args) => execFileSync("git", args, { cwd: project, encoding: "utf8" });
git(["init", "-b", "main"]);
git(["config", "user.email", "test@example.invalid"]);
git(["config", "user.name", "Test"]);
git(["add", "."]);
git(["commit", "-m", "init"]);

// Fake language server: initialize, then on didOpen publish one
// in-root error and report quiescent (like the core test fake).
write("fake_lsp.py", `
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
while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": {"capabilities": {}}})
    elif method == "textDocument/didOpen":
        uri = msg["params"]["textDocument"]["uri"]
        send({"jsonrpc": "2.0", "method": "experimental/serverStatus",
              "params": {"health": "ok", "quiescent": True}})
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
              "params": {"uri": uri, "diagnostics": [
                  {"range": {"start": {"line": 0, "character": 19},
                             "end": {"line": 0, "character": 23}},
                   "severity": 1, "source": "rustc", "code": "E0308",
                   "message": "mismatched types"}]}})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": msg["id"], "result": None})
    elif method == "exit":
        break
`);
const fakeLsp = join(project, "fake_lsp.sh");
writeFileSync(fakeLsp, `#!/bin/sh\nexec python3 "${join(project, "fake_lsp.py")}"\n`);
chmodSync(fakeLsp, 0o755);

// Local HTTP: a page to fetch and a SearXNG-shaped search reply.
const server = createServer((req, res) => {
  if (req.url.startsWith("/search")) {
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify({
      results: [
        { title: "Rust language", url: "https://rust-lang.org", content: "A language empowering everyone" },
        { title: "Rust book", url: "https://doc.rust-lang.org/book", content: "The Rust Programming Language" },
      ],
    }));
  } else {
    res.writeHead(200, { "content-type": "text/html" });
    res.end("<html><body><h1>Fixture page</h1><p>Hello from the local server.</p></body></html>");
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

const env = {
  ...process.env,
  XDG_CONFIG_HOME: configHome,
  BOC_RUST_ANALYZER: fakeLsp,
  BOC_SEARXNG_URL: `http://127.0.0.1:${port}`,
};
delete env.BOC_UPDATE_URL;
const run = async (args, cwd = project) => {
  const { stdout, stderr } = await execFileAsync(boc, args, { encoding: "utf8", env, cwd });
  return (stderr + stdout).trimEnd();
};
const runFail = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project });
  if (r.status === 0) throw new Error(`boc ${args.join(" ")} unexpectedly succeeded`);
  return (r.stderr + r.stdout).trimEnd();
};
const excerpt = (json, n) => json.split("\n").slice(0, n).join("\n") + "\n  …";

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
try {
  const doctorJson = await run(["doctor", "--json", project]);
  show("boc doctor --json <project>   # first lines (shape asserted)", excerpt(doctorJson, 14));
  const worktreesJson = await run(["worktrees", "--json"]);
  show("boc worktrees --json", worktreesJson);
  const diffJson = await run(["diff", "old.txt", "new.txt", "--json"]);
  show("boc diff old.txt new.txt --json   # first lines", excerpt(diffJson, 16));
  const applyJson = await run(["diff", "apply", "old.txt", "new.txt", "--accept", "all", "--json"]);
  show("boc diff apply old.txt new.txt --accept all --json", applyJson);
  const fetchJson = await run(["web", "fetch", `http://127.0.0.1:${port}/page`, "--allow-private", "--json"]);
  show("boc web fetch http://127.0.0.1:<port>/page --allow-private --json", fetchJson);
  const searchJson = await run(["web", "search", "--limit", "2", "rust", "language", "--allow-private", "--json"]);
  show("boc web search --limit 2 rust language --allow-private --json   # SearXNG fixture", searchJson);
  const lspJson = await run(["lsp", "--language", "rust", "--timeout", "30", "--json"]);
  show("boc lsp --language rust --timeout 30 --json   # fake server fixture", excerpt(lspJson, 34));
  const updateJson = await run(["update", "check", "--json"]);
  show("boc update check --json   # no endpoint configured, honestly", updateJson);
  const importJson = await run(["import", "opencode.json", "--json"]);
  show("boc import opencode.json --json   # key by presence only", importJson);
  const badWorktrees = runFail(["worktrees", "bogus"]);
  show("boc worktrees bogus   # refused, not the list", badWorktrees);
  const configPath = join(configHome, "better-opencode", "config.json");
  const configBefore = readFileSync(configPath, "utf8");
  const badImport = runFail(["import", "opencode.json", "extra"]);
  show("boc import opencode.json extra   # refused, nothing rewritten", badImport);
  const badSearch = runFail(["web", "search", "--bogus", "rust"]);
  show("boc web search --bogus rust   # refused, token never dropped", badSearch);
  const badUpdate = runFail(["update", "anything"]);
  show("boc update anything   # refused before any endpoint", badUpdate);

  const problems = [];
  const doctor = JSON.parse(doctorJson);
  if (!Array.isArray(doctor.checks) || doctor.checks.length === 0) problems.push("doctor checks");
  if (doctorJson.includes("sk-fixture-secret")) problems.push("doctor leaks key");
  const worktrees = JSON.parse(worktreesJson);
  if (worktrees.count !== 1 || worktrees.worktrees[0].is_main !== true) problems.push("worktrees shape");
  if (worktrees.worktrees[0].branch !== "main") problems.push("worktrees branch");
  if (typeof worktrees.worktrees[0].dirty_files !== "number") problems.push("worktrees dirty count");
  const diff = JSON.parse(diffJson);
  if (diff.hunk_count !== 1 || diff.additions !== 2 || diff.deletions !== 1) problems.push("diff totals");
  if (diff.hunks[0].lines.some((l) => l.kind === "add" && l.content === "four")) {} else problems.push("diff hunk lines");
  const identical = JSON.parse(await run(["diff", "old.txt", "old.txt", "--json"]));
  if (identical.identical !== true || identical.hunk_count !== 0) problems.push("diff identical");
  const applied = JSON.parse(applyJson);
  if (applied.kept_hunks !== 1 || applied.result !== "one\nTWO\nthree\nfour\n") problems.push("diff apply result");
  if (applied.out !== null || applied.accepted[0] !== 0) problems.push("diff apply shape");
  const fetched = JSON.parse(fetchJson);
  if (fetched.status !== 200 || fetched.untrusted !== true) problems.push("fetch shape");
  if (!fetched.text.includes("Hello from the local server")) problems.push("fetch text");
  const search = JSON.parse(searchJson);
  if (search.count !== 2 || search.limit !== 2 || search.query !== "rust language") problems.push("search shape");
  if (search.results[0].url !== "https://rust-lang.org") problems.push("search result");
  if (searchJson.includes(String(port))) problems.push("search leaks SearXNG URL");
  const lsp = JSON.parse(lspJson);
  if (lsp.reports.length !== 1 || lsp.reports[0].language !== "rust") problems.push("lsp report");
  if (lsp.reports[0].error_count !== 1 || lsp.reports[0].complete !== true) problems.push("lsp counts/complete");
  const diag = lsp.reports[0].diagnostics[0];
  if (diag.code !== "E0308" || diag.severity_label !== "error" || diag.line !== 1) problems.push("lsp diagnostic");
  if (lsp.servers.find((s) => s.language === "rust")?.available !== true) problems.push("lsp server availability");
  const update = JSON.parse(updateJson);
  if (update.status !== "not_configured" || update.can_install !== false) problems.push("update honest stub");
  if (update.endpoint_configured !== false || update.latest_version !== null) problems.push("update nulls");
  const imported = JSON.parse(importJson);
  if (imported.provider_count !== 1 || imported.mcp_server_count !== 1) problems.push("import counts");
  if (imported.providers[0].has_api_key !== true) problems.push("import has_api_key");
  if (importJson.includes("sk-fixture-secret")) problems.push("import leaks key");
  if (readFileSync(configPath, "utf8") !== configBefore) problems.push("refused import rewrote config");
  // Worktree create/remove JSON against the fixture repo, and a
  // refused create that must create nothing.
  const branchesBefore = git(["branch", "--list", "boc/*"]);
  runFail(["worktrees", "create", "--bogus", "nope"]);
  if (git(["branch", "--list", "boc/*"]) !== branchesBefore) problems.push("refused create made a branch");
  const created = JSON.parse(await run(["worktrees", "create", "--json", "fix", "parser"]));
  if (created.worktree.branch !== "boc/fix-parser" || !created.session.id) problems.push("worktree create json");
  const listed = JSON.parse(await run(["worktrees", "list", "--json"]));
  if (listed.count !== 2) problems.push("worktree list after create");
  const removed = JSON.parse(await run(["worktrees", "remove", created.worktree.path, "--delete-branch", "--json"]));
  if (removed.removed.branch_deleted !== true) problems.push("worktree remove json");
  if (removed.retargeted_sessions.length !== 1) problems.push("worktree retargeted session");
  const pruned = JSON.parse(await run(["worktrees", "prune", "--json"]));
  if (pruned.pruned !== false || pruned.report !== "") problems.push("worktree prune json");
  for (const [out, needle] of [
    [badWorktrees, "unknown worktrees subcommand"],
    [badImport, "more than one file"],
    [badSearch, "unknown flag"],
    [badUpdate, "unknown update subcommand"],
  ]) {
    if (!out.includes(needle)) problems.push(`refusal wording: ${needle}`);
  }
  if (problems.length) {
    console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
    process.exit(1);
  }
} finally {
  server.close();
}

const shown = lines.join("\n").split(fixture).join("<fixture>").split(String(port)).join("<port>");
for (const needle of ['"checks"', '"is_main": true', '"hunk_count": 1',
                      '"kept_hunks": 1', '"untrusted": true', '"count": 2',
                      '"severity_label": "error"', '"status": "not_configured"',
                      '"has_api_key": true',
                      "unknown worktrees subcommand", "more than one file",
                      "unknown flag", "unknown update subcommand"]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("sk-fixture-secret")) {
  console.error("fixture secret in shown output -- refusing to render");
  process.exit(1);
}
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Utility commands as JSON (boc doctor / worktrees / diff / web / lsp / update / import)</h1>
<p>Real CLI output against a throwaway fixture (real git repo, local HTTP + SearXNG-shaped search, fake language server): these seven commands used to ignore unrecognised arguments, so a typo'd worktrees subcommand listed, a search token vanished from the query, and an extra import argument imported anyway. Now each speaks --json, unknown subcommands, flags and extras are refused by name before anything runs or is written, web content is marked untrusted, and the imported API key is reported by presence only.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "utility-json.html");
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
const out = join(root, "docs", "screenshots", "utility-json.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,5000",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/utility-json.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
