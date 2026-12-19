#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-min-p.png
 * from REAL `boc` output against a throwaway fixture
 * (XDG_CONFIG_HOME + a local mock OpenAI-compatible
 * endpoint; the developer's real config/keyring are never
 * used).
 * Round 82: `boc chat --min-p <above 0 to 1>` drops
 * tokens below that fraction of the best token's
 * probability, then samples, sent as `min_p` on every
 * provider call. It is not in the OpenAI spec —
 * OpenRouter/vLLM/llama.cpp-style endpoints accept it, a
 * strict endpoint may reject it — so it is opt-in only:
 * unset sends no field, and zero is refused (it would
 * disable the floor, which unset already spells).
 * `min_p` in config.json (seventeenth settable key) is a
 * standing default the desktop shell honours too, and a
 * flag wins field by field.
 * Honest limit: this mock ignores the field and replies
 * the same whatever floor is asked for, and only the
 * wire field is asserted here; how a floor interacts
 * with temperature/top-p/top-k on a real model is its
 * business.
 * This script asserts: config set stores 0.1 (repeat is
 * a no-op) and show reports it; the dry-run preview
 * reports value+source and contacts/creates nothing; a
 * default turn sends min_p 0.1 and names source
 * "config" in the --json session line; a --min-p 0.05
 * flag overrides it; a pure-chat --no-tools turn still
 * sends min_p (sampling rides every call); after unset
 * no min_p field is sent; bad flags (duplicate, 0, 1.5,
 * -0.1, nan, floor, flag-as-value) and bad config sets
 * are refused with zero requests and no write; --min-p
 * inside a prompt stays prompt text; a hand-edited bad
 * config value fails validate and refuses the turn
 * until a flag rescues it; the API key never appears.
 * Usage: node scripts/screenshot-chat-min-p.mjs */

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
const fixture = mkdtempSync(join(tmpdir(), "boc-min-p-shot-"));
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
const wire = () => requests[requests.length - 1];

