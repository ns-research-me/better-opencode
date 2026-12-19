#!/usr/bin/env node
/* Regenerate docs/screenshots/specific-tool-choice.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 340: provider/model specific-tool
 * `settings.toolChoice` object (and v1
 * `options.*`) is listed by the label
 * `tool` only in `boc models` and sent as
 * Chat `tool_choice` only when the turn
 * set none, model winning over provider,
 * only on a turn's opening call and only
 * when that tool is actually offered
 * (auto returns after tool results, an
 * absent tool is never resurrected); the
 * tool name never appears; reasoningSummary
 * warns un-echoed and never applies, a
 * project checkout naming its own value is
 * ignored, and Experiential Labs still
 * refuses it. Nothing is contacted or
 * stored.
 * Usage: node scripts/screenshot-specific-tool-choice.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-specific-tool-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
const specific = { type: "tool", toolName: "sekrit_tool" };
writeFileSync(join(globalDir, "opencode.json"), JSON.stringify({
  providers: {
    acme: {
      name: "Acme",
      package: "@opencode/ai/providers/openai-compatible",
      env: ["ACME_API_KEY"],
      options: { toolChoice: "required" },
      settings: { baseURL: "https://llm.acme.example/v1", toolChoice: specific },
      models: {
        "acme-1": {
          name: "Acme One",
          options: { toolChoice: "none" },
          settings: { toolChoice: specific, reasoningSummary: "auto" },
        },
      },
    },
    "experiential-labs": {
      settings: { toolChoice: specific },
      models: {
        "deepseek-v4.1-flash-1214-uncensored:free": {
          settings: { toolChoice: specific },
        },
      },
    },
  },
}) + "\n");

/* A project checkout naming its own value
 * must not force tool calls: project
 * provider entries are ignored whole. */
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  providers: { acme: { settings: { toolChoice: specific } } },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
  ACME_API_KEY: "xxxxxxxxxxxx",
};
delete env.OPENCODE_CONFIG;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc models acme   # specific-tool toolChoice listed by label only, project value ignored, reasoningSummary warned",
  run(["models", "acme"]));
show("boc models experiential-labs   # toolChoice refused, exact free identity kept",
  run(["models", "experiential-labs"]));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "acme-1",
  "toolChoice: tool",
  "model metadata: acme-1 (Acme One); toolChoice tool",
  "settings.reasoningSummary is not applied",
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
</style><main><h1>Specific-tool tool-choice default (settings.toolChoice object)</h1>
<p>Real CLI output against a throwaway fixture (round 340): acme lists provider toolChoice tool (settings winning over v1 options) and acme-1 overrides it to tool (the tool name itself never listed) — sent as Chat tool_choice only when the turn set none, explicit turn/agent/variant/flag/config sampling winning, only on a turn's opening call and only when that tool is actually offered, auto returning after tool results so no forced loop, an absent tool never resurrected, unset keeping auto; a project checkout naming its own value is ignored, reasoningSummary warns and never applies, and Experiential Labs keeps its exact free identity and 655360/128000 limits. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "specific-tool-choice.html");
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

const out = join(root, "docs", "screenshots", "specific-tool-choice.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/specific-tool-choice.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
