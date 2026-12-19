#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-sampling.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 63: core could always send `temperature` / `max_tokens`,
 * but nothing could set them. Now `boc chat --temperature <0-2>`
 * and `--max-output-tokens <n>` set them per turn, `temperature`
 * / `max_output_tokens` in config.json (via `boc config set`) are
 * standing defaults the desktop shell honours too, and a flag
 * wins over the config value field by field. Opt-in only: unset
 * sends neither field, so provider defaults apply and models
 * that reject a field keep working.
 * This script asserts: config set/show round-trips both keys;
 * the dry-run preview reports values+sources and contacts
 * nothing; a default turn sends the config values on the wire
 * and names source "config" in the --json session line; flags
 * override both on the wire and in the session line; after
 * unset, neither field is on the wire; a hand-edited invalid
 * config value refuses the turn before any request, and a flag
 * override rescues it; bad flags (out of range, nan, duplicate)
 * are refused with zero requests; the flags inside a prompt
 * stay prompt text; the API key never appears.
 * Usage: node scripts/screenshot-chat-sampling.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-sampling-shot-"));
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
  // 1. Standing defaults via boc config set; show reports them.
  await run("set-temperature", ["config", "set", "temperature", "0.2"]);
  await run("set-cap", ["config", "set", "max_output_tokens", "4096"]);
  const show = await run("show", ["config", "show"]);
  if (!show.stdout.includes("temperature: 0.2") ||
      !show.stdout.includes("max_output_tokens: 4096")) {
    throw new Error("config show sampling lines wrong:\n" + show.stdout);
  }

  // 2. Preview reports values + sources, contacts/creates nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--default", "do the thing"]);
  if (!preview.stdout.includes(
        "sampling: temperature 0.2 (from config), max output tokens 4096 (from config)")) {
    throw new Error("preview sampling line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 3. Default turn: config values on the wire + in session line.
  const fromConfig = await run("from-config",
    ["chat", "--json", "--yes", "--no-mcp", "--default", "hello"]);
  const wire1 = requests[requests.length - 1];
  if (wire1.temperature !== 0.2 || wire1.max_tokens !== 4096) {
    throw new Error("config sampling not on the wire: " + JSON.stringify(wire1));
  }
  const session1 = jsonLines(fromConfig)[0];
  if (session1.data.temperature !== 0.2 ||
      session1.data.temperature_source !== "config" ||
      session1.data.max_output_tokens !== 4096 ||
      session1.data.max_output_tokens_source !== "config") {
    throw new Error("session line sampling wrong: " + JSON.stringify(session1));
  }

  // 4. Flags override both, on the wire and in the session line.
  const fromFlag = await run("from-flag",
    ["chat", "--json", "--yes", "--no-mcp",
     "--temperature", "0", "--max-output-tokens", "128",
     "--default", "hello again"]);
  const wire2 = requests[requests.length - 1];
  if (wire2.temperature !== 0 || wire2.max_tokens !== 128) {
    throw new Error("flag sampling not on the wire: " + JSON.stringify(wire2));
  }
  const session2 = jsonLines(fromFlag)[0];
  if (session2.data.temperature !== 0 ||
      session2.data.temperature_source !== "flag" ||
      session2.data.max_output_tokens !== 128 ||
      session2.data.max_output_tokens_source !== "flag") {
    throw new Error("session line flag sampling wrong: " + JSON.stringify(session2));
  }

  // 5. After unset, neither field is sent (provider defaults).
  await run("unset-temperature", ["config", "unset", "temperature"]);
  await run("unset-cap", ["config", "unset", "max_output_tokens"]);
  await run("unset-turn", ["chat", "--yes", "--no-mcp", "--default", "hello once more"]);
  const wire3 = requests[requests.length - 1];
  if ("temperature" in wire3 || "max_tokens" in wire3) {
    throw new Error("unset sampling still on the wire: " + JSON.stringify(wire3));
  }
  lines.push("# (wire check: no temperature / max_tokens fields sent)", "");

  // 6. Hand-edited invalid config value: refused before any
  //    request, naming the key; a flag override rescues it.
  writeConfig({ temperature: 5 });
  const before = requests.length;
  const refused = await run("bad-config",
    ["chat", "--yes", "--no-mcp", "--default", "hello"], { expectFail: true });
  if (!refused.stderr.includes("config.json temperature") ||
      !refused.stderr.includes("boc config set temperature")) {
    throw new Error("bad-config refusal wrong: " + refused.stderr);
  }
  if (requests.length !== before) throw new Error("bad-config turn contacted the model");
  await run("rescued",
    ["chat", "--yes", "--no-mcp", "--temperature", "0.2", "--default", "hello rescued"]);
  if (requests[requests.length - 1].temperature !== 0.2) {
    throw new Error("flag override did not rescue the turn");
  }
  writeConfig({});

  // 7. Bad flags refused before anything runs.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["too-hot", ["chat", "--temperature", "2.5", "--default", "go"], "0 to 2"],
    ["nan", ["chat", "--temperature", "nan", "--default", "go"], "0 to 2"],
    ["dup", ["chat", "--temperature", "0.2", "--temperature", "0.3", "--default", "go"],
      "--temperature given twice"],
    ["zero-cap", ["chat", "--max-output-tokens", "0", "--default", "go"], "1 to 1000000"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");

  // 8. Inside the prompt, both flags are words.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain", "--temperature", "0.2"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  const last = requests[requests.length - 1];
  if (!JSON.stringify(last.messages).includes("explain --temperature 0.2") ||
      "temperature" in last) {
    throw new Error("prompt did not reach the model verbatim: " + JSON.stringify(last));
  }
} finally {
  server.close();
}

lines.push("# asserted: config set/show round-tripped both keys; preview showed",
           "# values+sources with 0 requests and no sessions.db; config values and",
           "# flag overrides each reached the wire and the --json session line with",
           "# the right source; after unset neither field was sent; an invalid",
           "# hand-edited config value refused before any request and a flag",
           "# override rescued it; bad flags refused with no requests; flags inside",
           "# a prompt reached the model verbatim; key absent", "");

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
</style><main><h1>Sampling controls (boc chat --temperature / --max-output-tokens)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Temperature and a per-call output cap, per turn by flag or as standing config defaults — opt-in only, so unset sends neither field and provider defaults apply.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-sampling.html");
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
const out = join(root, "docs", "screenshots", "chat-sampling.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4400",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-sampling.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
