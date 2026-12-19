#!/usr/bin/env node
/* Regenerate docs/screenshots/subagent-depth.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 290: OpenCode's `subagent_depth`
 * merges live; round 293 adds the native V2
 * `experimental.subagent_depth` home — global
 * experimental 2 warns and caps at 1 (nested
 * children not built), user experimental 0
 * wins over a top-level 1, project
 * experimental 1 cannot raise it back, and
 * an @scout turn refuses before storage or
 * provider contact. Shapes are asserted
 * before rendering.
 * Usage: node scripts/screenshot-subagent-depth.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-depth-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
writeFileSync(join(globalDir, "opencode.json"),
  JSON.stringify({ experimental: { subagent_depth: 2 }, model: "inferway/qwen-x" }) + "\n");
writeFileSync(join(repo, "opencode.json"),
  JSON.stringify({ experimental: { subagent_depth: 1 } }) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
};
delete env.OPENCODE_CONFIG;
const run = (args, expectFail = false) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (!expectFail && r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`boc ${args.join(" ")} should have refused`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
writeFileSync(join(fixture, "config", "better-opencode", "config.json"),
  JSON.stringify({ subagent_depth: 1, experimental: { subagent_depth: 0 } }) + "\n");
show("boc config get experimental   # user: top-level 1, experimental 0 wins",
  run(["config", "get", "experimental"]));
const dry = run(["chat", "--dry-run", "--default", "@scout check the parser"]);
/* Keep the preview readable: warnings, the
 * merged-config line and the mention line. */
const dryKept = dry.split("\n").filter((line) =>
  line.startsWith("[merged config warning]") ||
  line.startsWith("merged config:") ||
  line.startsWith("agent mention @scout:") ||
  line.startsWith("dry run")).join("\n");
show("boc chat --dry-run --default \"@scout check the parser\"   # preview (trimmed)",
  dryKept);
show("boc chat --default \"@scout check the parser\"   # real turn: refuses, stores nothing",
  run(["chat", "--default", "@scout check the parser"], true));

const problems = [];
const userConfig = join(fixture, "config", "better-opencode", "config.json");
if (!existsSync(userConfig)) problems.push("user config written");
if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  problems.push("a session store was created by the refused turn");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ['"subagent_depth": 0',
                      "experimental.subagent_depth 2 is not applied beyond 1",
                      "experimental.subagent_depth 1 in project config is ignored",
                      "subagent_depth/experimental.subagent_depth 0 (from user, experimental.subagent_depth) \u2014 no subagent launches",
                      "agent mention @scout: subagent (built-in) \u2014 subagent_depth is 0",
                      "Error: @scout: subagent_depth is 0 (from user, experimental.subagent_depth)"]) {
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
</style><main><h1>Subagent depth (experimental.subagent_depth)</h1>
<p>Real CLI output against a throwaway fixture (rounds 290/293): global config asks for experimental.subagent_depth 2 (warned, capped at 1 — nested children are not built), user config's experimental 0 wins over its top-level 1, and project config trying to raise it back to 1 via the experimental spelling is ignored with a warning. The dry run previews the @scout refusal and the real turn refuses before anything is stored or contacted; no session file is created.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "subagent-depth.html");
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

const out = join(root, "docs", "screenshots", "subagent-depth.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/subagent-depth.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
