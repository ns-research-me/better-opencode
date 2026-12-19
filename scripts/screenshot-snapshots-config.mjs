#!/usr/bin/env node
/* Regenerate docs/screenshots/snapshots-config.png
 * (DEMO scene, labelled in-app, round 234 snapshots
 * settings in Settings -> Project
 * context, merged-config scene).
 * Assertions run before anything is rendered: DEMO
 * label, configured file + layer, instructions
 * layers, project confinement, URL entries not
 * fetched.
 * Usage: node scripts/screenshot-snapshots-config.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-snapshots-config-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=merged-config";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("merged config: inferway/qwen/qwen4-35b-a3b-uncensored"), "merged row names default");
assert(dom.includes("default from global (opencode)"), "default source stated");
assert(dom.includes("trusted providers: acme (global (opencode)"), "trusted provider stated");
assert(dom.includes("headers X-Team, X-Token"), "header names only");
assert(dom.includes("trusted MCP: docs (global (opencode)"), "trusted MCP stated");
assert(dom.includes("project config cannot add them"), "project limit stated");
assert(dom.includes("provider/mcp/model in project config are ignored (DEMO)"), "project warning DEMO honesty");
assert(dom.includes("merged config on"), "count line states merged config on");
assert(dom.includes("configured instructions"), "configured file listed");
assert(dom.includes("from project (opencode.json)"), "configured source stated");
assert(dom.includes("instructions: global (opencode) [~/rules/global.md]"), "instructions layers stated");
assert(dom.includes("relative project paths only"), "project confinement stated");
assert(dom.includes("URL entries are not fetched"), "url entries not fetched stated");
assert(dom.includes("compaction: auto true (from global (opencode))"), "compaction auto stated");
assert(dom.includes("prune true (from user)"), "compaction prune stated");
assert(dom.includes("buffer 12.5% (from global (opencode))"), "compaction buffer stated");
assert(dom.includes("keep.tokens 15000 (from user)"), "compaction keep tokens stated");
assert(dom.includes("project config cannot set compaction"), "project compaction limit stated");
assert(dom.includes("snapshots: off (from user)"), "snapshots off stated");
assert(dom.includes("new edits are not captured for undo"), "capture consequence stated");
assert(dom.includes("project config cannot set snapshots"), "project snapshots limit stated");

const out = join(root, "docs", "screenshots", "snapshots-config.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/snapshots-config.png (" + Math.round(bytes / 1024) + " KiB)");
