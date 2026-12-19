#!/usr/bin/env node
/* Regenerate docs/screenshots/tui.png from the REAL `boc tui`
 * (round 372) driven through a PTY against a throwaway fixture
 * (XDG_CONFIG_HOME + a local mock OpenAI-compatible endpoint;
 * the developer's real config/keyring are never used).
 *
 * The PTY driver asserts, in order: non-TTY `boc tui` refuses
 * by name; the TUI opens (header/sessions/composer/status);
 * a submitted prompt streams a tool call, the permission
 * overlay appears and `y` lets bash run; the reply streams in;
 * Tab toggles Plan; a slow turn queues the next prompt mid-turn
 * (round 378: /queue overlay lists it, Tab to Plan does not
 * re-mode it, it drains in its captured Build mode after the
 * clean finish); round 380 `@` autocomplete opens over the
 * composer (agents first, then project files), Enter inserts
 * the picked @path without sending, Esc closes the menu
 * without stopping anything; round 391 Ctrl+F attach picker
 * toggles a text file and an image into the next prompt (the
 * mock asserts both arrived: attached-context section and an
 * image_url part); round 392 Ctrl+R MCP resource picker
 * (the fake MCP server is only added to the fixture config
 * just before Ctrl+R, proving startup/@ typing spawned
 * nothing; listing is list-calls only with the disabled
 * server unspawned, Enter inserts @docs:memo://parser-notes
 * and the submitted turn fetches it); a later turn's
 * `question` tool renders
 * the question overlay and a typed `1` answers it; Ctrl+D
 * opens the read-only diff; /help opens help; a resize
 * re-renders without the sidebar; Ctrl+Q quits with the
 * alternate screen left and echo restored. The screenshot
 * shows the captured permission, question and final frames
 * (ANSI stripped, near-black theme) — real terminal output,
 * not a mock-up.
 * Usage: node scripts/screenshot-tui.mjs */
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
const cargo = process.env.CARGO || join(homedir(), ".cargo", "bin", "cargo");
execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
  { cwd: root, stdio: "inherit" });

const fixture = mkdtempSync(join(tmpdir(), "boc-tui-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "hello from the fixture\n");
mkdirSync(join(project, "src"), { recursive: true });
mkdirSync(join(project, "docs"), { recursive: true });
writeFileSync(join(project, "src", "main.rs"), "fn main() {}\n");
writeFileSync(join(project, "src", "lib.rs"), "pub fn lib() {}\n");
writeFileSync(join(project, "docs", "guide.md"), "# Guide\n");
/* 1x1 PNG (round 391 attach picker image row). */
writeFileSync(join(project, "shot.png"), Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFAAH/q842iQAAAABJRU5ErkJggg==",
  "base64"));

/* Round 392 fake MCP stdio server: marker + method log prove
 * when it spawns and that listing never reads a resource.
 * It is added to mcp.json by the PTY driver only just before
 * Ctrl+R, so earlier turns/@ typing cannot have spawned it. */
import { readFileSync } from "node:fs";
const mcpMarker = join(fixture, "mcp-spawns.txt");
const mcpMethods = join(fixture, "mcp-methods.txt");
const mcpScript = join(fixture, "fake_mcp.py");
writeFileSync(mcpScript, `
import json, sys
with open(${JSON.stringify(mcpMarker)}, "a") as f:
    f.write("spawn\\n")
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    with open(${JSON.stringify(mcpMethods)}, "a") as f:
        f.write(str(msg.get("method")) + "\\n")
    if "id" not in msg:
        continue
    method = msg.get("method")
    if method == "initialize":
        result = {"protocolVersion": "2024-11-05",
                  "serverInfo": {"name": "fake-docs", "version": "1"},
                  "capabilities": {"tools": {}, "resources": {}}}
    elif method == "tools/list":
        result = {"tools": []}
    elif method == "resources/list":
        result = {"resources": [
            {"uri": "memo://parser-notes", "name": "Parser notes",
             "mimeType": "text/plain"},
            {"uri": "urn:example:thing", "name": "URN thing"}]}
    elif method == "resources/templates/list":
        result = {"resourceTemplates": [
            {"uriTemplate": "memo://{id}", "name": "Memo by id",
             "mimeType": "text/plain"}]}
    elif method == "resources/read":
        result = {"contents": [{"uri": msg["params"]["uri"],
                  "mimeType": "text/plain",
                  "text": "Parser design notes body."}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
`);

const requests = [];
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    requests.push(JSON.parse(body || "{}"));
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    const usage = "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [], usage: { prompt_tokens: 11, completion_tokens: 5, total_tokens: 16 },
    }) + "\n\n";
    const tool = (id, name, args) =>
      chunk({ role: "assistant", content: "" }, null) +
      chunk({ tool_calls: [{ index: 0, id, type: "function",
        function: { name, arguments: JSON.stringify(args) } }] }, null) +
      chunk({}, "tool_calls") + usage + "data: [DONE]\n\n";
    const text = (reply) => {
      const half = Math.ceil(reply.length / 2);
      return chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: reply.slice(0, half) }, null) +
        chunk({ content: reply.slice(half) }, null) +
        chunk({}, "stop") + usage + "data: [DONE]\n\n";
    };
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (requests.length === 1) {
      res.end(tool("call_bash", "bash", { command: "echo tui-ok" }));
    } else if (requests.length === 2) {
      res.end(text("Ran it in the terminal: tui-ok. This reply streamed into the TUI."));
    } else if (requests.length === 3) {
      /* Slow turn (round 378): long enough to queue behind it. */
      setTimeout(() => res.end(text("Slow first reply done.")), 3000);
    } else if (requests.length === 4) {
      res.end(text("Queued reply received in captured Build mode."));
    } else if (requests.length === 5) {
      res.end(tool("call_q", "question", { questions: [{
        header: "Scope", question: "Apply to all files?",
        options: [{ label: "All", description: "every file" },
                  { label: "One", description: "just this one" }],
      }] }));
    } else if (requests.length === 6) {
      res.end(text("You picked All — noted."));
    } else if (JSON.stringify(requests.at(-1)).includes("Parser design notes body")) {
      res.end(text("Resource received in the TUI."));
    } else {
      res.end(text("Attached files received."));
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
  ACME_API_KEY: "fixture-key-never-shown",
  TERM: "xterm-256color",
};
delete env.BOC_UPDATE_URL; delete env.BOC_TUI_BRIDGE;

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };

