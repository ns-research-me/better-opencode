#!/usr/bin/env node
/* Regenerate docs/screenshots/permissions-v2.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 294: the native V2 `permissions` array
 * merges live — global ordered shell rules
 * (ask, git status allow, git push deny), a
 * user subagent deny, and a project array that
 * tightens only (its shell allow cannot erase
 * the global ask; its edit deny applies).
 * Shapes are asserted before rendering.
 * Usage: node scripts/screenshot-permissions-v2.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-perms-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
writeFileSync(join(globalDir, "opencode.json"), JSON.stringify({
  permissions: [
    { action: "shell", resource: "*", effect: "ask" },
    { action: "shell", resource: "git status *", effect: "allow" },
    { action: "shell", resource: "git push *", effect: "deny" },
    { action: "external_directory", resource: "*", effect: "allow" },
  ],
}) + "\n");
writeFileSync(join(fixture, "config", "better-opencode", "config.json"),
  JSON.stringify({ permissions: [
    { action: "subagent", resource: "scout", effect: "deny" },
  ] }) + "\n");
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  permissions: [
    { action: "shell", resource: "*", effect: "allow" },
    { action: "edit", resource: "*", effect: "deny" },
  ],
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
const list = run(["permissions"]).split("\n").filter((line) =>
  line.startsWith("config permission") ||
  line.startsWith("(config layers") ||
  line.includes("external_directory")).join("\n");
show("boc permissions   # config layers only (trimmed)", list);
show("boc permissions check shell git status",
  run(["permissions", "check", "shell", "git", "status"]));
show("boc permissions check shell git push origin",
  run(["permissions", "check", "shell", "git", "push", "origin"]));
show("boc permissions check shell ls   # project allow cannot erase global ask",
  run(["permissions", "check", "shell", "ls"]));
show("boc config get permissions   # action:effect only, resources stay in the file",
  run(["config", "get", "permissions"]));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "global (opencode), permissions",
  "user, permissions",
  "project (opencode.json), permissions",
  "tighten only",
  "external_directory' is not applied",
  "effective with config permission/permissions layers",
  ": allow",
  ": deny",
  ": ask",
  '"task:deny"',
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Native V2 permissions array</h1>
<p>Real CLI output against a throwaway fixture (round 294): global config's ordered permissions array asks for shell, allows git status, denies git push; user config denies the scout subagent; project config's shell allow cannot erase the global ask (tighten only) while its edit deny applies. external_directory warns as not applied instead of silently loosening anything. Resources are never listed.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "permissions-v2.html");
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

const out = join(root, "docs", "screenshots", "permissions-v2.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1400",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/permissions-v2.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
