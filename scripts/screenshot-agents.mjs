#!/usr/bin/env node
/* Regenerate docs/screenshots/agents.png from REAL `boc`
 * output against a throwaway fixture (round 216 custom
 * Markdown agents): `boc agents` lists built-ins plus a
 * project `.opencode/agents/reviewer.md` with its
 * `permission:` map applied (round 217);
 * `boc agents show reviewer` prints it with its prompt;
 * `boc chat --agent reviewer --dry-run …` previews a turn
 * with the agent's steps cap and temperature (source
 * "agent") and contacts/creates nothing. Assertions run
 * before anything is rendered; the fixture config/project
 * are throwaway and no endpoint or key is involved.
 * Usage: node scripts/screenshot-agents.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-agents-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config");
mkdirSync(join(project, ".opencode", "agents"), { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, ".opencode", "agents", "reviewer.md"),
  "---\n" +
  "description: Reviews code for bugs\n" +
  "temperature: 0.1\n" +
  "steps: 7\n" +
  "permission:\n" +
  "  edit: deny\n" +
  "---\n" +
  "You review carefully and report bugs by severity.\n");

const env = { ...process.env, XDG_CONFIG_HOME: configDir };
const run = (args) => {
  const r = spawnSync(boc, args, { cwd: project, env, encoding: "utf8" });
  return { status: r.status, out: (r.stdout || "") + (r.stderr || "") };
};
const list = run(["agents"]);
const show = run(["agents", "show", "reviewer"]);
const dry = run(["chat", "--agent", "reviewer", "--dry-run",
  "openrouter", "some/model", "review this"]);
const unknown = run(["chat", "--agent", "nope", "--dry-run",
  "openrouter", "some/model", "review this"]);

const assert = (cond, msg) => { if (!cond) { console.error("assert failed: " + msg); process.exit(1); } };
assert(list.status === 0 && list.out.includes("build") && list.out.includes("reviewer"),
  "agents lists built-ins + reviewer");
assert(list.out.includes("permissions: 1 rule(s) (tighten-only)"),
  "permission map applied, shown in list");
assert(!list.out.includes("report bugs by severity"), "list omits prompt body");
assert(show.status === 0 && show.out.includes("report bugs by severity"),
  "show includes prompt");
assert(dry.status === 0 && dry.out.includes("at most 7 step(s)"),
  "dry-run budget uses agent steps");
assert(dry.out.includes("temperature 0.1 (from agent)"),
  "dry-run sampling source is agent");
assert(!existsSync(join(configDir, "better-opencode", "sessions.db")),
  "dry-run created no session");
assert(unknown.status !== 0 && unknown.out.includes("unknown agent"),
  "unknown agent refused by name");

const shown = [
  "$ boc agents", list.out.trimEnd(), "",
  "$ boc agents show reviewer", show.out.trimEnd(), "",
  "$ boc chat --agent reviewer --dry-run openrouter some/model \"review this\"",
  dry.out.trimEnd(), "",
  "$ boc chat --agent nope --dry-run openrouter some/model \"review this\"",
  unknown.out.trimEnd(),
].join("\n").split(fixture).join("<fixture>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:14px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Custom Markdown agents (boc agents / boc chat --agent)</h1>
<p>Real CLI output against a throwaway fixture. The agent prompt joins the turn only, never stored; its permission: map overlays the persisted gate, tighten-only for a project agent.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "agents.html");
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

const out = join(root, "docs", "screenshots", "agents.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (" + size + " bytes)");
console.log("ok   docs/screenshots/agents.png (" + Math.round(size / 1024) + " KiB)");
