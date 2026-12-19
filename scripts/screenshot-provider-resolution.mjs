#!/usr/bin/env node
/* Regenerate docs/screenshots/provider-resolution.png from REAL
 * `boc models` / `boc chat` output against a throwaway fixture
 * (XDG_CONFIG_HOME + a local mock OpenAI-compatible endpoint;
 * the developer's real config/keyring are never used — the key
 * comes from a fixture env var).
 * Round 51: configured providers were invisible to the CLI —
 * `boc models` listed only built-in presets, `boc chat` accepted
 * only built-in preset ids (so a configured custom/config-only
 * endpoint that worked in Settings was unreachable headlessly,
 * and `custom` had an empty base URL), keys saved in Settings
 * (OS keyring) or stored literally were ignored, and
 * `default_model` (settable since round 50) was read by nothing
 * that chats. Now one core resolution rule serves shell, models
 * and chat; `boc chat --default <prompt...>` uses default_model;
 * the key source is printed, the value never; a missing/unsafe
 * endpoint is refused before anything runs.
 * This script asserts: models lists the config-only provider and
 * marks the default; --default chat reaches the fixture endpoint
 * with the env key (server-side) and the prompt verbatim
 * (`--yes` in it does not auto-approve); explicit config-only
 * chat works; unconfigured custom and a cleartext-remote
 * provider are refused with zero extra requests; the fixture
 * secret appears in no output.
 * Usage: node scripts/screenshot-provider-resolution.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-provider-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });

const requests = [];
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    requests.push({ url: req.url, auth: req.headers.authorization, body: JSON.parse(body || "{}") });
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(
      chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: "Configured provider works." }, null) +
      chunk({}, "stop") +
      "data: " + JSON.stringify({
        id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
        choices: [], usage: { prompt_tokens: 9, completion_tokens: 4, total_tokens: 13 },
      }) + "\n\n" +
      "data: [DONE]\n\n",
    );
  });
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

writeFileSync(join(configDir, "config.json"), JSON.stringify({
  default_model: "acme/acme-1",
  providers: [
    {
      id: "acme", name: "Acme (fixture)",
      base_url: `http://127.0.0.1:${port}/v1`,
      api_key_env: "ACME_API_KEY", models: ["acme-1"],
    },
    { id: "badprov", base_url: "http://api.example.com/v1", models: ["bad-1"] },
  ],
}, null, 2) + "\n");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-secret",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const allOutput = [];
const run = async (label, args, expectFail = false) => {
  // Async: the mock endpoint lives in this process, so a blocking
  // spawn would starve it.
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 30000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  const out = ((r.stderr || "") + (r.stdout || "")).trim();
  allOutput.push(out);
  lines.push(`$ boc ${args.join(" ")}`, out, `[exit ${r.status}]`, "");
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${out}`);
  return { out, stdout: r.stdout || "", status: r.status };
};

try {
  const models = await run("models", ["models", "acme"]);
  if (!models.out.includes("default_model: acme/acme-1")) throw new Error("default not shown");
  if (!models.out.includes("(config-only)") || !models.out.includes("acme-1  (default)")) {
    throw new Error("config-only provider/default marker missing: " + models.out);
  }
  if (!models.out.includes("key env: ACME_API_KEY (set)")) throw new Error("key env status missing");

  const modelsJson = JSON.parse(
    (await run("models-json", ["models", "acme", "--json"])).stdout,
  );
  const acme = modelsJson.providers[0];
  if (modelsJson.default_model !== "acme/acme-1" || acme.config_only !== true
      || acme.has_literal_api_key !== false || acme.api_key_env_set !== true
      || acme.endpoint_problem !== null || acme.models[0].is_default !== true) {
    throw new Error("models --json shape wrong: " + JSON.stringify(modelsJson));
  }
  // The JSON block is long; keep the screenshot readable.
  lines.splice(lines.length - 3, 1,
    JSON.stringify(modelsJson, null, 2).split("\n").slice(0, 22).join("\n") + "\n  …");

  const chat = await run("chat-default", ["chat", "--default", "say", "hello", "--yes"]);
  if (!chat.out.includes("[provider: acme/acme-1 via http://127.0.0.1:")) {
    throw new Error("provider line missing: " + chat.out);
  }
  if (!chat.out.includes("key: env ACME_API_KEY")) throw new Error("key source missing");
  if (!chat.out.includes("Configured provider works.")) throw new Error("reply missing");
  if (requests.length !== 1) throw new Error(`expected 1 request, got ${requests.length}`);
  const first = requests[0];
  if (first.url !== "/v1/chat/completions") throw new Error("wrong path " + first.url);
  if (first.auth !== "Bearer fixture-secret") throw new Error("env key not sent");
  if (first.body.model !== "acme-1") throw new Error("wrong model " + first.body.model);
  const userText = JSON.stringify(first.body.messages);
  if (!userText.includes("say hello --yes")) {
    throw new Error("prompt not verbatim (--yes must stay a word): " + userText);
  }

  await run("chat-explicit", ["chat", "acme", "acme-1", "explicit", "provider", "please"]);
  if (requests.length !== 2) throw new Error("explicit config-only chat did not run");

  const custom = await run("chat-custom", ["chat", "custom", "m", "go"], true);
  if (!custom.out.includes("no base URL")) throw new Error("custom refusal wording: " + custom.out);
  const bad = await run("chat-badprov", ["chat", "badprov", "bad-1", "go"], true);
  if (!bad.out.includes("cleartext")) throw new Error("cleartext refusal wording: " + bad.out);
  if (requests.length !== 2) throw new Error("a refusal contacted the endpoint");
} finally {
  server.close();
}

if (allOutput.join("\n").includes("fixture-secret")) throw new Error("fixture secret leaked");
lines.push("# fixture key sent to the local endpoint (asserted server-side), absent from every output",
           "# refusals asserted to contact nothing; prompt --yes asserted verbatim", "");

const shown = lines.join("\n").replaceAll(`127.0.0.1:${port}`, "127.0.0.1:<port>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Configured providers in the CLI (boc models / boc chat --default)</h1>
<p>Real CLI output against a fixture config (config-only provider "acme" pointing at a local mock endpoint, default_model set) — the endpoint, model, env key and verbatim prompt are asserted server-side. Configured/custom/config-only providers resolve through one core rule shared with the desktop shell; the key source is printed, the value never; unconfigured custom and cleartext-remote endpoints are refused before anything runs.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "provider-resolution.html");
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
const out = join(root, "docs", "screenshots", "provider-resolution.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1650",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/provider-resolution.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
