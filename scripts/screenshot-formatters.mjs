#!/usr/bin/env node
/* Regenerate docs/screenshots/formatters.png (DEMO scene,
 * labelled in-app, round 222 formatters in Settings →
 * Project context). Assertions run before anything is
 * rendered: enabled-by state, custom + disabled +
 * configured entries, environment key names only, the
 * project tighten-only warning, and DEMO honesty.
 * Usage: node scripts/screenshot-formatters.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-formatters-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=formatters";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("formatters: enabled"), "summary row rendered");
assert(dom.includes("enabled by user"), "enabled-by stated");
assert(dom.includes("formatter: deno-markdown"), "custom formatter listed");
assert(dom.includes("formatter: biome (disabled)"), "project-disabled formatter listed");
assert(dom.includes("formatter: prettier"), "configured built-in listed");
assert(dom.includes("formatter: htmlbeautifier"), "htmlbeautifier listed (round 305)");
assert(dom.includes("stdin/stdout"), "stdin/stdout mode stated (round 305)");
assert(dom.includes("environment keys: DENO_DIR"), "environment key names only");
assert(dom.includes("can only disable (DEMO)"), "project tighten-only warning shown");
assert(dom.includes("formatters on"), "count line states formatters on");
assert(dom.includes("hooks &amp; formatters") || dom.includes("hooks & formatters"),
  "heading names formatters");

const out = join(root, "docs", "screenshots", "formatters.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/formatters.png (" + Math.round(bytes / 1024) + " KiB)");
