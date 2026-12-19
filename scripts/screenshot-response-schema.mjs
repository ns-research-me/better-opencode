#!/usr/bin/env node
/* Regenerate docs/screenshots/response-schema.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 339: provider/model
 * `settings.responseFormat` json_schema
 * object (and v1 `options.*`) is listed
 * by label only in
 * `boc models` and sent as Chat
 * `response_format` / `tool_choice`
 * only when the turn set none, model
 * winning over provider; tool choice
 * only beside tools, response format
 * never on title/summary prose; the
 * schema/name/description never appear;
 * reasoningSummary warns un-echoed and
 * never applies, a project checkout
 * naming either is ignored, and
 * Experiential Labs still refuses both.
 * Nothing is contacted or stored.
 * Usage: node scripts/screenshot-response-schema.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-response-schema-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
writeFileSync(join(globalDir, "opencode.json"), JSON.stringify({
  providers: {
    acme: {
      name: "Acme",
      package: "@opencode/ai/providers/openai-compatible",
      env: ["ACME_API_KEY"],
      options: { responseFormat: "json", toolChoice: "required" },
      settings: { baseURL: "https://llm.acme.example/v1",
                  responseFormat: "text", toolChoice: "none" },
      models: {
        "acme-1": {
          name: "Acme One",
          options: { responseFormat: "text", toolChoice: "none" },
          settings: { responseFormat: { type: "json_schema", json_schema: { name: "sekrit-name", strict: true,
                      schema: { type: "object", properties: { answer: { type: "string" } },
                                required: ["answer"], additionalProperties: false } } }, toolChoice: "required",
                      reasoningSummary: "auto" },
        },
      },
    },
    "experiential-labs": {
      settings: { responseFormat: { type: "json_schema", json_schema: { name: "sekrit-name", strict: true,
                      schema: { type: "object", properties: { answer: { type: "string" } },
                                required: ["answer"], additionalProperties: false } } }, toolChoice: "required" },
      models: {
        "deepseek-v4.1-flash-1214-uncensored:free": {
          settings: { responseFormat: { type: "json_schema", json_schema: { name: "sekrit-name", strict: true,
                      schema: { type: "object", properties: { answer: { type: "string" } },
                                required: ["answer"], additionalProperties: false } } }, toolChoice: "required" },
        },
      },
    },
  },
}) + "\n");

/* A project checkout naming either
 * default must not reshape replies or
 * force tool calls: project provider
 * entries are ignored whole. */
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  providers: { acme: { settings: { responseFormat: { type: "json_schema", json_schema: { name: "sekrit-name", strict: true,
                      schema: { type: "object", properties: { answer: { type: "string" } },
                                required: ["answer"], additionalProperties: false } } }, toolChoice: "required" } } },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
  ACME_API_KEY: "x".repeat(12),
};
delete env.OPENCODE_CONFIG;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc models acme   # responseFormat/toolChoice listed, project values ignored, reasoningSummary warned",
  run(["models", "acme"]));
show("boc models experiential-labs   # responseFormat/toolChoice refused, exact free identity kept",
  run(["models", "experiential-labs"]));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "acme-1",
  "responseFormat: text",
  "toolChoice: none",
  "model metadata: acme-1 (Acme One); responseFormat json_schema; toolChoice required",
  "settings.reasoningSummary is not applied",
  "settings.responseFormat is not applied",
  "settings.toolChoice is not applied",
  "metadata is not applied",
  "deepseek-v4.1-flash-1214-uncensored:free",
  "context 655360, max output 128000",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("xxxxxxxxxxxx") || shown.includes("sekrit")) {
  console.error("value echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>JSON-schema response-format default (settings.responseFormat json_schema)</h1>
<p>Real CLI output against a throwaway fixture (round 339): acme lists provider responseFormat text / toolChoice none (settings winning over v1 options), acme-1 overrides them to json_schema / required (schema itself never listed) — sent as Chat response_format / tool_choice only when the turn set none, explicit turn/agent/variant/flag/config sampling and body values winning, tool choice only beside tools, response format never on title/summary prose, unset sending nothing / keeping auto; a project checkout naming its own values is ignored, reasoningSummary warns and never applies, and Experiential Labs keeps its exact free identity and 655360/128000 limits. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "response-schema.html");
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

const out = join(root, "docs", "screenshots", "response-schema.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/response-schema.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
