#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-response-format.png
 * from REAL `boc` output against a throwaway fixture
 * (XDG_CONFIG_HOME + a local mock OpenAI-compatible
 * endpoint; the developer's real config/keyring are never
 * used).
 * Round 79: `boc chat --response-format <text|json>`
 * asks for a reply shape a script can parse, sent as
 * the OpenAI-compatible `response_format` object
 * ({"type":"text"} / {"type":"json_object"}; no
 * json_schema form); `response_format` in config.json
 * (fourteenth settable key; text stored, distinct from
 * absent) is a standing default the desktop shell
 * honours too, and a flag wins (text overrides a config
 * json for one turn). Opt-in only: unset sends no
 * field, because some endpoints reject it. The field
 * rides agent steps and subagent children, never
 * compaction summaries (prose — asserted in core/E2E
 * tests, not reachable from this fixture).
 * Honest limit: whether the reply actually parses as
 * JSON is the provider/model's business — this mock
 * replies in plain text whatever is asked, and only
 * the wire field is asserted here.
 * This script asserts: config set stores json (repeat
 * is a no-op) and show reports it; the dry-run preview
 * reports value+source and contacts nothing; a default
 * turn sends json_object on the wire and names source
 * "config" in the --json session line; a text flag
 * overrides it whole; a --no-tools turn still carries
 * it; after unset no field is sent; bad flags
 * (duplicate, JSON, json_object, flag-as-value) and
 * bad config sets (JSON, yaml) are refused with zero
 * requests and no write; a hand-edited bad config
 * value fails validate and refuses the turn until a
 * flag rescues it; --response-format inside a prompt
 * stays prompt text; the API key never appears.
 * Usage: node scripts/screenshot-chat-response-format.mjs */
import { execFile, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-response-format-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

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
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: "Plain reply from the mock." }, null) +
      chunk({}, "stop") + "data: [DONE]\n\n");
  });
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

const configPath = join(configDir, "config.json");
const writeConfig = (extra) => writeFileSync(configPath, JSON.stringify({
  default_model: "acme/acme-1",
  providers: [{
    id: "acme", name: "Acme (fixture)",
    base_url: `http://127.0.0.1:${port}/v1`,
    api_key_env: "ACME_API_KEY", models: ["acme-1"],
  }],
  ...extra,
}, null, 2) + "\n");
writeConfig({});

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-key-never-shown",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, { expectFail = false, show = true } = {}) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 30000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
    if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
    lines.push(`[exit ${r.status}]`, "");
  }
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  return r;
};
const jsonLines = (r) => r.stdout.trim().split("\n").filter(Boolean).map((l) => JSON.parse(l));
const wireFormat = () => requests[requests.length - 1].response_format;

