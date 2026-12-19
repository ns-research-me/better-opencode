#!/usr/bin/env node
/* Regenerate docs/screenshots/merged-config.png (DEMO
 * scene, labelled in-app, round 226 merged trusted
 * OpenCode config in Settings -> Project context).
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
const fixture = mkdtempSync(join(tmpdir(), "boc-merged-config-shot-"));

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
assert(dom.includes("body metadata, provider"), "round 311 body field names only");
assert(dom.includes("reasoningEffort medium"), "round 320 provider reasoning effort");
assert(dom.includes("reasoningEffort high"), "round 320 model reasoning effort");
assert(dom.includes("textVerbosity high"), "round 321 provider text verbosity");
assert(dom.includes("textVerbosity low"), "round 321 model text verbosity");
assert(dom.includes("parallelToolCalls true"), "round 330 provider parallel tool calls");
assert(dom.includes("parallelToolCalls false"), "round 330 model parallel tool calls");
assert(dom.includes("responseFormat text"), "round 338 provider response format");
assert(dom.includes("toolChoice none"), "round 338 provider tool choice");
assert(dom.includes("responseFormat json_schema; toolChoice tool"), "round 339/340 model json_schema/specific-tool wins in metadata");
assert(dom.includes("transport http"), "round 324 provider transport");
assert(dom.includes("cache warming enabled (not applied"), "round 326 provider warming parked");
assert(dom.includes("warming: enabled (not applied"), "round 326 top-level warming parked");
assert(dom.includes("trusted MCP: docs (global (opencode)"), "trusted MCP stated");
assert(dom.includes("project config cannot add them"), "project limit stated");
assert(dom.includes("provider/mcp/model in project config are ignored (DEMO)"), "project warning DEMO honesty");
assert(dom.includes("merged config on"), "count line states merged config on");
assert(dom.includes("mcp.timeout: startup 45000ms"), "mcp timeout defaults stated");
assert(dom.includes("project config cannot set MCP timeouts"), "project mcp timeout limit stated");
assert(dom.includes("skills: global (opencode) [~/shared/opencode-skills]"), "skills layers stated");
assert(dom.includes("opencode-skills/teams/team-review/SKILL.md"), "nested grouping skill path stated");
assert(dom.includes("explicit entries outrank discovered sources"), "skills precedence stated");
assert(dom.includes("URL catalogs are not fetched"), "skills url limit stated");

const out = join(root, "docs", "screenshots", "merged-config.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile-shot"),
  "--window-size=1280,820",
  "--virtual-time-budget=6000", "--screenshot=" + out, sceneUrl,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const bytes = statSync(out).size;
if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
console.log("ok   docs/screenshots/merged-config.png (" + Math.round(bytes / 1024) + " KiB)");
