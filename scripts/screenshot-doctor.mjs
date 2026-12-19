#!/usr/bin/env node
/* Regenerate docs/screenshots/doctor.png from REAL `boc doctor`
 * output against a throwaway fixture config/project (not DEMO UI
 * data, and not the developer's real config: XDG_CONFIG_HOME points
 * at the fixture, and the fixture API key is a dummy whose absence
 * from the output is asserted before anything is rendered).
 * Usage: node scripts/screenshot-doctor.mjs
 * Builds the CLI first if target/debug/boc is missing. */
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-doctor-shot-"));
const configHome = join(fixture, "config");
const configDir = join(configHome, "better-opencode");
const project = join(fixture, "project");
mkdirSync(join(project, ".boc"), { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(configDir, "config.json"),
  '{"providers":[{"id":"inferway"}],' +
  '"default_model":"inferway/qwen/qwen4-35b-a3b-uncensored"}\n');
writeFileSync(join(configDir, "mcp.json"),
  '{"mcpServers":{"filesystem":{"type":"stdio","command":"npx"}}}\n');
writeFileSync(join(project, "AGENTS.md"), "# fixture project\n");
writeFileSync(join(project, ".boc", "hooks.json"), "{}\n");

const DUMMY_KEY = "fixture-not-a-real-key";
const output = execFileSync(boc, ["doctor", project], {
  encoding: "utf8",
  env: { ...process.env, XDG_CONFIG_HOME: configHome, INFERWAY_API_KEY: DUMMY_KEY },
});
if (output.includes(DUMMY_KEY)) {
  console.error("doctor output leaked the fixture key -- refusing to render");
  process.exit(1);
}
// Fixture paths are noise in a screenshot; label them for what they are.
const shown = output.split(fixture).join("<fixture>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>$ boc doctor</h1>
<p>Real CLI output against a throwaway fixture config/project. Key presence only; no values shown.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "doctor.html");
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

const out = join(root, "docs", "screenshots", "doctor.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (" + size + " bytes)");
console.log("ok   docs/screenshots/doctor.png (" + Math.round(size / 1024) + " KiB)");