/* Non-TTY refusal first: piped stdin/stdout, named, non-zero. */
const piped = spawnSync(boc, ["tui"], { encoding: "utf8", env, cwd: project, input: "" });
expect(piped.status !== 0, "non-TTY tui exits non-zero");
expect((piped.stderr || "").includes("needs an interactive terminal"),
  "non-TTY refusal names the terminal requirement");
expect((piped.stderr || "").includes("boc chat"), "refusal names the scripted route");
expect(!(piped.stdout || "").includes("\x1b["), "no escape codes sprayed into a pipe");

/* Help + completions carry the new command. */
const help = spawnSync(boc, ["help", "tui"], { encoding: "utf8", env, cwd: project });
expect(help.stdout.includes("boc tui"), "help tui renders");
expect(help.stdout.includes("Ctrl+O"), "help names the model picker key");
expect(help.stdout.includes("/queue manages"), "help names the prompt queue");
expect(help.stdout.includes("@ file/agent autocomplete"),
  "help names @ autocomplete");
expect(help.stdout.includes("Ctrl+F") && help.stdout.includes("/attach file picker"),
  "help names the attach picker");
expect(help.stdout.includes("Ctrl+R") && help.stdout.includes("/resources MCP resource"),
  "help names the MCP resource picker");
const mcpHelp = spawnSync(boc, ["help"], { encoding: "utf8", env, cwd: project });
expect(mcpHelp.stdout.includes("boc mcp resources [--json]"),
  "help names boc mcp resources");
const completions = spawnSync(boc, ["completions", "bash"], { encoding: "utf8", env, cwd: project });
expect(completions.stdout.includes("tui"), "completions carry tui");

