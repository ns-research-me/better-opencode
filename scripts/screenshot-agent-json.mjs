#!/usr/bin/env node
/* Regenerate docs/screenshots/agent-json.png (DEMO scene,
 * labelled in-app, round 221 JSON-config agent + colour dot).
 * Assertions run before anything is rendered: the picker
 * offers the usable DEMO agents, subagent/disabled agents
 * stay out, the toast states what applies, the DEMO
 * honesty line, and the visible model-picker switch.
 * Usage: node scripts/screenshot-agent-json.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-agent-json-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=agent-json";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes('id="agent-select"'), "agent picker rendered");
assert(dom.includes('value="reviewer"'), "reviewer offered");
assert(dom.includes('value="docs-writer"'), "docs-writer offered");
assert(!dom.includes('value="scout"'), "subagent agent not offered");
assert(!dom.includes('value="off"'), "disabled agent not offered");
assert(dom.includes("Agent: reviewer"), "toast names the agent");
assert(dom.includes("mock agent, nothing runs"), "toast states DEMO honesty");
assert(dom.includes("Model picker switched"), "toast states model switch");
assert(dom.includes("missing tests (DEMO)"), "description labelled DEMO");
assert(dom.includes('id="agent-color-dot"'), "colour dot rendered");
assert(dom.includes("background: rgb(232, 179, 75)"), "colour dot painted");
assert(dom.includes("project (opencode.json)"), "JSON source named in toast");
assert(dom.includes("reviewer colour: #e8b34b"), "colour title");
assert(dom.includes("@scout"), "global JSON scout in @ menu");
assert(dom.includes("External research subagent (DEMO)"), "scout labelled DEMO");

const out = join(root, "docs", "screenshots", "agent-json.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/agent-json.png (" + Math.round(bytes / 1024) + " KiB)");
