#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-tool-choice.png
 * from REAL `boc` output against a throwaway fixture
 * (XDG_CONFIG_HOME + a local mock OpenAI-compatible
 * endpoint; the developer's real config/keyring are never
 * used).
 * Round 80: `boc chat --tool-choice
 * <auto|none|required>` asks whether the model may,
 * must not, or must call a tool, sent as the
 * OpenAI-compatible `tool_choice` string beside `tools`
 * (until now hardcoded "auto"; no specific-function
 * form); `tool_choice` in config.json (fifteenth
 * settable key; auto stored, distinct from absent) is
 * a standing default the desktop shell honours too,
 * and a flag wins (auto overrides a config required).
 * Unset keeps the pre-round-80 "auto" beside offered
 * tools; no tools, no field. A non-auto choice
 * contradicts --no-tools, where it could never be sent.
 * Honest limit: a request, not local enforcement —
 * this mock ignores the field and replies in plain
 * text whatever is asked, and only the wire field is
 * asserted here.
 * This script asserts: config set stores required
 * (repeat is a no-op) and show reports it; the dry-run
 * preview reports value+source and contacts nothing;
 * a default turn sends "required" beside tools and
 * names source "config" in the --json session line;
 * an auto flag overrides it whole; a none flag sends
 * "none"; config required + --no-tools is refused with
 * zero requests and --tool-choice auto rescues the
 * pure-chat turn (no tools, no tool_choice on the
 * wire); after unset the legacy "auto" is sent; bad
 * flags (duplicate, Required, any, flag-as-value,
 * required+--no-tools) and bad config sets are refused
 * with zero requests and no write; a hand-edited bad
 * config value fails validate and refuses the turn
 * until a flag rescues it; --tool-choice inside a
 * prompt stays prompt text; the API key never appears.
 * Usage: node scripts/screenshot-chat-tool-choice.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-tool-choice-shot-"));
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
const wireChoice = () => requests[requests.length - 1].tool_choice;