try {
  // 1. Standing default via boc config set: 0.1 is
  //    stored, a repeat is a no-op, show reports it.
  await run("set", ["config", "set", "min_p", "0.1"]);
  const stored = JSON.parse(readFileSync(configPath, "utf8"));
  if (stored.min_p !== 0.1) {
    throw new Error("config set did not store 0.1: " + JSON.stringify(stored));
  }
  const repeat = await run("set-again", ["config", "set", "min_p", "0.1"]);
  if (!repeat.stdout.includes("already that way")) {
    throw new Error("repeat set was not a no-op: " + repeat.stdout);
  }
  const show = await run("show", ["config", "show"]);
  if (!show.stdout.includes("min_p: 0.1")) {
    throw new Error("config show min_p line wrong:\n" + show.stdout);
  }

  // 2. Preview reports value + source, contacts/creates
  //    nothing.
  const preview = await run("preview",
    ["chat", "--dry-run", "--default", "do the thing"]);
  if (!preview.stdout.includes("min_p 0.1 (from config)")) {
    throw new Error("preview min_p line wrong:\n" + preview.stdout);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 3. Default turn: min_p 0.1 on the wire + session line
  //    source config. (The mock ignores it — only the
  //    wire field is claimed.)
  const fromConfig = await run("from-config",
    ["chat", "--json", "--yes", "--no-mcp", "--default", "hello"]);
  if (wire().min_p !== 0.1) {
    throw new Error("config min_p not on the wire: " + JSON.stringify(wire()));
  }
  const session1 = jsonLines(fromConfig)[0];
  if (session1.data.min_p !== 0.1 || session1.data.min_p_source !== "config") {
    throw new Error("session line min_p wrong: " + JSON.stringify(session1));
  }

  // 4. A flag overrides the config pool for one turn.
  const fromFlag = await run("from-flag",
    ["chat", "--json", "--yes", "--no-mcp", "--min-p", "0.05",
     "--default", "hello again"]);
  if (wire().min_p !== 0.05) {
    throw new Error("flag min_p not on the wire: " + JSON.stringify(wire()));
  }
  const session2 = jsonLines(fromFlag)[0];
  if (session2.data.min_p !== 0.05 || session2.data.min_p_source !== "flag") {
    throw new Error("session line flag min_p wrong: " + JSON.stringify(session2));
  }

  // 5. Pure chat still sends it: sampling rides every
  //    provider call, tools or not.
  await run("no-tools",
    ["chat", "--yes", "--no-mcp", "--no-tools", "--min-p", "0.2",
     "--default", "just talk"]);
  if (wire().min_p !== 0.2 || "tools" in wire()) {
    throw new Error("pure-chat wire wrong: " + JSON.stringify(wire()));
  }
  lines.push("# (wire check: no tools offered, min_p 0.2 still sent)", "");

  // 6. After unset, no min_p field is sent at all.
  await run("unset", ["config", "unset", "min_p"]);
  await run("unset-turn", ["chat", "--yes", "--no-mcp", "--default", "hello once more"]);
  if ("min_p" in wire()) {
    throw new Error("unset still sent min_p: " + JSON.stringify(wire()));
  }
  lines.push("# (wire check: unset sends no min_p field)", "");

  // 7. Bad flags and bad config sets refused before
  //    anything runs/is written.
  const beforeBad = requests.length;
  for (const [label, args, want] of [
    ["dup", ["chat", "--min-p", "0.1", "--min-p", "0.2", "--default", "go"],
      "given twice"],
    ["zero", ["chat", "--min-p", "0", "--default", "go"], "above 0"],
    ["over-one", ["chat", "--min-p=1.5", "--default", "go"], "above 0"],
    ["negative", ["chat", "--min-p=-0.1", "--default", "go"], "above 0"],
    ["nan", ["chat", "--min-p", "nan", "--default", "go"], "above 0"],
    ["word", ["chat", "--min-p", "floor", "--default", "go"], "above 0"],
    ["flag-value", ["chat", "--min-p", "--yes", "--default", "go"],
      "needs a value"],
    ["config-zero", ["config", "set", "min_p", "0"], "above 0"],
    ["config-over", ["config", "set", "min_p", "1.5"], "above 0"],
    ["config-word", ["config", "set", "min_p", "floor"], "above 0"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");
  if ("min_p" in JSON.parse(readFileSync(configPath, "utf8"))) {
    throw new Error("a refused config set wrote the key");
  }

  // 8. Inside the prompt, --min-p is a word.
  const literal = await run("literal",
    ["chat", "--yes", "--no-mcp", "--default", "explain",
     "--min-p", "0.1"]);
  if (!literal.stdout.includes("Plain reply")) {
    throw new Error("literal turn wrong: " + literal.stdout);
  }
  if (!JSON.stringify(wire().messages).includes("explain --min-p 0.1") ||
      "min_p" in wire()) {
    throw new Error("prompt did not reach the model verbatim: " + JSON.stringify(wire()));
  }

  // 9. A hand-edited bad config value fails validate
  //    and refuses the turn; a flag rescues it.
  writeConfig({ min_p: 0 });
  const validate = await run("validate-bad", ["config", "validate"],
    { expectFail: true });
  if (!validate.stdout.includes("min_p")) {
    throw new Error("validate did not name min_p: " + validate.stdout);
  }
  const beforeRefused = requests.length;
  const refused = await run("refused-turn",
    ["chat", "--yes", "--no-mcp", "--default", "go"], { expectFail: true });
  if (!refused.stderr.includes("config.json min_p is invalid")) {
    throw new Error("turn refusal wrong: " + refused.stderr);
  }
  if (requests.length !== beforeRefused) {
    throw new Error("refused turn contacted the model");
  }
  await run("rescued-turn",
    ["chat", "--yes", "--no-mcp", "--min-p", "0.05", "--default", "go"]);
  if (wire().min_p !== 0.05) {
    throw new Error("rescue flag min_p not on the wire: " + JSON.stringify(wire()));
  }
} finally {
  server.close();
}

lines.push("# asserted: config set stored 0.1 (repeat a no-op) and show",
           "# reported it; preview showed value+source with 0 requests and",
           "# no sessions.db; config 0.1 and a flag 0.05 override each",
           "# reached the wire and the --json session line with the",
           "# right source; pure chat still sent min_p 0.2; after unset",
           "# no min_p field was sent; bad flags/config sets refused",
           "# with no requests and no write; --min-p inside a prompt",
           "# reached the model verbatim; a hand-edited bad value",
           "# failed validate, refused the turn, and a flag rescued",
           "# it; key absent. The mock ignores the field and replies",
           "# the same regardless — only the wire field is claimed;",
           "# how a real model uses the floor is its business.",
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
</style><main><h1>Min-p (boc chat --min-p)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Relative-probability floor: --min-p above 0 to 1 (or a standing min_p config default a flag overrides), sent as min_p on every call. Not in the OpenAI spec, so opt-in only — unset sends no field, zero is refused. The mock ignores it and replies the same regardless.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-min-p.html");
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
const out = join(root, "docs", "screenshots", "chat-min-p.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,7200",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-min-p.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
