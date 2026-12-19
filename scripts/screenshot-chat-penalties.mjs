#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-penalties.png from REAL
 * `boc` output against a throwaway fixture (XDG_CONFIG_HOME
 * + a local mock OpenAI-compatible endpoint; the developer's
 * real config/keyring are never used).
 * Round 76: `boc chat --frequency-penalty <-2..2>` /
 * `--presence-penalty <-2..2>` send the OpenAI-compatible
 * repetition penalties (frequency: by how often a token
 * already appeared; presence: by whether it appeared at
 * all; positive discourages repetition, negative
 * encourages it) on every provider call of the turn;
 * `frequency_penalty` / `presence_penalty` in config.json
 * (tenth/eleventh settable scalar keys) are standing
 * defaults the desktop shell honours too, flags win field
 * by field. Opt-in only: unset sends no field, because
 * some models reject them; zero is a real value, sent
 * when asked for. Honest limit: how strongly a value
 * changes a given model is the provider/model's business;
 * no repetition outcome is promised or asserted here —
 * only that the fields reach the wire.
 * This script asserts: config set/show round-trip both
 * keys (negative included); the dry-run preview reports
 * values+sources and contacts nothing; a default turn
 * sends both config penalties on the wire and names
 * source "config" in the --json session line; a frequency
 * flag (0) overrides field by field while presence stays
 * from config; after unset, neither field is sent;
 * hand-edited invalid config values fail
 * `boc config validate` and refuse the turn before any
 * request, and flag overrides rescue it; bad flags
 * (out-of-range, nan, duplicate) are refused with zero
 * requests; --frequency-penalty inside a prompt stays
 * prompt text; the API key never appears.
 * Usage: node scripts/screenshot-chat-penalties.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-penalties-shot-"));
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
  // 1. Standing defaults via boc config set; show reports
  //    both, negative presence included.
  await run("set-frequency", ["config", "set", "frequency_penalty", "0.5"]);
  await run("set-presence", ["config", "set", "presence_penalty", "-0.5"]);
  const show = await run("show", ["config", "show"]);
  if (!show.stdout.includes("frequency_penalty: 0.5") ||
      !show.stdout.includes("presence_penalty: -0.5")) {
    throw new Error("config show penalty lines wrong:\n" + show.stdout);
  }

  // 2. Preview reports values + sources, contacts/creates
  //    nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--default", "do the thing"]);
  if (!preview.stdout.includes("frequency_penalty 0.5 (from config)") ||
      !preview.stdout.includes("presence_penalty -0.5 (from config)")) {
    throw new Error("preview penalty line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 3. Default turn: both config penalties on the wire +
  //    session line.
  const fromConfig = await run("from-config",
    ["chat", "--json", "--yes", "--no-mcp", "--default", "hello"]);
  const wire1 = requests[requests.length - 1];
  if (wire1.frequency_penalty !== 0.5 || wire1.presence_penalty !== -0.5) {
    throw new Error("config penalties not on the wire: " + JSON.stringify(wire1));
  }
  const session1 = jsonLines(fromConfig)[0];
  if (session1.data.frequency_penalty !== 0.5 ||
      session1.data.frequency_penalty_source !== "config" ||
      session1.data.presence_penalty !== -0.5 ||
      session1.data.presence_penalty_source !== "config") {
    throw new Error("session line penalties wrong: " + JSON.stringify(session1));
  }

  // 4. A frequency flag overrides field by field (0 is a
  //    real value, sent); presence stays from config.
  const fromFlag = await run("from-flag",
    ["chat", "--json", "--yes", "--no-mcp",
     "--frequency-penalty", "0",
     "--default", "hello again"]);
  const wire2 = requests[requests.length - 1];
  if (wire2.frequency_penalty !== 0 || wire2.presence_penalty !== -0.5) {
    throw new Error("flag penalty not on the wire: " + JSON.stringify(wire2));
  }
  const session2 = jsonLines(fromFlag)[0];
  if (session2.data.frequency_penalty !== 0 ||
      session2.data.frequency_penalty_source !== "flag" ||
      session2.data.presence_penalty !== -0.5 ||
      session2.data.presence_penalty_source !== "config") {
    throw new Error("session line flag penalty wrong: " + JSON.stringify(session2));
  }

  // 5. After unset, neither field is sent (opt-in).
  await run("unset-frequency", ["config", "unset", "frequency_penalty"]);
  await run("unset-presence", ["config", "unset", "presence_penalty"]);
  await run("unset-turn", ["chat", "--yes", "--no-mcp", "--default", "hello once more"]);
  const wire3 = requests[requests.length - 1];
  if ("frequency_penalty" in wire3 || "presence_penalty" in wire3) {
    throw new Error("unset penalties still on the wire: " + JSON.stringify(wire3));
  }
  lines.push("# (wire check: no frequency_penalty/presence_penalty field sent)", "");

  // 6. Hand-edited invalid config values: validate fails,
  //    the turn refuses before any request naming the key,
  //    and flag overrides rescue it.
  writeConfig({ frequency_penalty: 3, presence_penalty: -3 });
  const validate = await run("validate", ["config", "validate"], { expectFail: true });
  if (!validate.stdout.includes("frequency_penalty") ||
      !validate.stdout.includes("presence_penalty")) {
    throw new Error("validate did not flag the values: " + validate.stdout);
  }
  const before = requests.length;
  const refused = await run("bad-config",
    ["chat", "--yes", "--no-mcp", "--default", "hello"], { expectFail: true });
  if (!refused.stderr.includes("config.json frequency_penalty") ||
      !refused.stderr.includes("boc config set frequency_penalty")) {
    throw new Error("bad-config refusal wrong: " + refused.stderr);
  }
  if (requests.length !== before) throw new Error("bad-config turn contacted the model");
  await run("rescued",
    ["chat", "--yes", "--no-mcp",
     "--frequency-penalty", "0.5", "--presence-penalty", "0.5",
     "--default", "hello rescued"]);
  const wire4 = requests[requests.length - 1];
  if (wire4.frequency_penalty !== 0.5 || wire4.presence_penalty !== 0.5) {
    throw new Error("flag overrides did not rescue the turn");
  }
  writeConfig({});

  // 7. Bad flags refused before anything runs.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["out-of-range", ["chat", "--frequency-penalty", "2.5", "--default", "go"],
      "-2 to 2"],
    ["nan", ["chat", "--presence-penalty=nan", "--default", "go"],
      "-2 to 2"],
    ["dup", ["chat", "--presence-penalty", "0.5",
             "--presence-penalty", "0.6", "--default", "go"],
      "--presence-penalty given twice"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");

  // 8. Inside the prompt, --frequency-penalty is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain",
     "--frequency-penalty", "0.5"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const last = requests[requests.length - 1];
  if (!JSON.stringify(last.messages).includes("explain --frequency-penalty 0.5") ||
      "frequency_penalty" in last || "presence_penalty" in last) {
    throw new Error("prompt did not reach the model verbatim: " + JSON.stringify(last));
  }
} finally {
  server.close();
}

lines.push("# asserted: config set/show round-tripped both penalties (negative",
           "# included); preview showed values+sources with 0 requests and no",
           "# sessions.db; config penalties and a flag override (0, field by",
           "# field) each reached the wire and the --json session line with the",
           "# right source; after unset neither field was sent; invalid",
           "# hand-edited config values failed validate, refused the turn before",
           "# any request, and flag overrides rescued it; bad flags refused with",
           "# no requests; --frequency-penalty inside a prompt reached the model",
           "# verbatim; key absent. How strongly a penalty changes a given model",
           "# is the provider/model's business — only the wire fields are claimed.",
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
</style><main><h1>Repetition penalties (boc chat --frequency-penalty / --presence-penalty)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Per-turn repetition penalties (or standing config defaults) sent on every provider call — opt-in only, so unset sends neither field; zero is a real value. How strongly a penalty changes a given model is the provider/model's business; only the wire fields are claimed.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-penalties.html");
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
const out = join(root, "docs", "screenshots", "chat-penalties.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,5100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-penalties.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
