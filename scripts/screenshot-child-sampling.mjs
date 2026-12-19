#!/usr/bin/env node
/* Regenerate docs/screenshots/child-sampling.png from REAL
 * `boc chat --dry-run` output against a throwaway fixture
 * (the developer's real config/agents are never read).
 * Round 277: a named agent's temperature/top_p/variant/
 * options apply to its subagent child — an explicit turn
 * flag wins field-by-field, a project agent's spend/
 * behaviour fields tighten only, and field names only
 * are reported (stop text never appears). The dry run
 * contacts nothing and creates no sessions.db — both
 * asserted before rendering.
 * Usage: node scripts/screenshot-child-sampling.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-child-sampling-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(configDir, "agents"), { recursive: true });
mkdirSync(join(project, ".opencode", "agents"), { recursive: true });
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  default_model: "inferway/qwen/qwen4-35b-a3b-uncensored",
  max_output_tokens: 4096,
  reasoning_effort: "high",
}, null, 2) + "\n");
writeFileSync(join(configDir, "agents", "helper.md"),
  "---\ndescription: Helper\nmode: subagent\ntemperature: 0.7\ntop_p: 0.5\nvariant: low\noptions:\n  maxTokens: 8192\n  stop: [SECRETSTOP]\n---\nHelp.\n");
writeFileSync(join(project, ".opencode", "agents", "scout.md"),
  "---\ndescription: Scout\nmode: subagent\ntemperature: 0.2\ntop_p: 0.3\noptions:\n  maxTokens: 8192\n  reasoningEffort: max\n  parallelToolCalls: true\n  toolChoice: required\n---\nScout.\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return r;
};

const args = ["chat", "--default", "--temperature", "0.1", "--dry-run",
  "@helper @scout check the parser"];
const text = run(args);
const jsonRun = run(["chat", "--default", "--temperature", "0.1", "--dry-run",
  "--json", "@helper @scout check the parser"]);
const report = JSON.parse(jsonRun.stdout);
const mentions = report.agent_mentions;
const problems = [];
if (!Array.isArray(mentions) || mentions.length !== 2) problems.push("two mentions");
const helper = mentions?.find((m) => m.name === "helper");
const scout = mentions?.find((m) => m.name === "scout");
if (!helper?.sampling_kept_turn?.includes("temperature")) {
  problems.push("explicit flag temperature kept for helper");
}
for (const field of ["top_p", "reasoning_effort (variant)", "max_output_tokens", "stop"]) {
  if (!helper?.sampling_applied?.includes(field)) problems.push(`helper applies ${field}`);
}
if (!scout?.sampling_applied?.includes("top_p")) {
  problems.push("project scout top_p applies");
}
if (!scout?.sampling_kept_turn?.includes("temperature")) {
  problems.push("explicit flag temperature kept for scout");
}
for (const field of ["max_output_tokens", "reasoning_effort", "parallel_tool_calls", "tool_choice"]) {
  if (!scout?.sampling_not_applied?.some((n) => n.startsWith(field) &&
      n.includes("project agent tighten-only"))) {
    problems.push(`project scout ${field} tighten-only refusal`);
  }
}
if (JSON.stringify(report).includes("SECRETSTOP")) problems.push("stop text echoed");
if (existsSync(join(configDir, "sessions.db"))) problems.push("dry run created sessions.db");
const stderr = text.stderr.split(fixture).join("<fixture>");
if (!stderr.includes("[agent mention child sampling: agent sampling applied:")) {
  problems.push("stderr sampling line");
}
if (!text.stdout.includes("child sampling: agent sampling applied:")) {
  problems.push("dry-run text sampling line");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc chat --default --temperature 0.1 --dry-run \"@helper @scout check the parser\"",
  stderr.split("\n").filter((l) => l.includes("child sampling")).join("\n"),
  text.stdout.split("\n").filter((l) =>
    l.includes("agent mention @") || l.includes("child sampling:")).join("\n"),
  "",
  "$ boc chat --default --temperature 0.1 --dry-run --json \"@helper @scout check the parser\"  # agent_mentions",
  JSON.stringify(mentions.map((m) => ({
    name: m.name, source: m.source,
    sampling_applied: m.sampling_applied,
    sampling_kept_turn: m.sampling_kept_turn,
    sampling_not_applied: m.sampling_not_applied,
    sampling_note: m.sampling_note,
  })), null, 2),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Named agent sampling on its child (boc chat --dry-run)</h1>
<p>Real CLI output against a throwaway fixture. Round 277: a named agent's temperature/top_p/variant/options govern its subagent child's calls; the explicit --temperature flag wins for the user helper, and the project scout's spend/behaviour fields tighten only. Field names only — stop text never appears. The dry run contacts nothing and creates no sessions.db.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "child-sampling.html");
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

const out = join(root, "docs", "screenshots", "child-sampling.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1450",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/child-sampling.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
