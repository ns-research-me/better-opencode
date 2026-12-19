#!/usr/bin/env node
/* Regenerate docs/screenshots/agent-nested.png
 * from REAL `boc` output against a throwaway fixture
 * (the developer's real config/sessions are never
 * read or written).
 * Round 300: nested agent directories load — the
 * nested path becomes part of the agent ID, so
 * .opencode/agents/team/reviewer.md is
 * `team/reviewer`, beats the JSON
 * agents."team/reviewer" entry (Markdown same-ID
 * wins), the JSON agents."team/explainer" stays a
 * separate nested agent, a user ops/helper loads
 * too, and `boc agents show team/reviewer` prints
 * the nested file's prompt.
 * Usage: node scripts/screenshot-agent-nested.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-agent-nested-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(project, ".opencode", "agents", "team"), { recursive: true });
mkdirSync(join(configDir, "agents", "ops"), { recursive: true });
writeFileSync(join(project, ".opencode", "agents", "team", "reviewer.md"),
  "---\ndescription: Team reviewer from the nested folder\n" +
  "mode: all\n---\nReview carefully and cite files.\n");
writeFileSync(join(project, "opencode.json"),
  JSON.stringify({ agents: {
    "team/reviewer": { description: "JSON shadow (shadowed)", prompt: "JSON." },
    "team/explainer": { description: "JSON nested explainer", prompt: "Explain." },
  } }, null, 2) + "\n");
writeFileSync(join(configDir, "agents", "ops", "helper.md"),
  "---\ndescription: User ops helper\nmode: subagent\n---\nHelp with ops.\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return r;
};

const list = run(["agents", "list"]);
const show = run(["agents", "show", "team/reviewer"]);
const report = JSON.parse(run(["agents", "list", "--json"]).stdout);
const byName = Object.fromEntries(report.agents.map((a) => [a.name, a]));
const problems = [];
if (!byName["team/reviewer"]?.source_path.endsWith(join("team", "reviewer.md"))) {
  problems.push("team/reviewer ID comes from the nested file");
}
if (byName["team/reviewer"]?.description !==
    "Team reviewer from the nested folder") {
  problems.push("Markdown nested agent beats JSON same-ID entry");
}
if (byName["team/explainer"]?.description !== "JSON nested explainer") {
  problems.push("JSON slash key is a separate nested agent");
}
if (byName["ops/helper"]?.description !== "User ops helper") {
  problems.push("user nested agent loads");
}
if (!show.stdout.includes("Review carefully and cite files.")) {
  problems.push("show team/reviewer prints the nested file's prompt");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const clean = (text) => text.split(fixture).join("<fixture>");
const shown = [
  "$ boc agents list   # .opencode/agents/team/reviewer.md",
  clean(list.stdout).trimEnd(),
  "",
  "$ boc agents show team/reviewer",
  clean(show.stdout).trimEnd(),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Nested agents (boc agents)</h1>
<p>Real CLI output against a throwaway fixture. Round 300: .opencode/agents/team/reviewer.md loads as team/reviewer (the nested path is part of the ID) and beats the JSON agents."team/reviewer" entry, while JSON agents."team/explainer" and the user ops/helper stay separate nested agents. Listings show the real source path beside every ID.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "agent-nested.html");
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

const out = join(root, "docs", "screenshots", "agent-nested.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/agent-nested.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