try {
  // 1. Standing default via boc config set: required is
  //    stored, a repeat is a no-op, show reports it.
  await run("set", ["config", "set", "tool_choice", "required"]);
  const stored = JSON.parse(readFileSync(configPath, "utf8"));
  if (stored.tool_choice !== "required") {
    throw new Error("config set did not store required: " + JSON.stringify(stored));
  }
  const repeat = await run("set-again",
    ["config", "set", "tool_choice", "required"]);
  if (!repeat.stdout.includes("already that way")) {
    throw new Error("repeat set was not a no-op: " + repeat.stdout);
  }
  const show = await run("show", ["config", "show"]);
  if (!show.stdout.includes("tool_choice: required")) {
    throw new Error("config show tool_choice line wrong:\n" + show.stdout);
  }

  // 2. Preview reports value + source, contacts/creates
  //    nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--default", "do the thing"]);
  if (!preview.stdout.includes('tool_choice "required" (from config)')) {
    throw new Error("preview tool_choice line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 3. Default turn: "required" beside the offered tools
  //    on the wire + session line source config. (The
  //    mock ignores it and replies in plain text — only
  //    the wire field is claimed.)
  const fromConfig = await run("from-config",
    ["chat", "--json", "--yes", "--no-mcp", "--default", "hello"]);
  const wire1 = requests[requests.length - 1];
  if (wire1.tool_choice !== "required" || !Array.isArray(wire1.tools)) {
    throw new Error("config tool_choice not on the wire: " + JSON.stringify(wire1));
  }
  const session1 = jsonLines(fromConfig)[0];
  if (session1.data.tool_choice !== "required" ||
      session1.data.tool_choice_source !== "config") {
    throw new Error("session line tool_choice wrong: " + JSON.stringify(session1));
  }

  // 4. An auto flag overrides the config required for
  //    one turn (auto is a real value, not unset).
  const fromFlag = await run("from-flag",
    ["chat", "--json", "--yes", "--no-mcp",
     "--tool-choice", "auto",
     "--default", "hello again"]);
  if (wireChoice() !== "auto") {
    throw new Error("flag tool_choice not on the wire: " +
      JSON.stringify(requests[requests.length - 1]));
  }
  const session2 = jsonLines(fromFlag)[0];
  if (session2.data.tool_choice !== "auto" ||
      session2.data.tool_choice_source !== "flag") {
    throw new Error("session line flag tool_choice wrong: " + JSON.stringify(session2));
  }

  // 5. A none flag sends "none" beside the definitions
  //    (a request only — --no-tools is the absent form).
  await run("none-flag",
    ["chat", "--yes", "--no-mcp", "--tool-choice", "none",
     "--default", "just talk"]);
  const wire3 = requests[requests.length - 1];
  if (wire3.tool_choice !== "none" || !Array.isArray(wire3.tools)) {
    throw new Error("none tool_choice wrong: " + JSON.stringify(wire3));
  }
  lines.push("# (wire check: tools offered, tool_choice none)", "");

  // 6. Config required + --no-tools could never be sent:
  //    refused with zero requests; --tool-choice auto
  //    rescues the pure-chat turn (no tools, no field).
  const beforeContradiction = requests.length;
  const contradiction = await run("config-no-tools",
    ["chat", "--yes", "--no-mcp", "--no-tools", "--default", "pure chat"],
    { expectFail: true });
  if (!contradiction.stderr.includes("contradicts --no-tools") ||
      !contradiction.stderr.includes("--tool-choice auto")) {
    throw new Error("config contradiction refusal wrong: " + contradiction.stderr);
  }
  if (requests.length !== beforeContradiction) {
    throw new Error("contradiction refusal contacted the model");
  }
  await run("rescued-no-tools",
    ["chat", "--yes", "--no-mcp", "--no-tools",
     "--tool-choice", "auto", "--default", "pure chat"]);
  const wire4 = requests[requests.length - 1];
  if ("tools" in wire4 || "tool_choice" in wire4) {
    throw new Error("pure-chat wire wrong: " + JSON.stringify(wire4));
  }
  lines.push("# (wire check: no tools offered, no tool_choice field)", "");

  // 7. After unset, the legacy "auto" is sent beside
  //    offered tools (unset is not an absent field).
  await run("unset", ["config", "unset", "tool_choice"]);
  await run("unset-turn", ["chat", "--yes", "--no-mcp", "--default", "hello once more"]);
  if (wireChoice() !== "auto") {
    throw new Error("unset tool_choice not the legacy auto: " +
      JSON.stringify(requests[requests.length - 1]));
  }
  lines.push("# (wire check: unset sends the pre-round-80 tool_choice auto)", "");

  // 8. Bad flags and bad config sets refused before
  //    anything runs/is written.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["dup", ["chat", "--tool-choice", "none",
             "--tool-choice", "auto", "--default", "go"],
      "given twice"],
    ["capitalised", ["chat", "--tool-choice", "Required", "--default", "go"],
      "auto|none|required"],
    ["invented", ["chat", "--tool-choice=any", "--default", "go"],
      "auto|none|required"],
    ["flag-value", ["chat", "--tool-choice", "--yes", "--default", "go"],
      "needs a value"],
    ["required-no-tools", ["chat", "--tool-choice", "required",
             "--no-tools", "--default", "go"],
      "contradicts --no-tools"],
    ["config-capitalised", ["config", "set", "tool_choice", "Required"],
      "auto, none, required"],
    ["config-any", ["config", "set", "tool_choice", "any"],
      "auto, none, required"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");
  if ("tool_choice" in JSON.parse(readFileSync(configPath, "utf8"))) {
    throw new Error("a refused config set wrote the key");
  }

  // 9. Inside the prompt, --tool-choice is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain",
     "--tool-choice", "required"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const last = requests[requests.length - 1];
  if (!JSON.stringify(last.messages).includes("explain --tool-choice required") ||
      last.tool_choice !== "auto") {
    throw new Error("prompt did not reach the model verbatim: " + JSON.stringify(last));
  }

  // 10. A hand-edited bad config value fails validate
  //     and refuses the turn; a flag rescues it.
  writeConfig({ tool_choice: "any" });
  const validate = await run("validate-bad", ["config", "validate"],
    { expectFail: true });
  if (!validate.stdout.includes("tool_choice")) {
    throw new Error("validate did not name tool_choice: " + validate.stdout);
  }
  const beforeRefused = requests.length;
  const refused = await run("refused-turn",
    ["chat", "--yes", "--no-mcp", "--default", "go"], { expectFail: true });
  if (!refused.stderr.includes("config.json tool_choice is invalid")) {
    throw new Error("turn refusal wrong: " + refused.stderr);
  }
  if (requests.length !== beforeRefused) {
    throw new Error("refused turn contacted the model");
  }
  await run("rescued-turn",
    ["chat", "--yes", "--no-mcp", "--tool-choice", "auto", "--default", "go"]);
  if (wireChoice() !== "auto") {
    throw new Error("rescue flag tool_choice not on the wire: " +
      JSON.stringify(requests[requests.length - 1]));
  }
} finally {
  server.close();
}


lines.push("# asserted: config set stored required (repeat a no-op) and show",
           "# reported it; preview showed value+source with 0 requests and",
           "# no sessions.db; config required and an auto flag override",
           "# each reached the wire beside tools and the --json session",
           "# line with the right source; a none flag sent none; config",
           "# required + --no-tools refused with zero requests and an",
           "# auto flag rescued pure chat (no tools, no field); after",
           "# unset the legacy auto was sent; bad flags/config sets",
           "# refused with no requests and no write; --tool-choice",
           "# inside a prompt reached the model verbatim; a hand-edited",
           "# bad value failed validate, refused the turn, and a flag",
           "# rescued it; key absent. The mock ignores the field and",
           "# replies in plain text regardless — only the wire field",
           "# is claimed; whether a real model obeys is its business.",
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
</style><main><h1>Tool choice (boc chat --tool-choice)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Whether the model may, must not, or must call a tool: --tool-choice auto|none|required (or a standing tool_choice config default a flag overrides), sent as tool_choice beside the offered tools. Unset keeps the previous auto; no tools, no field; a non-auto choice contradicts --no-tools. A request, not enforcement — the mock ignores it and replies in plain text regardless.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-tool-choice.html");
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
const out = join(root, "docs", "screenshots", "chat-tool-choice.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,6600",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-tool-choice.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
