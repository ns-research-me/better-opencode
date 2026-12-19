#!/usr/bin/env node
/* Regenerate docs/screenshots/mcp-subscribe.png (DEMO scene,
 * labelled in-app, rounds 252/254 desktop MCP subscribe).
 * Assertions run before anything is rendered: the connected DEMO card watches the listed resource, a simulated watched update is on the card, delivery + CLI typed-URI route stated, DEMO honesty labelled.
 * Usage: node scripts/screenshot-mcp-subscribe.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const fixture = mkdtempSync(join(tmpdir(), "boc-mcp-subscribe-shot-"));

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
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=mcp-subscribe";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("resources.subscribe"), "capability stated");
assert(dom.includes("Resource subscriptions are advertised"), "card note stated");
assert(dom.includes("boc mcp subscribe"), "cli verb stated");
assert(dom.includes("memo://parser-notes"), "uri stated");
assert(dom.includes("notifications/resources/updated"), "notification stated");
assert(dom.includes("watching"), "watching stated");
assert(dom.includes("Unsubscribe"), "unsubscribe offered");
assert(dom.includes("watched resource updated"), "watched update stated");
assert(dom.includes("typed URI"), "typed uri route stated");
assert(dom.includes("idle GET stream"), "http idle stream stated");
assert(dom.includes("Last-Event-ID"), "reconnect resumability stated");
assert(dom.includes("bounded reconnect"), "bounded reconnect stated");
assert(dom.includes("no MCP server was contacted"), "DEMO honesty");
assert(dom.includes("Simulated"), "simulated stated");
assert(dom.includes("/notify mcp on"), "os notification opt-in stated");
assert(dom.includes("at most one per 30 seconds"), "os notification coalesce stated");

const out = join(root, "docs", "screenshots", "mcp-subscribe.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/mcp-subscribe.png (" + Math.round(bytes / 1024) + " KiB)");
