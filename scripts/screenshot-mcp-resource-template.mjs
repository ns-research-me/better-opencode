#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-resource-template.png (DEMO scene,
 * labelled in-app, round 249 MCP resource template expansion).
 * Assertions run before anything is rendered: the @ menu lists the DEMO MCP resource and its template and DEMO honesty is labelled.
 * Usage: node scripts/screenshot-mcp-resource-template.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-template-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=mcp-resource-attach";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("@filesystem:memo://parser-notes"), "mcp resource mention item");
assert(dom.includes("MCP resource"), "mcp resource kind stated");
assert(dom.includes("Parser notes"), "mcp resource name stated");
assert(dom.includes("fetches resources/read"), "fetch stated");
assert(dom.includes("stored message stays exactly as typed"), "stored-as-typed stated");
assert(dom.includes("@filesystem:memo://{id}"), "mcp resource template mention item");
assert(dom.includes("MCP resource template"), "template kind stated");
assert(dom.includes("Memo by id"), "template name stated");
assert(dom.includes("fill in {id}"), "fill-in stated");
assert(dom.includes("@filesystem:memo://two"), "expanded template mention");
assert(dom.includes("expands its listed resource template"), "expansion stated");
assert(dom.includes("Simulated"), "DEMO honesty");

const out = join(root, "docs", "screenshots", "mcp-resource-template.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/mcp-resource-template.png (" + Math.round(bytes / 1024) + " KiB)");
