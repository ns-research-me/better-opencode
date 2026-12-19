#!/usr/bin/env node
/* Regenerate docs/screenshots/task-subagent-type.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 351: the `task` tool takes OpenCode's
 * `subagent_type` spelling of `agent`, and the
 * permission resource is the subagent type —
 * a global `permission.task` map allowing every
 * type except a denied `general` is shown
 * through `boc permissions check task <type>`.
 * `background: true` and non-empty
 * `session_id`/`task_id` continuations refuse
 * in the tool (unit-tested; no CLI surface).
 * Usage: node scripts/screenshot-task-subagent-type.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  const cargo = join(homedir(), ".cargo", "bin", "cargo");
  execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
    { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-task-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
writeFileSync(join(globalDir, "opencode.json"), JSON.stringify({
  permission: { task: { "*": "allow", general: "deny" } },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
};
delete env.OPENCODE_CONFIG;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("cat <global>/opencode.json   # permission.task: allow every type except general",
  '{ "permission": { "task": { "*": "allow", "general": "deny" } } }');
show("boc permissions check task general   # the type is the resource, never the description",
  run(["permissions", "check", "task", "general"]));
show("boc permissions check task explore",
  run(["permissions", "check", "task", "explore"]));
show("boc permissions check task task   # generic delegation names itself task",
  run(["permissions", "check", "task", "task"]));
show("boc permissions check subagent general   # V2 action name, same gate",
  run(["permissions", "check", "subagent", "general"]));

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  '"general": "deny"',
  "effective with config permission/permissions layers (global (opencode)): deny",
  "effective with config permission/permissions layers (global (opencode)): allow",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes(fixture)) {
  console.error("fixture path echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Task subagent_type and permission resource</h1>
<p>Real CLI output against a throwaway fixture config (round 351): the task tool accepts OpenCode's subagent_type spelling of agent (both together must agree), and its permission resource is the subagent type — a benign description cannot smuggle a denied general delegation past a permission.task pattern rule. Background children and session_id/task_id continuations refuse by name in the tool, never silently reshaped. Nothing external was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const htmlPage = join(fixture, "task-subagent-type.html");
writeFileSync(htmlPage, html);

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

const out = join(root, "docs", "screenshots", "task-subagent-type.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,900",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + htmlPage,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/task-subagent-type.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
