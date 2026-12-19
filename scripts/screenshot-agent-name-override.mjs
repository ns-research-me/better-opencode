#!/usr/bin/env node
/* Regenerate docs/screenshots/agent-name-override.png
 * from REAL `boc` output against a throwaway fixture
 * (the developer's real config/sessions are never
 * read or written).
 * Round 298: Markdown frontmatter `name:` sets the
 * agent ID — explainer.md loads as `reviewer` and
 * beats the JSON `agents.reviewer` entry (Markdown
 * same-ID wins), the JSON `agents.explainer` stays a
 * separate agent, an invalid `name: team//reviewer`
 * warns by key only (value never echoed) and falls
 * back to the file name, and a file whose stem makes
 * no valid ID loads via its valid override.
 * Usage: node scripts/screenshot-agent-name-override.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-agent-name-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(project, ".opencode", "agents"), { recursive: true });
mkdirSync(join(configDir, "agents"), { recursive: true });
writeFileSync(join(project, ".opencode", "agents", "explainer.md"),
  "---\nname: reviewer\ndescription: Reviews code for bugs\n" +
  "mode: primary\n---\nReview carefully and cite files.\n");
writeFileSync(join(project, "opencode.json"),
  JSON.stringify({ agents: {
    reviewer: { description: "JSON reviewer (shadowed)", prompt: "JSON." },
    explainer: { description: "Explains code", prompt: "Explain." },
  } }, null, 2) + "\n");
writeFileSync(join(configDir, "agents", "bad.md"),
  "---\nname: team/reviewer\ndescription: Fallback agent\n---\nHelp.\n");
writeFileSync(join(configDir, "agents", "my helper.md"),
  "---\nname: helper\ndescription: Rescued helper\n---\nHelp more.\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return r;
};

const list = run(["agents", "list"]);
const show = run(["agents", "show", "reviewer"]);
const report = JSON.parse(run(["agents", "list", "--json"]).stdout);
const byName = Object.fromEntries(report.agents.map((a) => [a.name, a]));
const problems = [];
if (!byName.reviewer?.source_path.endsWith("explainer.md")) {
  problems.push("reviewer ID comes from explainer.md");
}
if (byName.reviewer?.description !== "Reviews code for bugs") {
  problems.push("Markdown reviewer beats JSON reviewer");
}
if (byName.explainer?.description !== "Explains code") {
  problems.push("JSON explainer stays separate");
}
if (!byName.bad?.warnings.join(" ").includes("ignored name value")) {
  problems.push("invalid name warns and falls back to stem");
}
if (JSON.stringify(report).includes("team/")) {
  problems.push("invalid name value never echoed");
}
if (byName.helper?.description !== "Rescued helper") {
  problems.push("invalid stem rescued by valid name");
}
if (!show.stdout.includes("Review carefully and cite files.")) {
  problems.push("show reviewer prints the renamed file's prompt");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const clean = (text) => text.split(fixture).join("<fixture>");
const shown = [
  "$ boc agents list   # explainer.md carries name: reviewer",
  clean(list.stdout).trimEnd(),
  "",
  "$ boc agents show reviewer",
  clean(show.stdout).trimEnd(),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Agent name override (boc agents)</h1>
<p>Real CLI output against a throwaway fixture. Round 298: explainer.md loads as reviewer (frontmatter name:) and beats the JSON agents.reviewer entry, while JSON agents.explainer stays separate; an invalid name: team//reviewer warns by key only and falls back to the file name; my helper.md loads as helper via its valid override. Listings show the real source path beside every ID.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "agent-name-override.html");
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

const out = join(root, "docs", "screenshots", "agent-name-override.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/agent-name-override.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