/* PTY drive (python3 pty module; frames captured raw). */
const driver = `
import fcntl, os, pty, re, select, signal, struct, subprocess, sys, termios, time

boc, project, config_dir, mcp_script, mcp_marker = sys.argv[1:6]
master, slave = pty.openpty()
def winsize(rows, cols):
    fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
winsize(32, 110)
proc = subprocess.Popen([boc, "tui"], cwd=project, env=os.environ,
                        stdin=slave, stdout=slave, stderr=slave, close_fds=True)
os.close(slave)
raw = b""
def drain(seconds=0.2):
    global raw
    end = time.time() + seconds
    while time.time() < end:
        r, _, _ = select.select([master], [], [], 0.05)
        if master in r:
            try:
                data = os.read(master, 65536)
            except OSError:
                break
            if not data:
                break
            raw += data
            end = time.time() + seconds
def plain(data):
    return re.sub(rb"\\x1b\\[[0-9;?]*[A-Za-z]", b"", data).decode("utf-8", "replace")
def wait_for(needle, timeout=12):
    start = time.time()
    while time.time() - start < timeout:
        drain(0.15)
        if needle in plain(raw):
            return True
        if proc.poll() is not None:
            drain(0.3)
            return needle in plain(raw)
    return False
def last_frame():
    parts = raw.split(b"\\x1b[H")
    return plain(parts[-1]).replace("\\r", "")
def frame_with(needle):
    for part in reversed(raw.split(b"\\x1b[H")):
        text = plain(part).replace("\\r", "")
        if needle in text:
            return "\\n".join(line.rstrip() for line in text.split("\\n"))
    return ""
def send(data):
    os.write(master, data.encode() if isinstance(data, str) else data)
    drain(0.25)

checks = []
def check(label, cond):
    checks.append((label, bool(cond)))
    print(("ok   " if cond else "FAIL ") + label, file=sys.stderr, flush=True)

check("opens with header", wait_for("Better OpenCode"))
check("sessions sidebar", "Sessions" in plain(raw))
check("composer placeholder", "Ask anything" in plain(raw))
check("model indicator", "acme/acme-1" in plain(raw))
send("run echo and tell me\\r")
ok_perm = wait_for("allow tool")
check("permission overlay", ok_perm)
if not ok_perm:
    print(last_frame(), file=sys.stderr, flush=True)
perm_frame = frame_with("allow tool")
send("y")
check("reply streamed", wait_for("streamed into the TUI"))
check("tool result shown", "tui-ok" in plain(raw))
send("\\t")
check("tab to plan", wait_for("Plan mode"))
send("\\t")
drain(0.4)
send("slow first prompt\\r")
check("slow turn running", wait_for("Enter queues the next prompt"))
send("queued follow-up\\r")
check("prompt queued mid-turn", wait_for("queued (1)"))
send("\\t")  # Plan now; the queued prompt captured Build
check("tab to plan while queued", wait_for("Plan mode"))
send("/queue\\r")
check("queue overlay", wait_for("Queued prompts (1/10)"))
queue_frame = frame_with("Queued prompts")
check("queue overlay lists captured mode", "Build" in queue_frame and "queued follow-up" in queue_frame)
send("\\x1b")
check("queued prompt drained after clean finish", wait_for("Queued reply received"))
drain(0.5)
check("captured Build restored on drain", "Build" in last_frame())
send("ask me about scope\\r")
check("question overlay", wait_for("Apply to all files?"))
question_frame = frame_with("Apply to all files?")
send("1\\r")
check("question answered", wait_for("You picked All"))
# Round 380: @ autocomplete — menu over the composer, Enter
# inserts the picked @path and sends nothing (request count
# asserted in the outer script), Esc closes without clearing.
send("see @mai")
check("mention menu opens", wait_for("@ mention"))
drain(0.5)
check("mention menu lists the file", "@src/main.rs" in last_frame() and "file" in last_frame())
mention_frame = frame_with("@ mention")
send("\\r")
drain(0.5)
check("enter picks the file", "see @src/main.rs" in last_frame())
check("menu closed after pick", "@ mention" not in last_frame())
send("\\x03")  # Ctrl+C clears the composer
send("@exp")
drain(0.6)
check("mention menu lists the agent", "@explore" in last_frame() and "agent" in last_frame())
send("\\x1b")
drain(0.5)
check("esc closes menu, text kept", "@ mention" not in last_frame() and "@exp" in last_frame())
send("\\x03")
# Round 391: Ctrl+F attach picker — filter, toggle a text
# file and an image (picker stays open), Esc, then submit;
# the outer script asserts both reached the mock provider.
send("\\x06")  # Ctrl+F
check("attach picker opens", wait_for("Attach a project file"))
send("guide")
drain(0.5)
check("attach picker filters", "docs/guide.md" in last_frame())
send("\\r")
drain(0.5)
check("attach toggles on", "attached" in last_frame())
attach_frame = frame_with("Attach a project file")
send("\\x7f" * 5)
send("shot")
drain(0.5)
check("attach picker lists image", "shot.png" in last_frame() and "image?" in last_frame())
send("\\r")
send("\\x1b")
drain(0.5)
check("attach summary on close", "attached (2/16)" in last_frame())
send("explain the attached files\\r")
check("attached turn replies", wait_for("Attached files received"))
# Round 392: add the MCP servers only now — startup, turns
# and @ typing above cannot have spawned them (marker absent).
import json as _json, os as _os
check("no MCP spawn before Ctrl+R", not _os.path.exists(mcp_marker))
with open(_os.path.join(config_dir, "mcp.json"), "w") as f:
    _json.dump({"mcpServers": {
        "docs": {"type": "stdio", "command": "python3", "args": [mcp_script]},
        "off": {"type": "stdio", "command": "python3", "args": [mcp_script],
                "enabled": False}}}, f)
send("\\x12")  # Ctrl+R
check("resource picker opens", wait_for("MCP resources"))
check("resource row listed", wait_for("@docs:memo://parser-notes"))
drain(0.5)
check("template row listed", "memo://{id}" in last_frame())
check("not-attachable row named", "not attachable" in last_frame())
check("disabled server named skipped", "off: disabled" in last_frame())
resources_frame = frame_with("MCP resources")
send("\\r")
drain(0.5)
check("enter inserts mention", "@docs:memo://parser-notes" in last_frame())
check("picker closed after insert", "MCP resources —" not in last_frame())
send("summarize this\\r")
check("resource turn replies", wait_for("Resource received in the TUI"))
send("\\x04")  # Ctrl+D diff
check("diff overlay", wait_for("Diff"))
send("\\x1b")
send("/help\\r")
check("help overlay", wait_for("Shift+Tab"))
send("\\x1b")
winsize(24, 70)
os.kill(proc.pid, signal.SIGWINCH)
drain(0.6)
frame = last_frame()
check("resize drops sidebar", "Sessions" not in frame and "Better OpenCode" in frame)
send("\\x11")  # Ctrl+Q
try:
    code = proc.wait(timeout=10)
except subprocess.TimeoutExpired:
    proc.kill(); code = -1
drain(0.3)
check("clean quit", code == 0)
check("alternate screen left", b"\\x1b[?1049l" in raw or b"\\x1b[?47l" in raw)
attrs = termios.tcgetattr(master)
check("echo restored", bool(attrs[3] & termios.ECHO))
final_frame = "\\n".join(line.rstrip() for line in frame_with("You picked All").split("\\n"))
import json
print(json.dumps({"checks": checks, "permission": perm_frame,
                  "queue": queue_frame, "mention": mention_frame,
                  "attach": attach_frame, "resources": resources_frame,
                  "question": question_frame, "final": final_frame}))
`;
/* Async spawn: the mock provider lives in this process, so a
 * blocking spawnSync would starve it and the turn would hang. */
