#!/usr/bin/env node
/* Regenerate docs/screenshots/air-formatter.png
 * from REAL `boc formatters` output against a
 * throwaway fixture (the developer's real
 * config/sessions are never read or written).
 * Round 307: the built-in `air` formatter runs
 * only when `air --help` identifies it as the R
 * formatter (first line contains `R language`
 * and `formatter`), so Go's same-named tool is
 * skipped. Listing runs no formatter and no
 * probe; the requirement is shown from the real
 * JSON summary. The probe itself is Rust-tested
 * with fake binaries.
 * Usage: node scripts/screenshot-air-formatter.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-air-formatter-shot-"));
const configDir = join(fixture, "config", "better-opencode");
const project = join(fixture, "project");
mkdirSync(configDir, { recursive: true });
mkdirSync(project, { recursive: true });
writeFileSync(join(configDir, "config.json"),
  JSON.stringify({ formatter: true }));

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}${r.stdout}`);
  return r.stdout;
};

const listing = run(["formatters", "list"]);
const json = JSON.parse(run(["formatters", "list", "--json"]));
const air = json.formatters.find((f) => f.name === "air");

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(json.enabled === true, "formatters enabled by user config");
expect(json.count === 26, "26 built-ins");
expect(air && air.builtin === true, "air is a built-in");
expect(air && JSON.stringify(air.extensions) === JSON.stringify([".R"]),
  "air matches .R");
expect(air && air.requirement ===
  "air command identifying as the R formatter",
  "air requirement is self-identification");
expect(air && air.mode === "in_place", "air formats in place");
expect(listing.split("\n").some((l) => l.startsWith("air ")),
  "text listing includes air");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc formatters list --json   # excerpt: the air entry (listing runs no formatter, no probe)",
  JSON.stringify(air, null, 2),
  "",
  "# Before air may format a .R file, `air --help` must identify it as the",
  "# R formatter (first line contains `R language` and `formatter`);",
  "# Go's same-named live-reload tool is skipped and the next match tried.",
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>air formatter — R self-identification</h1>
<p>Real CLI output against a throwaway fixture. Round 307: air runs only when it identifies itself as the R formatter, exactly as OpenCode requires; a same-named other tool is skipped, never invoked as a formatter.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "air-formatter.html");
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

const png = join(root, "docs", "screenshots", "air-formatter.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1080",
  "--virtual-time-budget=6000", "--screenshot=" + png, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(png).size;
if (size < 10000) throw new Error(png + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/air-formatter.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
