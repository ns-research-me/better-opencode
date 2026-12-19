#!/usr/bin/env node
/* Regenerate docs/screenshots/child-model.png from REAL
 * `boc chat --dry-run` output against a throwaway fixture
 * (the developer's real config/agents are never read).
 * Round 276: a named agent's `model:` applies to its
 * subagent child when the agent is user/global and the
 * provider resolves; a project agent's model never
 * redirects the child (tighten-only) and the preview
 * names why it inherits the turn model. The dry run
 * contacts nothing and creates no sessions.db — both
 * asserted before rendering.
 * Usage: node scripts/screenshot-child-model.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-child-model-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(configDir, "agents"), { recursive: true });
mkdirSync(join(project, ".opencode", "agents"), { recursive: true });
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  default_model: "inferway/qwen/qwen4-35b-a3b-uncensored",
}, null, 2) + "\n");
writeFileSync(join(configDir, "agents", "helper.md"),
  "---\ndescription: Helper\nmode: subagent\nmodel: inferway/qwen-helper\n---\nHelp.\n");
writeFileSync(join(project, ".opencode", "agents", "scout.md"),
  "---\ndescription: Scout\nmode: subagent\nmodel: openrouter/scout-model\n---\nScout.\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return r;
};

const text = run(["chat", "--default", "--dry-run", "@helper @scout check the parser"]);
const jsonRun = run(["chat", "--default", "--dry-run", "--json",
  "@helper @scout check the parser"]);
const report = JSON.parse(jsonRun.stdout);
const mentions = report.agent_mentions;
const problems = [];
if (!Array.isArray(mentions) || mentions.length !== 2) problems.push("two mentions");
const helper = mentions?.find((m) => m.name === "helper");
const scout = mentions?.find((m) => m.name === "scout");
if (!helper?.model_applied || helper.model_provider !== "inferway" ||
    helper.model_id !== "qwen-helper") problems.push("user agent model applies");
if (scout?.model_applied !== false ||
    !String(scout?.model_note || "").includes("project agent cannot redirect")) {
  problems.push("project agent model inherits with reason");
}
if (existsSync(join(configDir, "sessions.db"))) problems.push("dry run created sessions.db");
const stderr = text.stderr.split(fixture).join("<fixture>");
if (!stderr.includes("[agent mention model applied to the child: inferway/qwen-helper")) {
  problems.push("stderr applied line");
}
if (!text.stdout.includes("its model would apply to the child")) {
  problems.push("dry-run text applied line");
}
if (!text.stdout.includes("its model would not be applied (child inherits the turn model)")) {
  problems.push("dry-run text inherit line");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc chat --default --dry-run \"@helper @scout check the parser\"",
  stderr.trimEnd(),
  text.stdout.split("\n").filter((l) => l.includes("agent mention @")).join("\n"),
  "",
  "$ boc chat --default --dry-run --json \"@helper @scout check the parser\"  # agent_mentions",
  JSON.stringify(mentions.map((m) => ({
    name: m.name, source: m.source, model_requested: m.model_requested,
    model_applied: m.model_applied, model_provider: m.model_provider,
    model_id: m.model_id, model_note: m.model_note,
  })), null, 2),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Named agent model on its child (boc chat --dry-run)</h1>
<p>Real CLI output against a throwaway fixture. Round 276: a user/global agent's model runs its subagent child on that provider/model; a project agent's model never redirects the child (project definitions tighten only), so it inherits the turn model and the preview names why. The dry run contacts nothing and creates no sessions.db.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "child-model.html");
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

const out = join(root, "docs", "screenshots", "child-model.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,980",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/child-model.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
