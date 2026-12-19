#!/usr/bin/env node
/* Regenerate docs/screenshots/shell-escape.png from REAL `boc run`
 * output against a throwaway fixture project (no config, no
 * model, no network). Round 86: `!command` in the composer (the
 * pattern OpenCode users type by reflex) runs the user's own
 * command in the project folder and stores the labelled output
 * in the session; `boc run` is the same core runner scriptable.
 * Non-interactive (stdin closed), output capped, timeout kills,
 * exit code mirrored. This script asserts: --cwd runs in the
 * fixture folder; a --json word inside the command stays
 * verbatim; a failing command's exit code is mirrored with
 * stderr on stderr; --json reports command/cwd/exit_code/
 * stdout/stderr/truncated/timed_out; a timeout exits 124;
 * unknown flags and a missing command are refused by name;
 * help run works.
 * Usage: node scripts/screenshot-shell-escape.mjs */

import { execFile, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-bang-shot-"));
const project = join(fixture, "parser");
mkdirSync(join(project, "src"), { recursive: true });
writeFileSync(join(project, "src", "main.rs"), "fn main() {}\n");
writeFileSync(join(project, "notes.txt"), "parser notes\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, { expectFail = false, show = true, cwd = fixture } = {}) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd, timeout: 30000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
    if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
    lines.push(`[exit ${r.status}]`, "");
  }
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  return r;
};
const assert = (cond, msg) => { if (!cond) throw new Error(msg); };

// 1. Runs in the fixture folder; command words stay verbatim.
const ls = await run("ls", ["run", "--cwd", "parser", "ls", "src"]);
assert(ls.stdout.includes("main.rs"), "ls output missing");
const verbatim = await run("verbatim", ["run", "echo", "--json", "is-a-word"]);
assert(verbatim.stdout.trim() === "--json is-a-word", "flag word not verbatim: " + verbatim.stdout);
lines.push("# (asserted: ran in --cwd folder; --json after the command", "#  started stayed a word, not a flag)", "");

// 2. Exit code mirrored, stderr stays on stderr; --json shape.
const fail = await run("fail", ["run", "echo", "oops", ">&2;", "exit", "3"], { expectFail: true });
assert(fail.status === 3, "exit code not mirrored: " + fail.status);
assert(fail.stderr.includes("oops") && !fail.stdout.includes("oops"), "stderr misrouted");
const json = await run("json", ["run", "--cwd", "parser", "--json", "cat", "notes.txt"]);
const report = JSON.parse(json.stdout);
assert(report.command === "cat notes.txt" && report.exit_code === 0, "json shape wrong");
assert(report.stdout.includes("parser notes"), "json stdout wrong");
assert(report.cwd.endsWith("parser") && report.timed_out === false &&
  report.stdout_truncated === false && report.simulated === false, "json fields wrong");
lines.push("# (asserted: exit 3 mirrored, stderr on stderr; --json reports", "#  command/cwd/exit_code/stdout/truncated/timed_out/simulated)", "");

// 3. Timeout kills and exits 124; refusals; help.
const slow = await run("slow", ["run", "--timeout", "1", "sleep", "5"], { expectFail: true });
assert(slow.status === 124, "timeout exit not 124: " + slow.status);
assert(slow.stderr.includes("timed out after 1s"), "timeout note missing");
const bogus = await run("bogus", ["run", "--bogus", "echo"], { expectFail: true });
assert((bogus.stderr + bogus.stdout).includes('unknown flag "--bogus"'), "bogus not named");
const none = await run("none", ["run", "--json"], { expectFail: true });
assert((none.stderr + none.stdout).includes("no command given"), "missing command not refused");
const help = await run("help", ["help", "run"]);
assert(help.stdout.includes("boc run [--cwd"), "help run wrong");

lines.push("# asserted: --cwd honoured; command words verbatim;",
           "# exit code mirrored (3, and 124 on timeout);",
           "# --json shape exact; unknown flag / no command refused;",
           "# help run works. In the app the same runner is",
           "# !command in the composer (output stored in the",
           "# session); !!text is a literal prompt. No model",
           "# was contacted by any of this.", "");

const shown = lines.join("\n").replaceAll(fixture, "<fixture>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>!shell — run a command yourself (boc run)</h1>
<p>Real CLI output against a fixture project. The composer's !command runner, scriptable: stdin closed, output capped at 20000 chars per stream, timeout kills (exit 124), exit code mirrored. In the app the output is stored in the session for the next turn; !!text sends a literal prompt.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "shell-escape.html");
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
const out = join(root, "docs", "screenshots", "shell-escape.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2600",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "ignore", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/shell-escape.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
