#!/usr/bin/env node
/* Regenerate docs/screenshots/agent-default.png (DEMO scene,
 * labelled in-app, round 229 default_agent).
 * Assertions run before anything is rendered: picker
 * Default names the DEMO default_agent (reviewer, from
 * user), explicit Build opts out, and the toast states
 * Plan wins / Build opts out. Nothing runs in DEMO.
 * Usage: node scripts/screenshot-agent-default.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-agent-default-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=agent-default";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes('id="agent-select"'), "agent picker rendered");
assert(dom.includes("Default (reviewer)"), "picker Default names default_agent");
assert(dom.includes('value="build"'), "explicit Build opt-out offered");
assert(dom.includes('value="reviewer"'), "reviewer offered");
assert(!dom.includes('value="scout"'), "subagent agent not offered");
assert(dom.includes("default_agent reviewer (from user)"), "toast names default");
assert(dom.includes("Plan mode wins"), "toast states Plan wins");
assert(dom.includes("Build opts out"), "toast states opt-out");

const out = join(root, "docs", "screenshots", "agent-default.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/agent-default.png (" + Math.round(bytes / 1024) + " KiB)");
