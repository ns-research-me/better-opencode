#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-args.png from REAL `boc`
 * output. Round 44: `boc chat` scanned the whole line for
 * flags, so `--yes` inside the prompt auto-approved tool
 * calls, `--plan` in the prompt switched mode and vanished,
 * `--image x` in the prompt read a file and `--worktree x`
 * created a worktree; a typo'd top-level command and
 * `--version` both printed full usage and exited 0. Now flags
 * only count before the prompt (everything after <model> is
 * verbatim), unknown/duplicate/contradictory flags are refused
 * by name, `--version` is one line, and an unknown command is
 * refused with a did-you-mean. The prompt-verbatim proof runs
 * in a fixture git repo with an unknown preset: the error is
 * about the preset, no image is read, and no worktree branch
 * is created. Usage: node scripts/screenshot-chat-args.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-chat-args-shot-"));
const project = join(fixture, "parser");
mkdirSync(project, { recursive: true });
writeFileSync(join(project, "README.md"), "# Parser fixture\n");
const git = (args) => execFileSync("git", args, { cwd: project, encoding: "utf8" });
git(["init", "-b", "main"]); git(["config", "user.email", "test@example.invalid"]);
git(["config", "user.name", "Test"]); git(["add", "."]); git(["commit", "-m", "init"]);

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
const lines = [];
const run = (label, args, expectFail) => {
  const r = spawnSync(boc, args, { cwd: project, env, encoding: "utf8" });
  const out = ((r.stdout || "") + (r.stderr || "")).trim();
  lines.push(`$ boc ${args.join(" ")}`, out, `[exit ${r.status}]`, "");
  if (expectFail && r.status === 0) throw new Error(`${label}: expected refusal, got exit 0`);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: expected success, got ${r.status}: ${out}`);
  return out;
};

run("version", ["--version"], false);
run("typo", ["sesions"], true);
run("help-extra", ["--help", "extra"], true);
run("unknown-flag", ["chat", "--bogus", "p", "m", "go"], true);
run("base-alone", ["chat", "--base", "main", "p", "m", "go"], true);
run("contradiction", ["chat", "--no-hooks", "--enable-project-hooks", "p", "m", "go"], true);
run("value-is-flag", ["chat", "--worktree", "--yes", "p", "m", "go"], true);
// Prompt verbatim: --yes/--plan/--image/--worktree after <model>
// are words. Unknown preset stops the turn before any model
// call; assert the error is the preset (not an image read) and
// that no boc/* branch or worktree appeared.
const verbatim = run("prompt-verbatim",
  ["chat", "nope-preset", "some-model", "explain", "--yes", "and", "--plan",
   "--image", "missing.png", "--worktree", "sneaky"], true);
if (!verbatim.includes('unknown preset "nope-preset"')) throw new Error("verbatim: wrong error: " + verbatim);
if (verbatim.includes("missing.png")) throw new Error("verbatim: prompt --image was read as a flag");
const branches = git(["branch", "--list", "boc/*"]).trim();
const worktrees = git(["worktree", "list"]).trim().split("\n");
if (branches || worktrees.length !== 1) throw new Error(`verbatim: prompt created worktree/branch: ${branches} ${worktrees}`);
lines.push("(asserted: no boc/* branch, no extra worktree — the prompt flags were words)", "");

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["boc 0.1.0", "did you mean `boc sessions`", "unknown flag",
                      "--base only applies", "contradict", "needs a value",
                      'unknown preset "nope-preset"', "known presets:"]) {
  if (!shown.includes(needle)) { console.error(`missing ${JSON.stringify(needle)}\n${shown}`); process.exit(1); }
}
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Chat prompt is prompt (boc chat flags / --version / unknown command)</h1>
<p>Real CLI output in a fixture git repo: boc chat used to scan the whole line for flags, so --yes inside the prompt auto-approved tool calls and --worktree inside the prompt created a worktree; a typo'd command and --version both printed full usage and exited 0. Now flags only count before the prompt, everything after the model is verbatim, refusals name the flag, --version is one line, and an unknown command suggests the closest match.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-args.html");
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
const out = join(root, "docs", "screenshots", "chat-args.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-args.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
