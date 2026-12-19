#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-stop.png
 * from REAL `boc` output against a throwaway fixture
 * (XDG_CONFIG_HOME + a local mock OpenAI-compatible
 * endpoint; the developer's real config/keyring are never
 * used).
 * Round 78: `boc chat --stop <seq>` (repeatable, up to
 * four) names delimiters asking the provider to halt
 * generation when one appears; `stop_sequences` in
 * config.json (thirteenth settable key, a JSON array) is
 * a standing default the desktop shell honours too, and
 * a flag list replaces it whole, never merges. Opt-in
 * only: unset sends no `stop` field, because some
 * endpoints reject it. The sequences ride every provider
 * call of the turn, compaction summaries included.
 * Honest limit: whether generation halts, and whether
 * the sequence is excluded from the reply, is the
 * provider/model's business; only the wire field is
 * asserted here.
 * This script asserts: config set stores the JSON array
 * (repeat is a no-op) and show reports it; the dry-run
 * preview reports values+source and contacts nothing; a
 * default turn sends the config list on the wire and
 * names source "config" in the --json session line; a
 * flag list replaces it whole; a --no-tools turn still
 * carries it; after unset no field is sent; bad flags
 * (duplicate, fifth, flag-as-value) and bad config sets
 * (bare word, empty array) are refused with zero
 * requests; a hand-edited empty config list fails
 * validate and refuses the turn until a flag rescues it;
 * --stop inside a prompt stays prompt text; the API key
 * never appears.
 * Usage: node scripts/screenshot-chat-stop.mjs */
