#!/usr/bin/env node
/* Regenerate docs/screenshots/htmlbeautifier.png
 * from REAL `boc formatters` output against a
 * throwaway fixture (the developer's real
 * config/sessions are never read or written).
 * Round 305: htmlbeautifier is the 26th built-in,
 * .erb, stdin/stdout mode (its only mode), in
 * registered order between standardrb and dart.
 * Usage: node scripts/screenshot-htmlbeautifier.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-htmlbeautifier-shot-"));
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(configDir, { recursive: true });
writeFileSync(join(configDir, "config.json"), JSON.stringify({ formatter: true }));

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: fixture });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}${r.stdout}`);
  return r.stdout;
};

const listing = run(["formatters", "list"]);
const json = JSON.parse(run(["formatters", "list", "--json"]));
const names = json.formatters.map((f) => f.name);
const hb = json.formatters.find((f) => f.name === "htmlbeautifier");

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(json.enabled === true, "formatters enabled by user config");
expect(json.count === 26, "26 built-ins");
expect(hb && hb.mode === "stdin_stdout", "htmlbeautifier stdin_stdout mode");
expect(hb && JSON.stringify(hb.extensions) === JSON.stringify([".erb"]),
  "htmlbeautifier .erb");
expect(hb && hb.program === "htmlbeautifier" && hb.argument_count === 0,
  "no file argument");
const at = names.indexOf("htmlbeautifier");
expect(names[at - 1] === "standardrb" && names[at + 1] === "dart",
  "registered order standardrb < htmlbeautifier < dart");
expect(json.formatters.filter((f) => f.mode === "stdin_stdout").length === 1,
  "only htmlbeautifier is stdin/stdout");
expect(listing.includes("[stdin/stdout]"), "text listing flags the mode");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc formatters list   # user config: { \"formatter\": true }",
  listing.trim(),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>htmlbeautifier — the 26th built-in formatter (stdin/stdout)</h1>
<p>Real CLI output against a throwaway fixture. Round 305: all 26 OpenCode built-ins; htmlbeautifier (.erb, so .html.erb too) filters stdin to stdout with bounded, validated write-back — empty/invalid/oversize output refuses and leaves the file as written.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "htmlbeautifier.html");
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

const png = join(root, "docs", "screenshots", "htmlbeautifier.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,980",
  "--virtual-time-budget=6000", "--screenshot=" + png, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(png).size;
if (size < 10000) throw new Error(png + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/htmlbeautifier.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
