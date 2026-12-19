#!/usr/bin/env node
/* Regenerate docs/screenshots/experiential-labs.png
 * from REAL `boc` output against a throwaway fixture
 * (XDG_CONFIG_HOME + a local mock OpenAI-compatible
 * endpoint; the developer's real config/keyring are
 * never used, and no real Experiential Labs endpoint
 * or key is contacted — the fixture config points the
 * preset at the mock, exactly as a config override
 * would).
 * Round 83: Experiential Labs free preset —
 * deepseek-v4.1-flash-1214-uncensored:free ("Experiential
 * Labs DeepSeek V4.1 Flash 1214 Abliterated", context
 * 655360, max output 128000), user's own key via
 * EXPERIENTIAL_LABS_API_KEY / Settings keyring / config
 * literal, never bundled. It is a free promo currently
 * extended to Friday 2026-12-18 unless Experiential
 * extends it again: nothing here promises it stays
 * free or that any account gets a particular limit,
 * and busy-provider refusals/429s can occur.
 * Reasoning variants are low/high/max ONLY: minimal/
 * medium (flag or standing config) are refused by name
 * before anything runs, and parallel_tool_calls is
 * never sent to this preset — stripped with a warning
 * whatever flag/config set it.
 * Honest limit: this mock ignores reasoning_effort and
 * replies the same whatever level is asked for; only
 * the wire fields are asserted here.
 * This script asserts: boc models lists the preset with
 * name/limits/free/env (human + JSON, key presence
 * only); a dry-run preview with --parallel-tool-calls
 * false --reasoning-effort max reports parallel unset +
 * reasoning max, warns about the strip, and contacts/
 * creates nothing; a real turn sends model +
 * reasoning_effort max, no parallel_tool_calls, tools
 * offered, fixture key as bearer (never printed);
 * --reasoning-effort medium and minimal are refused
 * with zero requests; standing config medium +
 * parallel true refuses naming the config fix, a
 * --reasoning-effort low flag rescues it and the config
 * parallel value is still stripped; high rides too.
 * Usage: node scripts/screenshot-experiential-labs.mjs */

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
const fixture = mkdtempSync(join(tmpdir(), "boc-experiential-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

const MODEL = "deepseek-v4.1-flash-1214-uncensored:free";
const requests = [];
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    requests.push({ body: JSON.parse(body || "{}"), authorization: req.headers.authorization || null });
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: MODEL,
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
  providers: [{
    id: "experiential-labs",
    base_url: `http://127.0.0.1:${port}/v1`,
    api_key_env: "EXPERIENTIAL_LABS_API_KEY",
  }],
  ...extra,
}, null, 2) + "\n");
writeConfig({});

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  EXPERIENTIAL_LABS_API_KEY: "fixture-key-never-shown",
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
  // 1. The preset lists statically: name, limits, free,
  //    env name + presence — never the key value.
  const models = await run("models", ["models", "experiential-labs"]);
  for (const needle of [MODEL, "(free)",
    "Experiential Labs DeepSeek V4.1 Flash 1214 Abliterated",
    "context 655360, max output 128000",
    "key env: EXPERIENTIAL_LABS_API_KEY (set)"]) {
    if (!models.stdout.includes(needle)) {
      throw new Error(`models output missing ${needle}:\n` + models.stdout);
    }
  }
  const modelsJson = await run("models-json",
    ["models", "experiential-labs", "--json"]);
  const provider = JSON.parse(modelsJson.stdout).providers[0];
  const model = provider.models[0];
  if (provider.name !== "Experiential Labs" ||
      provider.api_key_env !== "EXPERIENTIAL_LABS_API_KEY" ||
      provider.api_key_env_set !== true ||
      provider.has_literal_api_key !== false ||
      model.id !== MODEL || model.context !== 655360 ||
      model.max_output_tokens !== 128000 || model.free !== true) {
    throw new Error("models JSON wrong: " + modelsJson.stdout);
  }
  if (requests.length !== 0) throw new Error("models contacted the endpoint");

  // 2. Preview: parallel stripped (warned, reported
  //    unset), reasoning max kept, nothing contacted.
  const preview = await run("preview",
    ["chat", "--dry-run", "--parallel-tool-calls", "false",
     "--reasoning-effort", "max", "experiential-labs", MODEL, "do the thing"]);
  if (!preview.stdout.includes("parallel_tool_calls unset") ||
      !preview.stdout.includes('reasoning_effort "max" (from flag)')) {
    throw new Error("preview sampling line wrong:\n" + preview.stdout);
  }
  if (!preview.stderr.includes("parallel_tool_calls is never sent to Experiential Labs")) {
    throw new Error("preview strip warning missing:\n" + preview.stderr);
  }
  if (requests.length !== 0 || existsSync(join(configDir, "sessions.db"))) {
    throw new Error("preview contacted the model or created sessions.db");
  }

  // 3. Real turn: model + max on the wire, no parallel
  //    field, tools offered, fixture key as bearer.
  const turn = await run("turn",
    ["chat", "--json", "--yes", "--no-mcp", "--parallel-tool-calls", "true",
     "--reasoning-effort", "max", "experiential-labs", MODEL, "hello"]);
  if (wire().body.model !== MODEL ||
      wire().body.reasoning_effort !== "max" ||
      "parallel_tool_calls" in wire().body ||
      !("tools" in wire().body) ||
      wire().authorization !== "Bearer fixture-key-never-shown") {
    throw new Error("wire wrong: " + JSON.stringify(wire().body));
  }
  const session = jsonLines(turn)[0];
  if (session.data.reasoning_effort !== "max" ||
      session.data.parallel_tool_calls !== null ||
      session.data.parallel_tool_calls_source !== "unset") {
    throw new Error("session line wrong: " + JSON.stringify(session));
  }
  lines.push("# (wire check: reasoning_effort max sent, no parallel_tool_calls field,", "#  tools offered, fixture key sent as bearer and never printed)", "");

  // 4. Medium/minimal flags refused before anything runs.
  const beforeBad = requests.length;
  for (const level of ["medium", "minimal"]) {
    const r = await run(`refuse-${level}`,
      ["chat", "--yes", "--no-mcp", "--reasoning-effort", level,
       "experiential-labs", MODEL, "go"], { expectFail: true });
    if (!r.stderr.includes("low/high/max only") ||
        !r.stderr.includes("Experiential Labs")) {
      throw new Error(`${level} refusal wrong: ${r.stderr}`);
    }
  }
  if (requests.length !== beforeBad) throw new Error("a refusal contacted the model");

  // 5. Standing config medium + parallel true: refused
  //    naming the config fix; a low flag rescues the
  //    turn and the config parallel value is stripped.
  writeConfig({ reasoning_effort: "medium", parallel_tool_calls: true });
  const refused = await run("config-medium",
    ["chat", "--yes", "--no-mcp", "experiential-labs", MODEL, "go"],
    { expectFail: true });
  if (!refused.stderr.includes("boc config unset reasoning_effort")) {
    throw new Error("config refusal wrong: " + refused.stderr);
  }
  if (requests.length !== beforeBad) throw new Error("refused turn contacted the model");
  await run("rescued",
    ["chat", "--yes", "--no-mcp", "--reasoning-effort", "low",
     "experiential-labs", MODEL, "hello again"]);
  if (wire().body.reasoning_effort !== "low" ||
      "parallel_tool_calls" in wire().body) {
    throw new Error("rescue wire wrong: " + JSON.stringify(wire().body));
  }
  lines.push("# (wire check: flag low rescued the config medium; config", "#  parallel_tool_calls true still stripped)", "");

  // 6. High rides too; config cleaned back up.
  writeConfig({});
  await run("high",
    ["chat", "--yes", "--no-mcp", "--reasoning-effort", "high",
     "experiential-labs", MODEL, "once more"]);
  if (wire().body.reasoning_effort !== "high" ||
      "parallel_tool_calls" in wire().body) {
    throw new Error("high wire wrong: " + JSON.stringify(wire().body));
  }
} finally {
  server.close();
}

