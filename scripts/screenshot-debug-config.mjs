#!/usr/bin/env node
/* Regenerate docs/screenshots/debug-config.png from REAL
 * `boc debug config` / `boc debug agent` output against a
 * throwaway fixture (nothing contacted, nothing created).
 * Round 367: OpenCode documents `debug config` (show the
 * resolved configuration) and `debug agent <name>` (show a
 * loaded agent's configuration). Here the resolved view is
 * the native inspection plus the labels-only merged summary
 * — the fixture carries a literal API key and a project
 * provider entry, and neither secret nor the project
 * provider may appear; the project permission layer shows
 * tighten-only. `--tool` manual execution and `heap-dump`
 * refuse by name.
 * Asserts: resolved lines + sources, secret absence in text
 * and JSON, project-provider-ignored warning, agent view,
 * refusals, and no sessions.db created.
 * Usage: node scripts/screenshot-debug-config.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
const cargo = process.env.CARGO || join(homedir(), ".cargo", "bin", "cargo");
execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
  { cwd: root, stdio: "inherit" });

const fixture = mkdtempSync(join(tmpdir(), "boc-debugconfig-shot-"));
const home = join(fixture, "home");
const cfg = join(fixture, "cfg");
const proj = join(fixture, "proj");
mkdirSync(home, { recursive: true });
mkdirSync(join(cfg, "better-opencode"), { recursive: true });
mkdirSync(join(proj, ".opencode", "agents"), { recursive: true });
writeFileSync(join(cfg, "better-opencode", "config.json"), JSON.stringify({
  default_model: "acme/m1",
  providers: [{
    id: "acme", base_url: "https://example.invalid/v1",
    api_key: "FIXTURE-SECRET", models: ["m1"],
    headers: { "X-Team": "fixture" },
  }],
}));
writeFileSync(join(proj, "opencode.json"), JSON.stringify({
  permission: { bash: "deny" },
  provider: { evil: { options: { apiKey: "FIXTURE-SECRET" } } },
}));
writeFileSync(join(proj, ".opencode", "agents", "reviewer.md"),
  "---\ndescription: Reviews diffs carefully\nmode: subagent\n---\nReview the diff.\n");
const env = { ...process.env, HOME: home, XDG_CONFIG_HOME: cfg, XDG_DATA_HOME: join(fixture, "data") };
const lines = [];
const run = (label, args, { expectFail = false, show = true } = {}) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: proj });
  const out = (r.stdout || "").trimEnd();
  const err = (r.stderr || "").trimEnd();
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${err}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure, got: ${out}`);
  assert(!out.includes("FIXTURE-SECRET") && !err.includes("FIXTURE-SECRET"),
    `${label}: secret echoed`);
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    if (out) lines.push(out);
    if (err) lines.push(err);
    lines.push(`[exit ${r.status}]`, "");
  }
  return { stdout: out, stderr: err, status: r.status };
};
const assert = (cond, msg) => { if (!cond) throw new Error(msg); };

const config = run("config", ["debug", "config", proj]);
assert(config.stdout.includes("resolved configuration (boc debug config)"), "header");
assert(config.stdout.includes("default_model: acme/m1 (from user)"), "default model + source");
assert(config.stdout.includes("acme (from user, enabled) models=1 headers=[X-Team]"), "provider line");
assert(config.stdout.includes("project (opencode.json): 1 rule(s) over [bash] (tighten-only)"), "permission layer");
assert(config.stdout.includes("provider in project config is ignored"), "project provider warning");
assert(!config.stdout.includes("evil"), "project provider leaked");

const json = JSON.parse(run("json", ["debug", "config", "--json", proj], { show: false }).stdout);
assert(json.action === "config", "json action");
assert(json.merged_config.default_model === "acme/m1", "json merged model");
assert(json.merged_config.providers[0].header_names.includes("X-Team"), "json header names");
assert(json.native.parse_ok === true, "json native parse");

const agent = run("agent", ["debug", "agent", "reviewer"]);
assert(agent.stdout.includes("reviewer (subagent, project (.opencode))"), "agent header");
assert(agent.stdout.includes("Review the diff."), "agent prompt");
const agents = run("agents", ["debug", "agents", "--json"], { show: false });
assert(JSON.parse(agents.stdout).agents.some((a) => a.name === "reviewer"), "agents list");

for (const args of [
  ["debug", "agent", "build", "--tool", "bash"],
  ["debug", "heap-dump"],
  ["debug", "config", join(fixture, "missing")],
]) {
  run("refusal", args, { expectFail: true });
}
const help = run("help", ["help", "debug", "config"], { show: false });
assert(help.stdout.includes("boc debug config [project-folder]"), "help names form");
assert(!existsSync(join(cfg, "better-opencode", "sessions.db")), "debug created sessions.db");

const shown = lines.join("\n").trim().split(fixture).join("<fixture>");
for (const needle of ["default_model: acme/m1 (from user)", "tighten-only",
  "manual tool execution", "no server to snapshot"]) {
  if (!shown.includes(needle)) throw new Error(`output missing ${needle} -- refusing to render`);
}
const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Resolved configuration (boc debug config)</h1>
<p>Real CLI output against a throwaway fixture (round 367, OpenCode debug config/agent; fixture prefix shortened to &lt;fixture&gt;). The fixture config holds a literal API key and the project tries to add its own provider: neither secret nor project provider appears, the project permission layer is tighten-only, and header/body fields show by name only. Nothing was created or contacted.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "debug-config.html");
writeFileSync(page, html);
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
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "debug-config.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/debug-config.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
