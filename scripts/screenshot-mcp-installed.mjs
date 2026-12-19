#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-installed.png (DEMO scene,
 * labelled in-app, round 253 desktop installed MCP, round 255 custom OAuth card, round 261 disabled/oauth:false + codemode/pool notes, round 262 OAuth sign-in field notes).
 * Assertions run before anything is rendered: the installed non-catalog DEMO card is connected (simulated), its source badge + permission gating are stated, a custom OAuth card offers browser sign-in (not signed in), a legacy-SSE entry names its problem, DEMO honesty labelled.
 * Usage: node scripts/screenshot-mcp-installed.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-installed-shot-"));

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

const assert = (cond, msg) => { if (!cond) { console.error("assert failed: " + msg); process.exit(1); } };
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=mcp-installed";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("acme-notes"), "installed server stated");
assert(dom.includes("global (opencode)"), "source stated");
assert(dom.includes("not a catalog entry"), "not-catalog stated");
assert(dom.includes("Connected (DEMO, simulated)"), "connected stated");
assert(dom.includes("demo_tool"), "tools stated");
assert(dom.includes("permission-gated"), "gating stated");
assert(dom.includes("acme-docs"), "oauth server stated");
assert(dom.includes("not signed in"), "oauth not signed in stated");
assert(dom.includes("Sign in &amp; connect"), "oauth sign-in offered");
assert(dom.includes("browser OAuth sign-in"), "oauth browser stated");
assert(dom.includes("legacy SSE transport is not supported"), "problem stated");
assert(dom.includes("acme-off"), "disabled server stated");
assert(dom.includes("OAuth off"), "oauth off stated");
assert(dom.includes("codemode:true is not applied"), "codemode note stated");
assert(dom.includes("pool:true is not applied"), "pool note stated");
assert(dom.includes("oauth callback_port 19876"), "oauth callback port stated");
assert(dom.includes("oauth client_secret configured (value never shown)"), "oauth client secret stated");
assert(dom.includes("no MCP server was contacted"), "DEMO honesty");
assert(dom.includes("Simulated"), "simulated stated");

const out = join(root, "docs", "screenshots", "mcp-installed.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/mcp-installed.png (" + Math.round(bytes / 1024) + " KiB)");
