#!/usr/bin/env node
/* Regenerate docs/screenshots/agent-permissions.png from
 * REAL `boc` output against a throwaway fixture (round
 * 217 per-agent permission:/tools: maps): `boc agents`
 * lists a project reviewer with its rule count
 * (tighten-only) and disabled tool; `boc agents show`
 * prints the maps; `boc chat --agent reviewer
 * --dry-run …` previews the overlay and contacts/
 * creates nothing; `--tools write_file` beside the
 * agent that disables it refuses by name. Assertions
 * run before anything is rendered; the fixture
 * config/project are throwaway (XDG_CONFIG_HOME
 * points inside it) and no endpoint or key is
 * involved.
 * Usage: node scripts/screenshot-agent-permissions.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-agent-perms-shot-"));
const project = join(fixture, "project");
const xdg = join(fixture, "xdg");
mkdirSync(join(project, ".opencode", "agents"), { recursive: true });
mkdirSync(xdg, { recursive: true });
writeFileSync(join(project, ".opencode", "agents", "reviewer.md"),
  "---\n" +
  "description: Reviews code, never edits\n" +
  "permission:\n" +
  "  edit: deny\n" +
  "  bash:\n" +
  "    \"*\": deny\n" +
  "    \"git status*\": ask\n" +
  "tools:\n" +
  "  write: false\n" +
  "---\n" +
  "Review carefully. Report findings, do not edit.\n");

const env = { ...process.env, XDG_CONFIG_HOME: xdg };
const run = (args) => {
  const r = spawnSync(boc, args, { cwd: project, env, encoding: "utf8" });
  return { status: r.status, out: (r.stdout || "") + (r.stderr || "") };
};
const list = run(["agents"]);
const listJson = run(["agents", "--json"]);
const show = run(["agents", "show", "reviewer"]);
const dry = run(["chat", "--agent", "reviewer", "--dry-run",
  "openrouter", "some/model", "review this"]);
const conflict = run(["chat", "--agent", "reviewer", "--tools", "write_file",
  "--dry-run", "openrouter", "some/model", "review this"]);

const assert = (cond, msg) => { if (!cond) { console.error("assert failed: " + msg); process.exit(1); } };
assert(list.status === 0 && list.out.includes("reviewer"), "agents lists reviewer");
assert(list.out.includes("permissions: 3 rule(s) (tighten-only); tools disabled: write_file"),
  "list shows rule count, tighten-only, disabled tool");
assert(!list.out.includes("not applied yet"), "no stale not-applied warning");
assert(!list.out.includes("Report findings"), "list omits prompt body");
assert(listJson.status === 0 && !listJson.out.includes("git status"),
  "list JSON omits permission patterns");
assert(show.status === 0 && show.out.includes("edit: deny")
  && show.out.includes("write_file: false"), "show prints the maps");
assert(dry.status === 0
  && dry.out.includes("agent permissions: 3 rule(s) from agent reviewer (tighten-only)"),
  "dry-run previews the overlay");
assert(dry.out.includes("agent disables write_file"),
  "dry-run tools line names the agent-disabled tool");
assert(!existsSync(join(xdg, "better-opencode", "sessions.db")),
  "dry-run created no session");
assert(conflict.status !== 0 && conflict.out.includes("disables"),
  "--tools naming a disabled tool refuses by name");

const shown = [
  "$ boc agents", list.out.trimEnd(), "",
  "$ boc agents show reviewer", show.out.trimEnd(), "",
  "$ boc chat --agent reviewer --dry-run openrouter some/model \"review this\"",
  dry.out.trimEnd(), "",
  "$ boc chat --agent reviewer --tools write_file --dry-run openrouter some/model \"review this\"",
  conflict.out.trimEnd(),
].join("\n").split(fixture).join("<fixture>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:14px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Per-agent permission: / tools: maps (boc chat --agent)</h1>
<p>Real CLI output against a throwaway fixture. A project agent may only tighten the persisted permission gate; tools: false removes the tool from the turn.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "agent-permissions.html");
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

const out = join(root, "docs", "screenshots", "agent-permissions.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (" + size + " bytes)");
console.log("ok   docs/screenshots/agent-permissions.png (" + Math.round(size / 1024) + " KiB)");