try {
  // 1. Standing default via boc config set: json is
  //    stored, a repeat is a no-op, show reports it.
  await run("set", ["config", "set", "response_format", "json"]);
  const stored = JSON.parse(readFileSync(configPath, "utf8"));
  if (stored.response_format !== "json") {
    throw new Error("config set did not store json: " + JSON.stringify(stored));
  }
  const repeat = await run("set-again",
    ["config", "set", "response_format", "json"]);
  if (!repeat.stdout.includes("already that way")) {
    throw new Error("repeat set was not a no-op: " + repeat.stdout);
  }
  const show = await run("show", ["config", "show"]);
  if (!show.stdout.includes("response_format: json")) {
    throw new Error("config show response_format line wrong:\n" + show.stdout);
  }

  // 2. Preview reports value + source, contacts/creates
  //    nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--default", "do the thing"]);
  if (!preview.stdout.includes('response_format "json" (from config)')) {
    throw new Error("preview response_format line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 3. Default turn: json_object on the wire + session
  //    line source config. (The mock still replies in
  //    plain text — only the wire field is claimed.)
  const fromConfig = await run("from-config",
    ["chat", "--json", "--yes", "--no-mcp", "--default", "hello"]);
  if (JSON.stringify(wireFormat()) !== JSON.stringify({ type: "json_object" })) {
    throw new Error("config response_format not on the wire: " +
      JSON.stringify(requests[requests.length - 1]));
  }
  const session1 = jsonLines(fromConfig)[0];
  if (session1.data.response_format !== "json" ||
      session1.data.response_format_source !== "config") {
    throw new Error("session line response_format wrong: " + JSON.stringify(session1));
  }

  // 4. A text flag overrides the config json for one
  //    turn (text is a real value, not unset).
  const fromFlag = await run("from-flag",
    ["chat", "--json", "--yes", "--no-mcp",
     "--response-format", "text",
     "--default", "hello again"]);
  if (JSON.stringify(wireFormat()) !== JSON.stringify({ type: "text" })) {
    throw new Error("flag response_format not on the wire: " +
      JSON.stringify(requests[requests.length - 1]));
  }
  const session2 = jsonLines(fromFlag)[0];
  if (session2.data.response_format !== "text" ||
      session2.data.response_format_source !== "flag") {
    throw new Error("session line flag response_format wrong: " + JSON.stringify(session2));
  }

  // 5. No tools offered: the field still rides (a pure
  //    scripted turn is the main use); only compaction
  //    summaries strip it, in core.
  await run("no-tools",
    ["chat", "--yes", "--no-mcp", "--no-tools",
     "--default", "pure chat"]);
  const wire3 = requests[requests.length - 1];
  if ("tools" in wire3 ||
      JSON.stringify(wire3.response_format) !== JSON.stringify({ type: "json_object" })) {
    throw new Error("no-tools turn response_format wrong: " + JSON.stringify(wire3));
  }
  lines.push("# (wire check: no tools offered, response_format still sent)", "");

  // 6. After unset, no field is sent (opt-in).
  await run("unset", ["config", "unset", "response_format"]);
  await run("unset-turn", ["chat", "--yes", "--no-mcp", "--default", "hello once more"]);
  if ("response_format" in requests[requests.length - 1]) {
    throw new Error("unset response_format still on the wire: " +
      JSON.stringify(requests[requests.length - 1]));
  }
  lines.push("# (wire check: no response_format field sent)", "");

  // 7. Bad flags and bad config sets refused before
  //    anything runs/is written.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["dup", ["chat", "--response-format", "json",
             "--response-format", "text", "--default", "go"],
      "given twice"],
    ["capitalised", ["chat", "--response-format", "JSON", "--default", "go"],
      "text|json"],
    ["wire-spelling", ["chat", "--response-format=json_object", "--default", "go"],
      "text|json"],
    ["flag-value", ["chat", "--response-format", "--yes", "--default", "go"],
      "needs a value"],
    ["config-capitalised", ["config", "set", "response_format", "JSON"],
      "text, json"],
    ["config-yaml", ["config", "set", "response_format", "yaml"],
      "text, json"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");
  if ("response_format" in JSON.parse(readFileSync(configPath, "utf8"))) {
    throw new Error("a refused config set wrote the key");
  }

  // 8. Inside the prompt, --response-format is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain",
     "--response-format", "json"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const last = requests[requests.length - 1];
  if (!JSON.stringify(last.messages).includes("explain --response-format json") ||
      "response_format" in last) {
    throw new Error("prompt did not reach the model verbatim: " + JSON.stringify(last));
  }

  // 9. A hand-edited bad config value fails validate
  //    and refuses the turn; a flag rescues it.
  writeConfig({ response_format: "yaml" });
  const validate = await run("validate-bad", ["config", "validate"],
    { expectFail: true });
  if (!validate.stdout.includes("response_format")) {
    throw new Error("validate did not name response_format: " + validate.stdout);
  }
  const beforeRefused = requests.length;
  const refused = await run("refused-turn",
    ["chat", "--yes", "--no-mcp", "--default", "go"], { expectFail: true });
  if (!refused.stderr.includes("config.json response_format is invalid")) {
    throw new Error("turn refusal wrong: " + refused.stderr);
  }
  if (requests.length !== beforeRefused) {
    throw new Error("refused turn contacted the model");
  }
  await run("rescued-turn",
    ["chat", "--yes", "--no-mcp", "--response-format", "text", "--default", "go"]);
  if (JSON.stringify(wireFormat()) !== JSON.stringify({ type: "text" })) {
    throw new Error("rescue flag response_format not on the wire: " +
      JSON.stringify(requests[requests.length - 1]));
  }
} finally {
  server.close();
}

lines.push("# asserted: config set stored json (repeat a no-op) and show",
           "# reported it; preview showed value+source with 0 requests and",
           "# no sessions.db; config json_object and a text flag override",
           "# each reached the wire and the --json session line with the",
           "# right source; a --no-tools turn still carried it; after unset",
           "# no field was sent; bad flags/config sets refused with no",
           "# requests and no write; --response-format inside a prompt",
           "# reached the model verbatim; a hand-edited bad value failed",
           "# validate, refused the turn, and a flag rescued it; key absent.",
           "# The mock replies in plain text regardless — whether a real",
           "# reply parses as JSON is the provider's business; only the",
           "# wire field is claimed.",
           "");

const shown = lines.join("\n")
  .replaceAll(`127.0.0.1:${port}`, "127.0.0.1:<port>")
  .replaceAll(fixture, "<fixture>")
  .replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "<session-id>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Response format (boc chat --response-format)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Reply shape a script can parse: --response-format text|json (or a standing response_format config default a flag overrides), sent as response_format {"type":"text"|"json_object"}. Opt-in only; rides agent steps/subagents, never compaction summaries. Whether the reply parses is the provider/model's business — the mock replies in plain text regardless.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-response-format.html");
writeFileSync(page, html);
const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base).filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells, "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "chat-response-format.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,5900",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-response-format.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
