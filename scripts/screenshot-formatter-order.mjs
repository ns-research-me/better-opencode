#!/usr/bin/env node
/* Regenerate docs/screenshots/formatter-order.png
 * from REAL `boc formatters` output against a
 * throwaway fixture (the developer's real
 * config/sessions are never read or written).
 * Round 306: custom formatters match in
 * config-object order — global lists zeta-fmt
 * before alpha-fmt (reverse alphabetical), the
 * user layer appends mid-fmt, and the project
 * layer only disables alpha-fmt in place.
 * Usage: node scripts/screenshot-formatter-order.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-formatter-order-shot-"));
const globalDir = join(fixture, ".config", "opencode");
const configDir = join(fixture, "config", "better-opencode");
const project = join(fixture, "project");
mkdirSync(globalDir, { recursive: true });
mkdirSync(configDir, { recursive: true });
mkdirSync(project, { recursive: true });
/* Written as text, not JSON.stringify of an object
 * literal sorted by a tool: zeta really is first. */
writeFileSync(join(globalDir, "opencode.jsonc"), `{
  // zeta is tried before alpha for .xyz files
  "formatter": {
    "zeta-fmt": { "command": ["zeta", "$FILE"], "extensions": [".xyz"] },
    "alpha-fmt": { "command": ["alpha", "$FILE"], "extensions": [".xyz"] }
  }
}
`);
writeFileSync(join(configDir, "config.json"),
  JSON.stringify({ formatter: { "mid-fmt": { command: ["mid", "$FILE"], extensions: [".xyz"] } } }));
writeFileSync(join(project, "opencode.json"),
  JSON.stringify({ formatter: { "alpha-fmt": { disabled: true } } }));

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
const customs = json.formatters.filter((f) => !f.builtin).map((f) => f.name);
const alpha = json.formatters.find((f) => f.name === "alpha-fmt");

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(json.enabled === true, "formatters enabled by trusted config");
expect(json.count === 29, "26 built-ins + 3 customs");
expect(JSON.stringify(customs) === JSON.stringify(["zeta-fmt", "alpha-fmt", "mid-fmt"]),
  "customs in config-object order, user layer appended");
expect(alpha && alpha.disabled === true, "project disabled alpha-fmt in place");
const lines = listing.trim().split("\n");
const at = (name) => lines.findIndex((l) => l.startsWith(name));
expect(at("zeta-fmt") !== -1 && at("zeta-fmt") < at("alpha-fmt") && at("alpha-fmt") < at("mid-fmt"),
  "text listing in matching order");
expect(listing.includes("[disabled]"), "alpha-fmt flagged disabled");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc formatters list   # global: zeta-fmt then alpha-fmt; user adds mid-fmt; project disables alpha-fmt",
  listing.trim(),
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Custom formatters — config-object order</h1>
<p>Real CLI output against a throwaway fixture. Round 306: custom entries match in the order the config object lists them (zeta-fmt before alpha-fmt, not name order), later trusted layers append, redefining keeps its place, and project config still only disables.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "formatter-order.html");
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

const png = join(root, "docs", "screenshots", "formatter-order.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1080",
  "--virtual-time-budget=6000", "--screenshot=" + png, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(png).size;
if (size < 10000) throw new Error(png + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/formatter-order.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
