#!/usr/bin/env node
/* Regenerate docs/screenshots/question.png (DEMO scene,
 * labelled in-app) and docs/screenshots/question-cli.png
 * (real `boc` output, round 218 question tool).
 * Assertions run before anything is rendered: the DEMO
 * DOM carries the staged modal, and the CLI fixture shows
 * the default-allow permission, a custom agent denying
 * `question` in both maps with no not-applied warning, the
 * dry-run not-offered line on a non-terminal stdin, and
 * `--tools question` refusing by name there.
 * Usage: node scripts/screenshot-question.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-question-shot-"));
const project = join(fixture, "project");
const xdg = join(fixture, "xdg");
mkdirSync(join(project, ".opencode", "agents"), { recursive: true });
mkdirSync(xdg, { recursive: true });
writeFileSync(join(project, ".opencode", "agents", "focused.md"),
  "---\n" +
  "description: Works without asking questions\n" +
  "permission:\n" +
  "  question: deny\n" +
  "tools:\n" +
  "  question: false\n" +
  "---\n" +
  "Decide from the code; do not ask.\n");

const env = { ...process.env, XDG_CONFIG_HOME: xdg };
const run = (args) => {
  const r = spawnSync(boc, args, { cwd: project, env, encoding: "utf8" });
  return { status: r.status, out: (r.stdout || "") + (r.stderr || "") };
};
const check = run(["permissions", "check", "question"]);
const show = run(["agents", "show", "focused"]);
const dry = run(["chat", "--dry-run", "openrouter", "some/model", "add platform support"]);
const refused = run(["chat", "--tools", "question", "--dry-run",
  "openrouter", "some/model", "add platform support"]);

const assert = (cond, msg) => { if (!cond) { console.error("assert failed: " + msg); process.exit(1); } };
assert(check.status === 0 && check.out.includes("allow — rule: allow question [default]"),
  "question defaults to allow");
assert(show.status === 0 && show.out.includes("question: deny")
  && show.out.includes("question: false"), "agent maps show question entries");
assert(!show.out.includes("not applied"), "no stale not-applied warning for question");
assert(dry.status === 0
  && dry.out.includes("question tool: not offered (stdin is not a terminal"),
  "dry-run reports question not offered off-terminal");
assert(refused.status !== 0 && refused.out.includes("stdin is not a terminal"),
  "--tools question refuses by name off-terminal");
assert(!existsSync(join(xdg, "better-opencode", "sessions.db")),
  "dry-run created no session");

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

function shoot(url, out, size) {
  execFileSync(chrome, [
    "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
    "--user-data-dir=" + join(fixture, "profile-" + out.split("/").pop()),
    "--window-size=" + size,
    "--virtual-time-budget=6000", "--screenshot=" + out, url,
  ], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
  const bytes = statSync(out).size;
  if (bytes < 10000) throw new Error(out + " suspiciously small (" + bytes + " bytes)");
  console.log("ok   " + out.replace(root + "/", "") + " (" + Math.round(bytes / 1024) + " KiB)");
}

/* DEMO scene: assert the rendered DOM first, then shoot. */
const sceneUrl = "file://" + join(root, "ui", "index.html") + "?scene=question";
const dom = execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox",
  "--user-data-dir=" + join(fixture, "profile-dom"),
  "--virtual-time-budget=6000", "--dump-dom", sceneUrl,
], { encoding: "utf8", timeout: 60000 });
assert(dom.includes("DEMO"), "scene is DEMO-labelled");
assert(dom.includes("The agent has a question"), "question modal rendered");
assert(dom.includes("API shape"), "question header rendered");
assert(dom.includes('type="checkbox" name="question-1"'), "multiple options rendered");
assert(dom.includes("Submit answers"), "submit rendered");
shoot(sceneUrl, join(root, "docs", "screenshots", "question.png"), "1280,820");

const shown = [
  "$ boc permissions check question", check.out.trimEnd(), "",
  "$ boc agents show focused", show.out.trimEnd(), "",
  "$ boc chat --dry-run openrouter some/model \"add platform support\"",
  dry.out.trimEnd(), "",
  "$ boc chat --tools question --dry-run openrouter some/model \"add platform support\"",
  refused.out.trimEnd(),
].join("\n").split(fixture).join("<fixture>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:14px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Question tool (boc chat)</h1>
<p>Real CLI output against a throwaway fixture. The model asks structured questions only where a human can answer (desktop modal / interactive terminal); --yes never answers them.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "question-cli.html");
writeFileSync(page, html);
shoot("file://" + page, join(root, "docs", "screenshots", "question-cli.png"), "1280,1400");
