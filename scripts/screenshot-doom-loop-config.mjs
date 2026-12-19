#!/usr/bin/env node
/* Regenerate docs/screenshots/doom-loop-config.png
 * (DEMO scene, labelled in-app, round 241
 * doom_loop guard in Settings -> Project
 * context, config-permission scene).
 * Assertions run before anything is rendered:
 * DEMO label, permission layers incl. doom_loop,
 * guard + project-limit statements.
 * Usage: node scripts/screenshot-doom-loop-config.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-doom-loop-config-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=config-permission";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("merged config: inferway/qwen/qwen4-35b-a3b-uncensored"), "merged row names default");
assert(dom.includes("config permission:"), "permission layers stated");
assert(dom.includes("global (opencode) (4 rule(s) for bash, web_fetch, doom_loop; may loosen)"), "global layer stated");
assert(dom.includes("project (opencode.json) (1 rule(s) for edit; tighten only)"), "project layer stated");
assert(dom.includes("deny still refuses under --yes"), "deny under yes stated");
assert(dom.includes("patterns are not shown"), "patterns not shown stated");
assert(dom.includes("merged config on"), "count line states merged config on");
assert(dom.includes("doom_loop gates a third identical tool call (default ask)"), "doom_loop guard stated");
assert(dom.includes("a project allow cannot switch it off"), "doom_loop project limit stated");

const out = join(root, "docs", "screenshots", "doom-loop-config.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/doom-loop-config.png (" + Math.round(bytes / 1024) + " KiB)");