const driven = await new Promise((resolve) => {
  const child = spawn("python3",
    ["-c", driver, boc, project, configDir, mcpScript, mcpMarker], { env });
  let stdout = "", stderr = "";
  const timer = setTimeout(() => child.kill("SIGKILL"), 90000);
  child.stdout.on("data", (d) => { stdout += d; });
  child.stderr.on("data", (d) => { stderr += d; process.stderr.write(d); });
  child.on("error", (error) => { clearTimeout(timer); resolve({ status: null, error, stdout, stderr }); });
  child.on("close", (status) => { clearTimeout(timer); resolve({ status, stdout, stderr }); });
});
server.close();
if (driven.status !== 0) {
  console.error("PTY driver failed: status=" + driven.status +
    " error=" + (driven.error && driven.error.message) + "\n" +
    driven.stderr + driven.stdout);
  process.exit(1);
}
const result = JSON.parse(driven.stdout.trim().split("\n").at(-1));
for (const [label, ok] of result.checks) expect(ok, "pty: " + label);
expect(requests.length === 8, `mock saw 8 requests (got ${requests.length})`);
expect(JSON.stringify(requests[7]).includes("Parser design notes body"),
  "inserted @docs:memo://parser-notes fetched in the turn");
/* Listing spawned only the enabled server, read nothing;
 * the turn's fetch is the one resources/read. */
const spawnCount = existsSync(mcpMarker)
  ? readFileSync(mcpMarker, "utf8").trim().split("\n").filter(Boolean).length : 0;
expect(spawnCount >= 2, `enabled MCP server spawned for listing + turn (got ${spawnCount})`);
const methodLog = existsSync(mcpMethods) ? readFileSync(mcpMethods, "utf8") : "";
expect(methodLog.includes("resources/list") && methodLog.includes("resources/templates/list"),
  "listing used list calls");
