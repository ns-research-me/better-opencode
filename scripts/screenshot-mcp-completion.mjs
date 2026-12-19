#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-completion.png (DEMO scene,
 * labelled in-app, round 250 MCP argument completion).
 * Assertions run before anything is rendered: the completion menu lists DEMO suggestions for the prompt argument being typed and DEMO honesty is labelled.
 * Usage: node scripts/screenshot-mcp-completion.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-completion-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=mcp-completion";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("performance"), "mcp completion suggestion");
assert(dom.includes("perf-tests"), "mcp completion second suggestion");
assert(dom.includes("MCP completion"), "mcp completion kind stated");
assert(dom.includes("filesystem prompt summarize"), "mcp completion ref stated");
assert(dom.includes("focus"), "mcp completion argument stated");
assert(dom.includes("only fills the composer"), "fill-only stated");
assert(dom.includes("no MCP server was contacted"), "DEMO honesty");
assert(dom.includes("Simulated"), "simulated stated");

const out = join(root, "docs", "screenshots", "mcp-completion.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/mcp-completion.png (" + Math.round(bytes / 1024) + " KiB)");
