#!/usr/bin/env node
/* Regenerate docs/screenshots/agent-mention.png (DEMO scene,
 * labelled in-app, round 220 @agent invocation).
 * Assertions run before anything is rendered: the sent
 * @scout message carries its outcome chips, the @ menu
 * offers agents first, and DEMO honesty is labelled.
 * Usage: node scripts/screenshot-agent-mention.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-agent-mention-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=agent-mention";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("@scout check @src/main.rs"), "mentioned message rendered");
assert(dom.includes("subagent report included"), "agent outcome chip");
assert(dom.includes("DEMO: simulated subagent"), "chip DEMO honesty");
assert(dom.includes("mention-kind"), "agent kind label in menu");
assert(dom.includes("External research subagent (DEMO)"), "scout in menu, labelled");
assert(!dom.includes("@reviewer"), "primary agent not in mention menu");
assert(!dom.includes("@off"), "disabled agent not in mention menu");
assert(dom.includes("simulated — no prompt ran"), "assistant DEMO honesty");

const out = join(root, "docs", "screenshots", "agent-mention.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/agent-mention.png (" + Math.round(bytes / 1024) + " KiB)");