expect((methodLog.match(/resources\/read/g) || []).length === 1,
  "exactly one resources/read (the turn fetch, never the listing)");
/* The CLI verb itself: JSON shape + named-disabled refusal. */
const listed = spawnSync(boc, ["mcp", "resources", "--json", "--timeout", "15"],
  { encoding: "utf8", env, cwd: project });
const listing = JSON.parse(listed.stdout);
expect(listing.action === "resources" &&
       listing.servers.find((s) => s.id === "docs").resources[0].attachable === true &&
       listing.servers.find((s) => s.id === "docs").resources[1].attachable === false &&
       listing.servers.find((s) => s.id === "off").status === "skipped_disabled",
  "boc mcp resources --json shape/attachable/skipped");
const refused = spawnSync(boc, ["mcp", "resources", "off"],
  { encoding: "utf8", env, cwd: project });
expect(refused.status !== 0 && (refused.stderr + refused.stdout).includes("disabled") &&
       (refused.stderr + refused.stdout).includes("nothing was contacted"),
  "named disabled server refuses before contact");
expect(JSON.stringify(requests[6]).includes("Attached context from --file") &&
       JSON.stringify(requests[6]).includes("# Guide"),
  "attached text file reached the model as --file context");
expect(JSON.stringify(requests[6]).includes("image_url"),
  "attached image reached the model as an image part");
expect(JSON.stringify(requests[2]).includes("slow first prompt") &&
       !JSON.stringify(requests[2]).includes("queued follow-up"),
  "queued prompt not sent with the running turn");
expect(JSON.stringify(requests[3]).includes("queued follow-up"),
  "queued prompt sent as the next turn after the clean finish");
expect(JSON.stringify(requests).includes("All"),
  "question answer reached the model");
expect(!JSON.stringify(result).includes("fixture-key-never-shown"),
  "api key never shown");

if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  console.error(result.final);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const frame = (title, text) => {
  const lines = text.split(fixture).join("<fixture>").split("\n");
  while (lines.length && !lines.at(-1).trim()) lines.pop();
  const kept = lines.filter((line, i) =>
    line.trim() || (lines[i - 1] || "").trim() || (lines[i + 1] || "").trim());
  return `<h2>${esc(title)}</h2><pre>${esc(kept.join("\n"))}</pre>`;
};
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:13px/1.45 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
h2{font:600 13px system-ui,sans-serif;color:#9aa7b4;margin:18px 0 6px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 8px}
pre{white-space:pre;overflow:hidden;margin:0;background:#050506;padding:12px 14px;border:1px solid #1c1c1f}
</style><main><h1>Terminal UI (boc tui)</h1>
<p>Real PTY capture against a throwaway fixture with a local mock provider (rounds 372 + 378 + 380 + 391 + 392). A submitted prompt streams through the same boc chat --json turn; the permission overlay gates bash (y allows once); a prompt typed during a slow turn queues (round 378, /queue overlay, captured Build mode survives a Tab to Plan and drains after the clean finish); @ autocomplete lists agents then project files and Enter inserts the picked @path without sending (round 380, Esc closes), Ctrl+F attach picker toggles a text file and an image into the next prompt (round 391, both asserted at the mock provider), Ctrl+R MCP resource picker connects enabled servers only when asked (round 392: no spawn before Ctrl+R, disabled server skipped uncontacted, list calls only, Enter inserts @docs:memo://parser-notes and the turn fetches it), the question overlay collects a typed answer, Ctrl+D shows the read-only diff, resize re-renders, Ctrl+Q restores the terminal. Non-TTY invocation refuses by name (asserted, no escape codes in a pipe).</p>
${frame("Permission overlay", result.permission)}
${frame("Queue overlay (round 378)", result.queue)}
${frame("Mention autocomplete (round 380)", result.mention)}
${frame("Attach picker (round 391)", result.attach)}
${frame("MCP resource picker (round 392)", result.resources)}
${frame("Question overlay", result.question)}
${frame("Final transcript", result.final)}
</main>`;
const page = join(fixture, "tui.html");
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
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }

const out = join(root, "docs", "screenshots", "tui.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,3300",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/tui.png (" + Math.round(size / 1024) + " KiB)");
for (const [label, ok] of result.checks) console.log((ok ? "ok   " : "FAIL ") + label);
console.log(result.final);
