#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-variant.png from REAL
 * `boc chat --dry-run --variant` output against a
 * throwaway fixture (nothing contacted, nothing stored).
 * Round 368: OpenCode documents `run --variant` (model
 * variant / provider-specific reasoning effort). Here a
 * reasoning level or a variant declared for the final
 * provider/model in trusted/user config selects directly
 * on the turn; explicit sampling flags win field-by-field,
 * an undeclared/disabled named variant refuses before
 * anything is stored or contacted, and Experiential Labs
 * takes only low/high/max (a declared overlay never
 * reshapes it, minimal/medium refuse).
 * Asserts: declared overlay applied with source `variant`
 * and body/headers by name only (values never shown),
 * explicit --temperature wins its field, JSON
 * flag_variant report, unknown/disabled/Experiential
 * refusals, help/completions carry the flag, and no
 * sessions.db created.
 * Usage: node scripts/screenshot-chat-variant.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-chatvariant-shot-"));
const home = join(fixture, "home");
const cfg = join(fixture, "cfg");
const proj = join(fixture, "proj");
mkdirSync(home, { recursive: true });
mkdirSync(join(cfg, "better-opencode"), { recursive: true });
mkdirSync(proj, { recursive: true });
writeFileSync(join(cfg, "better-opencode", "config.json"), JSON.stringify({
  default_model: "acme/m1",
  providers: [{
    id: "acme", base_url: "https://example.invalid/v1", models: ["m1"],
    model_variants: {
      m1: [
        { name: "fast",
          options: { temperature: 0.2, reasoning_effort: "low" },
          headers: { "X-Team": "FIXTURE-SECRET" },
          body: { routing: "FIXTURE-SECRET" } },
        { name: "off", disabled: true },
      ],
    },
  }],
}));
const env = { ...process.env, HOME: home, XDG_CONFIG_HOME: cfg, XDG_DATA_HOME: join(fixture, "data") };
const lines = [];
const assert = (cond, msg) => { if (!cond) throw new Error(msg); };
const run = (label, args, { expectFail = false, show = true, pick = null } = {}) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: proj });
  const out = (r.stdout || "").trimEnd();
  const err = (r.stderr || "").trimEnd();
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${err}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure, got: ${out}`);
  assert(!out.includes("FIXTURE-SECRET") && !err.includes("FIXTURE-SECRET"),
    `${label}: secret echoed`);
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    const text = pick ? pick(out, err) : [out, err].filter(Boolean).join("\n");
    if (text) lines.push(text);
    lines.push(`[exit ${r.status}]`, "");
  }
  return { stdout: out, stderr: err, status: r.status };
};
const keep = (needles) => (out, err) =>
  (out + "\n" + err).split("\n").filter((l) => needles.some((n) => l.includes(n))).join("\n");

const fast = run("fast",
  ["chat", "--dry-run", "--variant", "fast", "acme", "m1", "hello"],
  { pick: keep(["sampling:", "flag_variant:"]) });
assert(fast.stdout.includes('flag_variant: flag variant "fast" declared for acme/m1 applied: temperature, reasoning_effort, body, headers'), "fast applied line");
assert(fast.stdout.includes("temperature 0.2 (from variant)"), "temperature source");
assert(fast.stdout.includes('reasoning_effort "low" (from variant)'), "reasoning source");

const explicit = run("explicit",
  ["chat", "--dry-run", "--json", "--variant=FAST", "--temperature", "0.9", "acme", "m1", "hello"],
  { show: false });
const report = JSON.parse(explicit.stdout);
assert(report.flag_variant.name === "fast", "json variant name");
assert(report.flag_variant.declared === true, "json declared");
assert(!report.flag_variant.applied_fields.includes("temperature"), "explicit temperature wins");
assert(report.flag_variant.applied_fields.includes("body"), "body still applies");
assert(report.sampling.temperature === 0.9, "json temperature value");
assert(report.sampling.temperature_source === "flag", "json temperature source");
lines.push("$ boc chat --dry-run --json --variant=FAST --temperature 0.9 acme m1 hello",
  `flag_variant.applied_fields: ${report.flag_variant.applied_fields.join(", ")}`,
  `sampling.temperature: ${report.sampling.temperature} (from ${report.sampling.temperature_source})`,
  "[exit 0]", "");

const level = run("level",
  ["chat", "--dry-run", "--variant", "high", "--default", "hello"],
  { pick: keep(["flag_variant:"]) });
assert(level.stdout.includes('flag_variant: flag variant "high" applied: reasoning_effort'), "level line");

for (const args of [
  ["chat", "--dry-run", "--variant", "nope", "acme", "m1", "hello"],
  ["chat", "--dry-run", "--variant", "off", "acme", "m1", "hello"],
  ["chat", "--dry-run", "--variant", "minimal",
    "experiential-labs", "deepseek-v4.1-flash-1214-uncensored:free", "hello"],
  ["chat", "--dry-run", "--variant", "fast",
    "experiential-labs", "deepseek-v4.1-flash-1214-uncensored:free", "hello"],
  ["chat", "--variant", "PASTED SECRET!", "acme", "m1", "hello"],
]) {
  const r = run("refusal", args, { expectFail: true, pick: keep(["Error:"]) });
  assert(!r.stderr.includes("PASTED"), "junk echoed");
}
const el = run("experiential-high",
  ["chat", "--dry-run", "--variant", "high",
    "experiential-labs", "deepseek-v4.1-flash-1214-uncensored:free", "hello"],
  { pick: keep(["provider:", "flag_variant:"]) });
assert(el.stdout.includes("experiential-labs/deepseek-v4.1-flash-1214-uncensored:free"), "exact EL identity");
assert(el.stdout.includes('flag variant "high" applied: reasoning_effort'), "EL high applies");

const help = run("help", ["help", "chat"], { show: false });
assert(help.stdout.includes("[--variant <name>] select a model variant"), "help names flag");
const completions = run("completions", ["completions", "bash"], { show: false });
assert(completions.stdout.includes("--variant"), "completions carry flag");
assert(!existsSync(join(cfg, "better-opencode", "sessions.db")), "dry-run created sessions.db");

const shown = lines.join("\n").trim().split(fixture).join("<fixture>");
for (const needle of ['flag variant "fast" declared for acme/m1 applied',
  "temperature 0.2 (from variant)", "has no declaration for acme/m1",
  "declared disabled for acme/m1", "low/high/max only"]) {
  if (!shown.includes(needle)) throw new Error(`output missing ${needle} -- refusing to render`);
}
const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Select a model variant (boc chat --variant)</h1>
<p>Real CLI dry-run output against a throwaway fixture (round 368, OpenCode run --variant). The declared fast variant applies its sampling overlay and body/headers by name only (values never shown), an explicit --temperature wins its field, unknown/disabled named variants refuse before anything is stored or contacted, and Experiential Labs takes only low/high/max. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-variant.html");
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
const out = join(root, "docs", "screenshots", "chat-variant.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1700",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-variant.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
