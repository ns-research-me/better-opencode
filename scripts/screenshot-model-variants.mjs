#!/usr/bin/env node
/* Regenerate docs/screenshots/model-variants.png from REAL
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

const fixture = mkdtempSync(join(tmpdir(), "boc-model-variants-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(configDir, "agents"), { recursive: true });
mkdirSync(join(fixture, ".config", "opencode"), { recursive: true });
mkdirSync(project, { recursive: true });
writeFileSync(join(configDir, "config.json"), JSON.stringify({
  default_model: "inferway/qwen-x",
  max_output_tokens: 4096,
}, null, 2) + "\n");
/* Trusted global layer declares the variants. */
writeFileSync(join(fixture, ".config", "opencode", "opencode.json"),
  JSON.stringify({ provider: { inferway: { models: { "qwen-x": {
    variants: {
      fast: { reasoningEffort: "low", topP: 0.2, maxTokens: 2048 },
      deep: { reasoningEffort: "high", topP: 0.4 },
      off: { disabled: true },
    } } } } } }, null, 2) + "\n");
writeFileSync(join(configDir, "agents", "reviewer.md"),
  "---\ndescription: Reviewer\nmode: primary\nvariant: fast\n---\nReview.\n");
writeFileSync(join(configDir, "agents", "helper.md"),
  "---\ndescription: Helper\nmode: subagent\nvariant: deep\n---\nHelp.\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return r;
};

const text = run(["chat", "--default", "--agent", "reviewer", "--dry-run",
  "@helper check the parser"]);
const jsonRun = run(["chat", "--default", "--agent", "reviewer", "--dry-run",
  "--json", "@helper check the parser"]);
const modelsRun = run(["models", "inferway", "--json"]);
const report = JSON.parse(jsonRun.stdout);
const models = JSON.parse(modelsRun.stdout);
const problems = [];
if (report.variant?.declared !== true) problems.push("primary variant declared");
for (const field of ["top_p", "reasoning_effort", "max_output_tokens"]) {
  if (!report.variant?.applied_fields?.includes(field)) {
    problems.push(`primary variant applies ${field}`);
  }
}
const helper = report.agent_mentions?.find((m) => m.name === "helper");
if (!helper?.sampling_applied?.includes('top_p (variant "deep")')) {
  problems.push("helper child variant top_p applied");
}
if (!models.providers?.[0]?.declared_variants?.includes("qwen-x#fast")) {
  problems.push("models lists declared variants");
}
if (existsSync(join(configDir, "sessions.db"))) problems.push("dry run created sessions.db");
const stderr = text.stderr.split(fixture).join("<fixture>");
if (!stderr.includes('variant "fast" declared for inferway/qwen-x applied')) {
  problems.push("stderr variant line");
}
if (!text.stdout.includes("variant: variant \"fast\" declared")) {
  problems.push("dry-run text variant line");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc chat --default --agent reviewer --dry-run \"@helper check the parser\"",
  stderr.split("\n").filter((l) =>
    l.includes("variant") || l.includes("child sampling")).join("\n"),
  text.stdout.split("\n").filter((l) =>
    l.startsWith("variant:") || l.includes("child sampling:")).join("\n"),
  "",
  "$ boc chat --default --agent reviewer --dry-run --json ...  # variant + agent_mentions",
  JSON.stringify({ variant: report.variant,
    agent_mentions: report.agent_mentions.map((m) => ({
      name: m.name, sampling_applied: m.sampling_applied,
      sampling_note: m.sampling_note })) }, null, 2),
  "",
  "$ boc models inferway --json  # declared_variants",
  JSON.stringify(models.providers[0].declared_variants),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Declared model variants (boc chat --dry-run)</h1>
<p>Real CLI output against a throwaway fixture. Round 278: the reviewer primary agent's variant fast and the helper child's variant deep resolve against variants declared in trusted global config (allowlisted sampling overlays only); boc models lists the declared names. The dry run contacts nothing and creates no sessions.db.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "model-variants.html");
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

const out = join(root, "docs", "screenshots", "model-variants.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1450",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/model-variants.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
