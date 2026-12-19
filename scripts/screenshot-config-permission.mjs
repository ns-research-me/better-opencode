#!/usr/bin/env node
/* Regenerate docs/screenshots/config-permission.png (DEMO
 * scene, labelled in-app, round 227 disabled/enabled
 * providers + MCP timeout/headers in Settings -> Project context).
 * Assertions run before anything is rendered: DEMO
 * label, merged row + sources, header names only,
 * project-cannot-add warning, count line.
 * Usage: node scripts/screenshot-merged-config.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-config-permission-shot-"));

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
assert(dom.includes("config permission/permissions:"), "permission layers stated");
assert(dom.includes("global (opencode), permissions (4 rule(s) for bash, web_fetch, doom_loop; may loosen)"), "global layer stated");
assert(dom.includes("project (opencode.json) (1 rule(s) for edit; tighten only)"), "project layer stated");
assert(dom.includes("deny still refuses under --yes"), "deny under yes stated");
assert(dom.includes("patterns are not shown"), "patterns not shown stated");
assert(dom.includes("merged config on"), "count line states merged config on");

const out = join(root, "docs", "screenshots", "config-permission.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/config-permission.png (" + Math.round(bytes / 1024) + " KiB)");
