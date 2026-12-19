#!/usr/bin/env node
/* Regenerate docs/screenshots/v2-precedence.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 296: valid native V2 spellings win over
 * v1 aliases — "agents" over "agent" (invalid
 * V2 falls back), deprecated "mode" loads as
 * primary, frontmatter `disabled: true` beats
 * `disable: false`, "commands" over "command".
 * Shapes are asserted before rendering.
 * Usage: node scripts/screenshot-v2-precedence.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-v2prec-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(join(repo, ".opencode", "agents"), { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  agent: {
    reviewer: { description: "V1 reviewer", prompt: "Old." },
    fallback: { description: "V1 fallback", prompt: "Old." },
  },
  agents: {
    reviewer: { description: "V2 reviewer", system: "New.",
      disabled: false, disable: true },
    fallback: { system: "No description" },
  },
  mode: {
    legacy: { description: "Legacy primary", mode: "subagent",
      prompt: "Legacy." },
  },
  command: { test: { template: "V1 test" } },
  commands: { test: { template: "V2 test $ARGUMENTS", agent: "build" } },
}) + "\n");
writeFileSync(join(repo, ".opencode", "agents", "off.md"),
  "---\ndescription: Turned off in V2\ndisable: false\n" +
  "disabled: true\nmaxSteps: 7\n---\nDo not run.\n");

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
const agents = run(["agents"]).split("\n")
  .filter((line) => /^(fallback|legacy|off|reviewer)\s/.test(line) ||
    line.includes("warning:"))
  .join("\n");
show("boc agents   # V2 agents wins, invalid V2 falls back, mode=primary, off disabled",
  agents);
show("boc commands list", run(["commands", "list"]));
show("boc commands expand /test x.rs", run(["commands", "expand", "/test", "x.rs"]));

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "V2 reviewer",
  'defined in "agents" and "agent"; the "agents" entry wins',
  "V1 fallback",
  'defined in "agents" and "agent"; the "agent" entry wins',
  "Legacy primary",
  'deprecated "mode" map; loaded as a primary agent',
  "Turned off in V2 [disabled]",
  "both disable and disabled given; disabled wins",
  'defined in both "commands" and "command"; the "commands" entry wins',
  "V2 test x.rs",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("V1 reviewer") || shown.includes("V1 test")) {
  console.error("v1 entry leaked over valid V2 -- refusing to render");
  console.error(shown);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Native V2 precedence — agents / commands</h1>
<p>Real CLI output against a throwaway fixture (round 296): a valid native V2 "agents" entry wins over "agent" (reviewer, system/disabled fields included), an invalid V2 entry falls back to the v1 one (fallback), the deprecated "mode" map loads as a primary agent (legacy), frontmatter disabled:true beats disable:false (off), and "commands" wins over "command" (/test expands the V2 template).</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "v2-precedence.html");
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

const out = join(root, "docs", "screenshots", "v2-precedence.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1000",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/v2-precedence.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
