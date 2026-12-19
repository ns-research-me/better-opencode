#!/usr/bin/env node
/* Regenerate docs/screenshots/permissions-json.png from REAL
 * `boc permissions` output against a throwaway fixture config
 * (XDG_CONFIG_HOME points at the fixture; the developer's real
 * rules are never read or written). Round 45: this was the last
 * CLI surface that ignored unrecognised arguments —
 * `list --bogus extra` listed anyway, a second `--pattern`
 * silently overwrote the first, `check bash --json` took the
 * flag as call detail, and `reset bogus --yes` reset because
 * `--yes` anywhere counted. Now every subcommand parses
 * strictly and speaks `--json`; refusals are asserted to leave
 * permissions.json byte-identical.
 * Usage: node scripts/screenshot-permissions-json.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-perms-json-shot-"));
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
const rulesFile = join(fixture, "config", "better-opencode", "permissions.json");
const lines = [];
const run = (label, args, expectFail, show = true) => {
  const r = spawnSync(boc, args, { env, encoding: "utf8" });
  const out = ((r.stdout || "") + (r.stderr || "")).trim();
  if (show) lines.push(`$ boc ${args.map((a) => (a.includes(" ") ? JSON.stringify(a) : a)).join(" ")}`, out, `[exit ${r.status}]`, "");
  if (expectFail && r.status === 0) throw new Error(`${label}: expected refusal, got exit 0`);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: expected success, got ${r.status}: ${out}`);
  return { out, stdout: r.stdout || "" };
};

const set = run("allow-json", ["permissions", "allow", "bash", "--pattern", "cargo test", "--json"]);
const setJson = JSON.parse(set.stdout);
if (setJson.action !== "set_rule" || setJson.tool !== "bash" || setJson.pattern !== "cargo test"
    || setJson.decision !== "allow" || setJson.warning !== null) {
  throw new Error("allow --json shape wrong: " + set.stdout);
}
const check = run("check-json", ["permissions", "check", "--json", "bash", "cargo", "test", "--lib"]);
const checkJson = JSON.parse(check.stdout);
if (checkJson.decision !== "allow" || checkJson.matched !== true
    || checkJson.rule.default !== false || checkJson.detail !== "cargo test --lib") {
  throw new Error("check --json shape wrong: " + check.stdout);
}
/* `--json` after the tool is call detail, not a format switch. */
const literal = run("check-literal", ["permissions", "check", "bash", "echo", "--json"]);
if (!literal.out.startsWith("ask — rule: ask bash [default]")) {
  throw new Error("check detail --json was not literal: " + literal.out);
}

const before = readFileSync(rulesFile, "utf8");
run("list-bogus", ["permissions", "list", "--bogus", "extra"], true);
run("pattern-twice", ["permissions", "allow", "bash", "--pattern", "one", "--pattern", "two"], true);
run("reset-junk", ["permissions", "reset", "bogus", "--yes"], true);
if (readFileSync(rulesFile, "utf8") !== before) {
  throw new Error("a refused command rewrote permissions.json");
}
lines.push("(asserted: all three refusals left permissions.json byte-identical)", "");

const reset = run("reset-json", ["permissions", "reset", "--yes", "--json"]);
const resetJson = JSON.parse(reset.stdout);
if (resetJson.reset !== true || resetJson.dropped_custom_rules !== 1) {
  throw new Error("reset --json shape wrong: " + reset.stdout);
}
const after = run("check-after", ["permissions", "check", "bash", "cargo", "test", "--lib"]);
if (!after.out.startsWith("ask — rule: ask bash [default]")) {
  throw new Error("reset did not drop the custom rule: " + after.out);
}
/* Silent shape checks: list/remove JSON. */
run("re-allow", ["permissions", "allow", "write_file", "--pattern", "docs/", "--json"], false, false);
const list = run("list-json", ["permissions", "list", "--json"], false, false);
const listJson = JSON.parse(list.stdout);
if (listJson.file_exists !== true || listJson.custom_count !== 1
    || listJson.count !== listJson.rules.length) {
  throw new Error("list --json shape wrong: " + list.stdout);
}
const removed = run("remove-json", ["permissions", "remove", "write_file", "--pattern", "docs/", "--json"], false, false);
const removedJson = JSON.parse(removed.stdout);
if (removedJson.removed !== true || removedJson.tool !== "write"
    || removedJson.requested_tool !== "write_file") {
  throw new Error("remove --json shape wrong: " + removed.stdout);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ['"action": "set_rule"', '"decision": "allow"', '"matched": true',
                      "ask — rule: ask bash [default]", "unknown flag",
                      "--pattern given twice", "unexpected argument",
                      '"dropped_custom_rules": 1']) {
  if (!shown.includes(needle)) { console.error(`missing ${JSON.stringify(needle)}\n${shown}`); process.exit(1); }
}
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Permission rules as JSON, strict args (boc permissions)</h1>
<p>Real CLI output against a throwaway fixture config: boc permissions used to ignore unrecognised arguments — list --bogus listed anyway, a second --pattern silently overwrote the first, and reset bogus --yes reset. Now every subcommand parses strictly and speaks --json; --json in a check detail stays detail, and refusals write nothing.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "permissions-json.html");
writeFileSync(page, html);
const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base).filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells, "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "permissions-json.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1780",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/permissions-json.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
