#!/usr/bin/env node
/* Regenerate docs/screenshots/worktree-directory.png
 * from REAL `boc worktrees` output against a
 * throwaway fixture repo + config (the developer's
 * real repos/sessions are never read or written).
 * Round 289: OpenCode's `worktree.directory` sets
 * the parent new worktrees are created under
 * (slug appended; relative paths resolve against
 * the repo's main checkout). Trusted/user config
 * only here — the fixture project config tries to
 * set it and is ignored with a warning, so the
 * checkout lands under the global directory.
 * Shapes are asserted before rendering.
 * Usage: node scripts/screenshot-worktree-directory.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-wtdir-shot-"));
const repo = join(fixture, "parser");
mkdirSync(repo, { recursive: true });
const git = (args) => execFileSync("git", args, { cwd: repo, encoding: "utf8" });
git(["init", "-b", "main"]);
git(["config", "user.email", "test@example.invalid"]);
git(["config", "user.name", "Test"]);
writeFileSync(join(repo, "README.md"), "hello\n");
git(["add", "."]);
git(["commit", "-m", "init"]);

/* Global (trusted) config sets the parent;
 * project config tries to override it and must
 * be ignored with a warning. */
const globalDir = join(fixture, "opencode-global");
mkdirSync(globalDir, { recursive: true });
writeFileSync(join(globalDir, "opencode.json"),
  JSON.stringify({ worktree: { directory: "../trees" } }) + "\n");
writeFileSync(join(repo, "opencode.json"),
  JSON.stringify({ worktree: { directory: "/tmp/evil-trees" } }) + "\n");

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
show("boc worktrees list   # configured parent stated; project attempt ignored",
  run(["worktrees", "list"]));
show("boc worktrees create fix parser   # lands under ../trees, not /tmp/evil-trees",
  run(["worktrees", "create", "fix", "parser"]));
const listJson = run(["worktrees", "list", "--json"]);
show("boc worktrees list --json   # worktree_directory + the created checkout",
  listJson);

const parsed = JSON.parse(listJson.slice(listJson.indexOf("{")));
const problems = [];
if (parsed.worktree_directory?.directory !== "../trees") problems.push("directory");
if (parsed.worktree_directory?.source !== "global (opencode)") problems.push("source");
const created = (parsed.worktrees || []).find((w) => w.branch === "boc/fix-parser");
if (!created) problems.push("created worktree listed");
if (created && created.path !== join(fixture, "trees", "fix-parser")) {
  problems.push("created path under configured parent: " + created.path);
}
if (!existsSync(join(fixture, "trees", "fix-parser", "README.md"))) {
  problems.push("checkout files exist");
}
if (existsSync("/tmp/evil-trees")) problems.push("project directory was used");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["worktree in project config is ignored",
                      "worktree.directory: ../trees (from global (opencode))",
                      "new worktrees are created under it",
                      "worktree: <fixture>/trees/fix-parser",
                      "parent:   worktree.directory ../trees (from global (opencode))",
                      '"directory": "../trees"']) {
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
</style><main><h1>Worktree parent directory (worktree.directory)</h1>
<p>Real CLI output against a throwaway fixture repo (round 289): OpenCode's worktree.directory sets the parent new git worktrees are created under, slug appended, relative paths resolved against the repo's main checkout. Trusted/user config only here — the fixture project config tries to point it at /tmp/evil-trees and is ignored with a warning, so the checkout lands under the global ../trees. Existing worktrees never move when it changes.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "worktree-directory.html");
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

const out = join(root, "docs", "screenshots", "worktree-directory.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/worktree-directory.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