lines.push("# asserted: models listed the preset with name/limits/free/env",
           "# (key presence only, value absent, endpoint not contacted);",
           "# preview stripped parallel_tool_calls with a warning and",
           "# reported reasoning max, 0 requests, no sessions.db; the",
           "# real turn sent model + reasoning_effort max, no",
           "# parallel_tool_calls, tools offered, fixture bearer key;",
           "# medium/minimal flags refused with 0 requests; standing",
           "# config medium refused naming the config fix, a low flag",
           "# rescued it with config parallel still stripped; high",
           "# rode too. The mock ignores reasoning_effort and replies",
           "# the same regardless — only the wire fields are claimed;",
           "# the free promo is currently extended to Friday 2026-12-18",
           "# unless extended again; no limit is promised and",
           "# busy-provider refusals/429s can occur.",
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
</style><main><h1>Experiential Labs preset (boc chat experiential-labs …)</h1>
<p>Real CLI output against a fixture config (preset pointed at a local mock; no real endpoint or key contacted). Free promo model deepseek-v4.1-flash-1214-uncensored:free, context 655360, max output 128000, your own key. Reasoning low/high/max only — medium/minimal refused — and parallel_tool_calls is never sent to this preset. The mock ignores reasoning_effort and replies the same regardless.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "experiential-labs.html");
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
const out = join(root, "docs", "screenshots", "experiential-labs.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,7200",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/experiential-labs.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
