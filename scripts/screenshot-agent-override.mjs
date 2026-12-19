#!/usr/bin/env node
/* Regenerate docs/screenshots/agent-override.png (DEMO scene,
 * labelled in-app, round 225 built-in agent
 * overrides). Assertions run before anything is
 * rendered: DEMO label, picker Default naming the
 * build override, toast naming build+plan
 * overrides, @task override in the mention menu,
 * no build/plan picker entries.
 * Usage: node scripts/screenshot-agent-override.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-agent-override-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=agent-override";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("Default (build override)"), "picker Default names build override");
assert(dom.includes("build override (project (opencode.json))"), "toast states build override");
assert(dom.includes("plan override (user)"), "toast states plan override");
assert(dom.includes("@task"), "task override in mention menu");
assert(dom.includes("Global task override: terse read-only reports (DEMO)"), "task override DEMO honesty");
assert(!dom.includes(">build</option>"), "build override not a picker entry");
assert(!dom.includes(">plan</option>"), "plan override not a picker entry");

const out = join(root, "docs", "screenshots", "agent-override.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/agent-override.png (" + Math.round(bytes / 1024) + " KiB)");