import { execFile, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-stop-shot-"));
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

try {
  // 1. Standing default via boc config set: the JSON
  //    array is stored, a repeat is a no-op, show
  //    reports it.
  await run("set", ["config", "set", "stop_sequences", '["END", "\\n\\n"]']);
  const { readFileSync } = await import("node:fs");
  const stored = JSON.parse(readFileSync(configPath, "utf8"));
  if (JSON.stringify(stored.stop_sequences) !== JSON.stringify(["END", "\n\n"])) {
    throw new Error("config set did not store the array: " + JSON.stringify(stored));
  }
  const repeat = await run("set-again",
    ["config", "set", "stop_sequences", '["END", "\\n\\n"]']);
  if (!repeat.stdout.includes("already that way")) {
    throw new Error("repeat set was not a no-op: " + repeat.stdout);
  }
  const show = await run("show", ["config", "show"]);
  if (!show.stdout.includes('stop_sequences: ["END", "\\n\\n"]')) {
    throw new Error("config show stop line wrong:\n" + show.stdout);
  }

  // 2. Preview reports values + source, contacts/creates
  //    nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--default", "do the thing"]);
  if (!preview.stdout.includes('stop_sequences ["END","\\n\\n"] (from config)')) {
    throw new Error("preview stop line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 3. Default turn: config list on the wire + session
  //    line source config.
  const fromConfig = await run("from-config",
    ["chat", "--json", "--yes", "--no-mcp", "--default", "hello"]);
  const wire1 = requests[requests.length - 1];
  if (JSON.stringify(wire1.stop) !== JSON.stringify(["END", "\n\n"])) {
    throw new Error("config stop not on the wire: " + JSON.stringify(wire1));
  }
  const session1 = jsonLines(fromConfig)[0];
  if (JSON.stringify(session1.data.stop_sequences) !== JSON.stringify(["END", "\n\n"]) ||
      session1.data.stop_sequences_source !== "config") {
    throw new Error("session line stop wrong: " + JSON.stringify(session1));
  }

  // 4. A flag list replaces the config list whole (never
  //    merged); `=` carries a dashes-leading delimiter.
  const fromFlag = await run("from-flag",
    ["chat", "--json", "--yes", "--no-mcp",
     "--stop", "DONE", "--stop=--",
     "--default", "hello again"]);
  const wire2 = requests[requests.length - 1];
  if (JSON.stringify(wire2.stop) !== JSON.stringify(["DONE", "--"])) {
    throw new Error("flag stop not on the wire whole: " + JSON.stringify(wire2));
  }
  const session2 = jsonLines(fromFlag)[0];
  if (JSON.stringify(session2.data.stop_sequences) !== JSON.stringify(["DONE", "--"]) ||
      session2.data.stop_sequences_source !== "flag") {
    throw new Error("session line flag stop wrong: " + JSON.stringify(session2));
  }

  // 5. No tools offered: the stop field still rides (the
  //    compaction-summary shape), unlike parallel calls.
  await run("no-tools",
    ["chat", "--yes", "--no-mcp", "--no-tools",
     "--default", "pure chat"]);
  const wire3 = requests[requests.length - 1];
  if ("tools" in wire3 ||
      JSON.stringify(wire3.stop) !== JSON.stringify(["END", "\n\n"])) {
    throw new Error("no-tools turn stop wrong: " + JSON.stringify(wire3));
  }
  lines.push("# (wire check: no tools offered, stop array still sent)", "");

  // 6. After unset, no field is sent (opt-in).
  await run("unset", ["config", "unset", "stop_sequences"]);
  await run("unset-turn", ["chat", "--yes", "--no-mcp", "--default", "hello once more"]);
  const wire4 = requests[requests.length - 1];
  if ("stop" in wire4) {
    throw new Error("unset stop still on the wire: " + JSON.stringify(wire4));
  }
  lines.push("# (wire check: no stop field sent)", "");

  // 7. Bad flags and bad config sets refused before
  //    anything runs/is written.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["dup", ["chat", "--stop", "END", "--stop", "END", "--default", "go"],
      "given twice"],
    ["fifth", ["chat", "--stop", "a", "--stop", "b", "--stop", "c",
               "--stop", "d", "--stop", "e", "--default", "go"],
      "at most 4"],
    ["flag-value", ["chat", "--stop", "--yes", "--default", "go"],
      "needs a value"],
    ["bare-word", ["config", "set", "stop_sequences", "END"],
      "JSON array of strings"],
    ["empty-array", ["config", "set", "stop_sequences", "[]"],
      "at least one"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");
  if ("stop_sequences" in JSON.parse(readFileSync(configPath, "utf8"))) {
    throw new Error("a refused config set wrote the key");
  }

  // 8. Inside the prompt, --stop is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain",
     "--stop", "END"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const last = requests[requests.length - 1];
  if (!JSON.stringify(last.messages).includes("explain --stop END") ||
      "stop" in last) {
    throw new Error("prompt did not reach the model verbatim: " + JSON.stringify(last));
  }

  // 9. A hand-edited empty config list fails validate and
  //    refuses the turn; a flag list rescues it.
  writeConfig({ stop_sequences: [] });
  const validate = await run("validate-bad", ["config", "validate"],
    { expectFail: true });
  if (!validate.stdout.includes("stop_sequences")) {
    throw new Error("validate did not name stop_sequences: " + validate.stdout);
  }
  const beforeRefused = requests.length;
  const refused = await run("refused-turn",
    ["chat", "--yes", "--no-mcp", "--default", "go"], { expectFail: true });
  if (!refused.stderr.includes("config.json stop_sequences is invalid")) {
    throw new Error("turn refusal wrong: " + refused.stderr);
  }
  if (requests.length !== beforeRefused) {
    throw new Error("refused turn contacted the model");
  }
  await run("rescued-turn",
    ["chat", "--yes", "--no-mcp", "--stop", "END", "--default", "go"]);
  const wire5 = requests[requests.length - 1];
  if (JSON.stringify(wire5.stop) !== JSON.stringify(["END"])) {
    throw new Error("rescue flag stop not on the wire: " + JSON.stringify(wire5));
  }
} finally {
  server.close();
}

lines.push("# asserted: config set stored the JSON array (repeat a no-op) and",
           "# show reported it; preview showed values+source with 0 requests and",
           "# no sessions.db; the config list and a replacing flag list each",
           "# reached the wire and the --json session line with the right",
           "# source; a --no-tools turn still carried it; after unset no field",
           "# was sent; bad flags/config sets refused with no requests and no",
           "# write; --stop inside a prompt reached the model verbatim; a",
           "# hand-edited empty list failed validate, refused the turn, and a",
           "# flag rescued it; key absent. Whether generation halts is the",
           "# provider's business — only the wire field is claimed.",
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
</style><main><h1>Stop sequences (boc chat --stop)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Delimiters asking the provider to halt generation (repeatable --stop, up to four, or a standing stop_sequences JSON-array config default a flag list replaces whole). Opt-in only; rides every provider call. Whether generation halts is the provider/model's business.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-stop.html");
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
const out = join(root, "docs", "screenshots", "chat-stop.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,5400",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-stop.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
