#!/usr/bin/env node
/* Regenerate docs/screenshots/command-variant.png from REAL
 * `boc` output against a throwaway fixture (the developer's
 * real config/sessions are never read or written).
 * Round 297: command variants apply — V2
 * `model: inferway/qwen-x#high` wins over the V1 separate
 * `variant: low`, a separate `variant: fast` resolves
 * against the variant declared in trusted global config,
 * and with an explicit preset/model the variant tied to
 * the command model is named not applied (never
 * retargeted). Dry runs contact nothing and create no
 * sessions.db — both asserted before rendering.
 * Usage: node scripts/screenshot-command-variant.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-command-variant-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(project, ".boc", "commands"), { recursive: true });
mkdirSync(configDir, { recursive: true });
mkdirSync(join(fixture, ".config", "opencode"), { recursive: true });
writeFileSync(join(configDir, "config.json"),
  JSON.stringify({ default_model: "inferway/qwen-x" }, null, 2) + "\n");
/* Trusted global layer declares the fast variant. */
writeFileSync(join(fixture, ".config", "opencode", "opencode.json"),
  JSON.stringify({ provider: { inferway: { models: { "qwen-x": {
    variants: { fast: { reasoningEffort: "low", temperature: 0.2 } },
  } } } } }, null, 2) + "\n");
writeFileSync(join(project, ".boc", "commands", "deep.md"),
  "---\ndescription: Deep review\nmodel: inferway/qwen-x#high\n" +
  "variant: low\n---\nReview $ARGUMENTS deeply.\n");
writeFileSync(join(project, ".boc", "commands", "fast.md"),
  "---\ndescription: Fast pass\nvariant: fast\n---\nSummarize $ARGUMENTS.\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return r;
};

const deep = run(["chat", "--dry-run", "--default", "/deep src/main.rs"]);
const fast = run(["chat", "--dry-run", "--json", "--default", "/fast notes"]);
const explicit = run(["chat", "--dry-run", "inferway", "qwen-x", "/deep src/main.rs"]);
const report = JSON.parse(fast.stdout);
const problems = [];
if (report.command_variant?.declared !== true) problems.push("fast variant declared");
for (const field of ["temperature", "reasoning_effort"]) {
  if (!report.command_variant?.applied_fields?.includes(field)) {
    problems.push(`fast variant applies ${field}`);
  }
}
if (report.sampling?.temperature_source !== "command") {
  problems.push("sampling source is command");
}
if (existsSync(join(configDir, "sessions.db"))) problems.push("dry run created sessions.db");
const clean = (text) => text.split(fixture).join("<fixture>");
const deepErr = clean(deep.stderr);
const explicitErr = clean(explicit.stderr);
for (const needle of [
  "both variant and model#variant given; model#variant wins",
  '[command variant "high" applied: reasoning_effort]',
]) {
  if (!deepErr.includes(needle)) problems.push(`deep stderr: ${needle}`);
}
if (!deep.stdout.includes('reasoning_effort "high" (from command)')) {
  problems.push("deep sampling line");
}
if (!explicitErr.includes("never retargeted at a different model")) {
  problems.push("explicit model: variant named not applied");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc chat --dry-run --default \"/deep src/main.rs\"   # model#high beats variant: low",
  deepErr.split("\n").filter((l) =>
    l.includes("command warning") || l.includes("command model") ||
    l.includes("command variant")).join("\n"),
  deep.stdout.split("\n").filter((l) =>
    l.startsWith("sampling:") || l.startsWith("command_variant:")).join("\n"),
  "",
  "$ boc chat --dry-run --json --default \"/fast notes\"   # declared variant",
  JSON.stringify({ command_variant: report.command_variant,
    sampling: { temperature: report.sampling.temperature,
      temperature_source: report.sampling.temperature_source,
      reasoning_effort: report.sampling.reasoning_effort,
      reasoning_effort_source: report.sampling.reasoning_effort_source } }, null, 2),
  "",
  "$ boc chat --dry-run inferway qwen-x \"/deep src/main.rs\"   # explicit model wins",
  explicitErr.split("\n").filter((l) =>
    l.includes("not applied")).join("\n"),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Command variants (boc chat --dry-run)</h1>
<p>Real CLI output against a throwaway fixture. Round 297: /deep's V2 model#high wins over its V1 variant: low and applies as reasoning_effort (source: command); /fast's separate variant resolves against the variant declared in trusted global config; with an explicit preset/model the variant tied to the command model is named not applied, never retargeted. The dry runs contact nothing and create no sessions.db.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "command-variant.html");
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

const out = join(root, "docs", "screenshots", "command-variant.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/command-variant.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
